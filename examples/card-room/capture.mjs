// Paired GPU captures. Freeze time and start the temporal sequence again
// after the final world transfer so every screen estimate gets 48 frames.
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
const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
    args:["--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-gpu",
          "--use-angle=vulkan","--enable-features=Vulkan"]});
try{
    mkdirSync(dest,{recursive:true});
    for (const [name,args] of [
        ["11-shutter","opening=50"],
        ["13-globe","view=globe"],
        ["13-meridian","view=globe&mode=detail"]
    ]){
        const page=await browser.newPage({viewport:{width:1600,height:960},reducedMotion:"reduce"});
        url.search="?capture&backend="+backend+"&"+args;
        await page.goto(url.href);
        await page.waitForFunction(()=>window.lightwell||document.querySelector("#boot p")?.textContent.includes("could not"));
        assert.equal(await page.locator("#boot").isHidden(),true,await page.locator("#message").textContent());
        const globe=name!=="11-shutter";
        assert.equal(await page.locator("#slide").inputValue(),globe?"100":"50");
        assert.equal(await page.locator("#room [aria-pressed=true]").getAttribute("data-value"),globe?"globe":"mirror");
        await page.evaluate(()=>document.fonts.ready);
        const frames=[];
        for(const enabled of [false,true]){
            const {png,api,stats,radiosity}=await page.evaluate(async ({globe,enabled})=>{
                const {engine,track,bounces,settle}=window.lightwell;
                const canvas=engine.canvas;
                canvas.width=1920;
                canvas.height=1080;
                if(globe)bounces(enabled?4:0);
                else track(enabled);
                settle();
                const png=canvas.toDataURL();
                if(engine.device.gpu)await engine.device.gpu.queue.onSubmittedWorkDone();
                if(engine.device.error)throw Error(engine.device.error);
                const {surfaceCache:stats,radiosity}=engine.lightingStats();
                return {png,api:engine.backend,stats,radiosity};
            },{globe,enabled});
            assert.equal(api,backend);
            assert(stats.cards>100000&&stats.history&&stats.reflections);
            assert.equal(radiosity.visible,globe&&enabled?4:0);
            const file=join(dest,name+"-"+(enabled?"after":"before")+".png");
            const data=Buffer.from(png.split(",")[1],"base64");
            assert(data.length>10000);
            writeFileSync(file,data);
            frames.push(data);
            console.log(name,api,stats.cards,radiosity.visible,"bounces",data.length);
        }
        assert(!frames[0].equals(frames[1]),"No lighting change in "+name);
        await page.close();
    }
}finally{await browser.close();}
