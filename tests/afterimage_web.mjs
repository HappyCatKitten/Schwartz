// node tests/afterimage_web.mjs Afterimage.html [--hardware] [--save=folder]
// --save uses a fixed 1920x1080 film back and exports the rendered pixels
// directly. It includes neither the toolbar nor the browser compositor.
import assert from "node:assert/strict";
import {mkdirSync,writeFileSync} from "node:fs";
import {resolve} from "node:path";
import {pathToFileURL} from "node:url";
import {readFrame} from "./webgpu_web.mjs";

const {CHROME_BIN,SCHWARTZ_PLAYWRIGHT}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const input=process.argv.slice(2).find(arg=>!arg.startsWith("--"));
if(!input)throw Error("Supply a packed Afterimage.html");
const file=pathToFileURL(resolve(input));
const hardware=process.argv.includes("--hardware");
const save=process.argv.find(arg=>arg.startsWith("--save="))?.slice(7);
const width=save?1920:hardware?960:320,height=width*9/16;
const errors=[];

async function open(page,suffix){
    await page.goto(file.href+"?"+suffix);
    await page.waitForFunction(()=>document.querySelector("#wait").hidden||document.querySelector("#wait").dataset.failed);
    assert.deepEqual(errors,[]);
    if(suffix.includes("capture")){
        // Reuse the swapchain reader, in the page, without adding a network
        // origin or relaxing the offline condition for ES module imports.
        await page.addScriptTag({content:"function check(ok,msg){if(!ok)throw Error(msg)}\n"+readFrame.toString()});
    }
}
async function render(page,shot,hierarchy,samples,output){
    const result=await page.evaluate(async({shot,hierarchy,samples,save})=>{
        const {film}=window,{e}=film,{gpu,gl}=e.device;
        film.seek(shot*film.step);
        film.setTrace(hierarchy);
        for(let i=0;i<samples;i++){
            film.draw();
            if(gpu&&i%3===2&&i+1<samples)await gpu.queue.onSubmittedWorkDone();
        }
        const rgba=await window.readFrame(e);
        if(e.device.error||gl&&(gl.isContextLost()||gl.getError()))throw Error("Failed to render");
        const {width:w,height:h}=e.canvas;
        let png;
        if(save){
            const copy=Object.assign(document.createElement("canvas"),{width:w,height:h});
            copy.getContext("2d").putImageData(new ImageData(new Uint8ClampedArray(rgba.buffer),w,h),0,0);
            png=copy.toDataURL("image/png").split(",")[1];
        }
        // The reflected dial and its directly visible counterpart provide a
        // measurement and an in-frame control. Read unmodified swapchain data.
        const crop=(top,bottom)=>{
            let rows="";
            for(let y=Math.floor(h*top);y<Math.floor(h*bottom);y++){
                rows+=String.fromCharCode(...rgba.subarray((y*w+Math.floor(w*.38))*4,(y*w+Math.floor(w*.55))*4));
            }
            return btoa(rows);
        };
        return {backend:e.backend,device:e.device.name,camera:e.camera,trace:film.trace,time:film.time,
            settings:Array.from(e.settings),stats:e.hierarchicalReflectionStats(),
            triangles:e.stats[4],calls:e.stats[0],w,h,png,crop:crop(.60,.88),face:crop(.24,.52)};
    },{shot,hierarchy,samples,save:Boolean(output)});
    if(output)writeFileSync(resolve(save,output+".png"),Buffer.from(result.png,"base64"));
    delete result.png;
    result.crop=Buffer.from(result.crop,"base64");
    result.face=Buffer.from(result.face,"base64");
    return result;
}
function compare(a,b){
    assert.deepEqual(a.camera,b.camera);
    assert.deepEqual(a.settings,b.settings);
    assert.equal(a.time,b.time);
    assert.equal(a.crop.length,b.crop.length);
    let brighter=0,darker=0,error=0,control=0;
    for(let i=0;i<a.crop.length;i+=4){
        const d=b.crop[i]-a.crop[i];
        if(d>24)brighter++;
        if(d< -24)darker++;
        error+=Math.abs(d);
    }
    for(let i=0;i<a.face.length;i+=4)control+=Math.abs(a.face[i]-b.face[i]);
    return {brighter,darker,mae:Math.round(error*400/a.crop.length)/100,
        controlMae:Math.round(control*400/a.face.length)/100};
}
const browser=await chromium.launch({executablePath:CHROME_BIN,args:[
    "--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-gpu","--use-angle=vulkan",
    "--enable-features=Vulkan",...(hardware?["--use-vulkan=native"]:
        ["--enable-unsafe-swiftshader","--use-vulkan=swiftshader","--use-webgpu-adapter=swiftshader"])]});
try{
    if(save)mkdirSync(save,{recursive:true});
    const page=await browser.newPage({offline:true,viewport:{width,height},deviceScaleFactor:1});
    page.on("pageerror",error=>errors.push(error.message));
    page.on("console",m=>{if(m.type()==="error")errors.push(m.text())});
    page.on("request",r=>{
        if(!r.url().startsWith("data:")&&!r.url().startsWith("blob:")&&
            !(r.isNavigationRequest()&&r.url().split("?")[0]===file.href))errors.push(r.url());
    });
    await open(page,"capture&backend=webgpu&trace=standard");
    const count=save?24:hardware?12:3;
    const before=await render(page,0,false,count,save&&"before");
    const after=await render(page,0,true,count,save&&"after");
    assert.equal(before.backend,"webgpu");
    if(hardware)assert.doesNotMatch(before.device,/swiftshader|llvmpipe/i);
    assert.ok(!before.trace&&!before.stats.active&&after.trace&&after.stats.active);
    assert.ok(after.stats.levels===6&&after.stats.allocatedBytes>0);
    assert.ok(after.triangles>100000&&after.triangles===before.triangles&&after.calls===before.calls);
    assert.deepEqual([after.w,after.h],[width,height]);
    const changes=compare(before,after);
    console.log("Afterimage",after.device,width,height,after.triangles,"triangles",changes,after.stats);
    // The thin amber marks are lost in the regular trace. Reject a global
    // brightness shift that also changes the directly visible clock.
    assert.ok(changes.brighter>8&&changes.brighter>changes.darker,"missing reflected clock detail");
    assert.ok(changes.mae>changes.controlMae*2,"change leaked to unreflected clock");
    const poses=[];
    for(const i of [1,2,3]){
        if(i===2&&save)await render(page,i,false,count,"clock-before");
        const shot=await render(page,i,true,i===2&&save?count:2,i===2&&save&&"cover");
        assert.ok(shot.stats.active&&shot.time===i*8);
        poses.push(JSON.stringify(shot.camera));
    }
    assert.equal(new Set(poses).size,3);
    const replay=await render(page,0,false,count);
    assert.ok(!replay.stats.active&&compare(before,replay).mae<1,"unstable comparison after switching");
    await page.evaluate(()=>film.dispose());

    await page.setViewportSize({width:384,height:216});
    await open(page,"capture&backend=webgl2");
    const fallback=await render(page,0,true,2);
    assert.ok(fallback.backend==="webgl2"&&!fallback.trace&&!fallback.stats.supported&&!fallback.stats.allocatedBytes);
    await page.evaluate(()=>film.dispose());

    await open(page,"backend=webgpu");
    const pressed=()=>page.locator("#hierarchical").getAttribute("aria-pressed");
    assert.equal(await pressed(),"true");
    await page.keyboard.press("a");assert.equal(await pressed(),"false");
    await page.keyboard.press("ArrowRight");
    await page.waitForFunction(()=>document.querySelector("#view").textContent==="02");
    await page.keyboard.press("Space");
    assert.equal(await page.locator("#play").getAttribute("aria-label"),"Pause");
    await page.keyboard.press("b");
    assert.equal(await pressed(),"true");
    assert.equal(await page.locator("#play").getAttribute("aria-label"),"Play");
    await page.setViewportSize({width:360,height:720});
    assert.ok(await page.evaluate(()=>[...document.querySelectorAll("nav button:not([hidden])")].every(el=>{
        const r=el.getBoundingClientRect();
        return r.left>=0&&r.right<=innerWidth&&r.top>=0&&r.bottom<=innerHeight;
    })),"mobile controls clipped");
    assert.deepEqual(errors,[]);
    console.log("Four offline views, tracing comparison, replay, WebGL 2 fallback and controls passed.");
}finally{await browser.close()}
