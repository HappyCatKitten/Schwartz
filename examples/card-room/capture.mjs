// Paired GPU captures. Freeze time and start the temporal sequence again
// after the final world transfer. Use 48 samples, except in the 24-frame
// thin-surface benchmark where resolution and shot length are fixed.
// The moving lamp uses a real 60-step run-in instead of static settling.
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
        ["13-meridian","view=globe&mode=detail"],
        ["15-rails","view=rails"],
        ["15-tilt","view=rails&mode=tilt"]
    ]){
        const page=await browser.newPage({viewport:{width:1600,height:960},reducedMotion:"reduce"});
        url.search="?capture&backend="+backend+"&"+args;
        await page.goto(url.href);
        await page.waitForFunction(()=>window.lightwell||document.querySelector("#boot p")?.textContent.includes("could not"));
        assert.equal(await page.locator("#boot").isHidden(),true,await page.locator("#message").textContent());
        const globe=name.startsWith("13-"),rails=name.startsWith("15-");
        assert.equal(await page.locator("#slide").inputValue(),globe||rails?"100":"50");
        assert.equal(await page.locator("#room [aria-pressed=true]").getAttribute("data-value"),rails?"rails":globe?"globe":"mirror");
        await page.evaluate(()=>document.fonts.ready);
        const frames=[];
        for(const enabled of [false,true]){
            const {png,api,stats,radiosity,extra}=await page.evaluate(async ({globe,rails,enabled})=>{
                const {engine,track,bounces,probes,settle}=window.lightwell;
                const canvas=engine.canvas;
                canvas.width=rails?640:1920;
                canvas.height=rails?360:1080;
                if(rails)probes(enabled);
                else if(globe)bounces(enabled?4:0);
                else track(enabled);
                settle(rails?24:48);
                const png=canvas.toDataURL();
                if(engine.device.gpu)await engine.device.gpu.queue.onSubmittedWorkDone();
                if(engine.device.error)throw Error(engine.device.error);
                const {surfaceCache:stats,radiosity,adaptiveProbes:extra}=engine.lightingStats();
                return {png,api:engine.backend,stats,radiosity,extra};
            },{globe,rails,enabled});
            assert.equal(api,backend);
            assert(stats.cards>100000&&stats.history);
            assert.equal(stats.reflections,!rails);
            assert.equal(extra.active,rails&&enabled);
            assert.equal(extra.extraBytes,rails&&enabled?90*1024:0);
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
    if(backend==="webgpu"){
        const frames=[];
        for(const enabled of [false,true]){
            const page=await browser.newPage({viewport:{width:1600,height:960}});
            url.search="?capture&backend=webgpu&view=globe&mode=motion&bounces=2&links="+Number(enabled);
            await page.goto(url.href);
            await page.waitForFunction(()=>window.film||document.querySelector("#boot[data-failed]"));
            const frame=await page.evaluate(async ()=>{
                const f=window.film;
                if(!f)throw Error(document.querySelector("#message").textContent);
                const {e}=f;
                e.canvas.width=1920;
                e.canvas.height=1080;
                await f.prime(60);
                f.draw(0);
                const png=e.canvas.toDataURL();
                await e.device.gpu.queue.onSubmittedWorkDone();
                if(e.device.error)throw Error(e.device.error);
                const {surfaceCache:cards,radiosity:r,transportLinks:links}=e.lightingStats();
                return {png,visible:r.visible,requested:r.bounces,ready:links.ready,bytes:links.allocatedBytes,
                    variant:f.variant,clock:f.time,cards:cards.cards};
            });
            const data=Buffer.from(frame.png.split(",")[1],"base64");
            assert(data.length>10000);
            assert.equal(frame.clock,0);
            assert.equal(frame.variant,enabled?"cached":"ordinary");
            assert.equal(frame.requested,2);
            assert.equal(frame.visible,enabled?2:0);
            assert.equal(frame.ready,enabled);
            assert.equal(frame.bytes>0,enabled);
            assert(frame.cards>130000);
            writeFileSync(join(dest,"16-sweep-"+(enabled?"after":"before")+".png"),data);
            frames.push(data);
            console.log("16-sweep",backend,frame.cards,frame.visible,"bounces",frame.bytes,"cache bytes",data.length);
            await page.close();
        }
        assert(!frames[0].equals(frames[1]),"Missing light in motion");
    }
}finally{await browser.close();}
