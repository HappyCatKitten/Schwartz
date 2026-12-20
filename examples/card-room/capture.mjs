// Capture the same physical aperture and camera with and without moving-box intersections.
// node examples/card-room/capture.mjs path/to/Lightwell.html path/to/Upgrades [webgpu|webgl2]
import {mkdirSync,writeFileSync} from "node:fs";
import {join,resolve} from "node:path";
import {pathToFileURL} from "node:url";
import assert from "node:assert/strict";

const {CHROME_BIN,SCHWARTZ_PLAYWRIGHT}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const [src,dest,backend="webgpu"]=process.argv.slice(2);
if(!src||!dest||!["webgl2","webgpu"].includes(backend))throw Error("Expected an HTML file, output directory and optional renderer.");
const url=pathToFileURL(resolve(src));
url.search="?capture&opening=50&backend="+backend;
const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
    args:["--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-gpu",
          "--use-angle=vulkan","--enable-features=Vulkan"]});
try{
    const page=await browser.newPage({viewport:{width:1600,height:960},reducedMotion:"reduce"});
    await page.goto(url.href);
    await page.waitForFunction(()=>window.lightwell||document.querySelector("#boot p")?.textContent.includes("could not"));
    assert.equal(await page.locator("#boot").isHidden(),true,await page.locator("#message").textContent());
    assert.equal(await page.locator("#slide").inputValue(),"50");
    await page.evaluate(()=>document.fonts.ready);
    mkdirSync(dest,{recursive:true});
    const frames=[];
    for(const enabled of [false,true]){
        const {png,api,stats}=await page.evaluate(async enabled=>{
            const {engine,track,settle}=window.lightwell;
            const canvas=engine.canvas;
            canvas.width=1920;
            canvas.height=1080;
            track(enabled);
            settle();
            const png=canvas.toDataURL();
            if(engine.device.gpu)await engine.device.gpu.queue.onSubmittedWorkDone();
            if(engine.device.error)throw Error(engine.device.error);
            return {png,api:engine.backend,stats:engine.lightingStats().surfaceCache};
        },enabled);
        assert.equal(api,backend);
        assert(stats.cards>100000&&stats.history&&stats.reflections);
        const file=join(dest,"11-shutter-"+(enabled?"after":"before")+".png");
        const data=Buffer.from(png.split(",")[1],"base64");
        assert(data.length>10000);
        writeFileSync(file,data);
        frames.push(data);
        console.log(file,api,stats.cards,data.length);
    }
    assert(!frames[0].equals(frames[1]),"Shutter did not affect off-camera light");
}finally{await browser.close();}
