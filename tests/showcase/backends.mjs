#!/usr/bin/env node
// Compare an actual packaged tour rendered through both browser backends.
// Capture is synchronous with the last draw. Encoding and image comparisons
// run outside the timed interval. No video, precomputed images or fake GPU.
import assert from "node:assert/strict";
import {spawn} from "node:child_process";
import {mkdirSync,statSync,writeFileSync} from "node:fs";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";
import {parseArgs} from "node:util";

const {values:arg}=parseArgs({options:{
    site:{type:"string"},out:{type:"string",default:"dist/backend-check"},
    width:{type:"string",default:"960"},frames:{type:"string",default:"12"},
    batches:{type:"string",default:"3"},shots:{type:"string"},query:{type:"string",default:""},
    tolerance:{type:"string",default:"3"},software:{type:"boolean"},png:{type:"boolean"}
}});
assert(arg.site,"--site accepts a tour HTML, directory or HTTP URL");
const width=+arg.width,frames=+arg.frames,batches=+arg.batches;
for(const [v,lo,hi] of [[width,256,3840],[frames,1,60],[batches,1,20]])
    assert(Number.isInteger(v)&&v>=lo&&v<=hi);
assert(Number.isFinite(+arg.tolerance)&&+arg.tolerance>=0);
const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
let server,browser;
async function tour(){
    if(/^https?:\/\//.test(arg.site))return new URL(arg.site);
    if(statSync(arg.site).isFile())return pathToFileURL(resolve(arg.site));
    const host=fileURLToPath(new URL("../../tools/serve.py",import.meta.url));
    server=spawn(process.env.PYTHON||"python3",[host,resolve(arg.site),"--port","0"],{stdio:["ignore","pipe","inherit"]});
    return new URL(await new Promise((ok,no)=>{
        server.stdout.on("data",b=>{const url=String(b).match(/http:\/\/[^\s]+/);if(url)ok(url[0])});
        server.once("error",no);
        server.once("exit",()=>no(Error("Local tour server stopped")));
    }));
}
const round=v=>Math.round(v*10000)/10000;
function median(series){
    const sorted=series.slice().sort((a,b)=>a-b),mid=sorted.length>>>1;
    return round((sorted[mid]+sorted[(sorted.length-1)>>>1])*.5);
}
function compare(a,b){
    assert(a.length===b.length&&a.length>0&&a.length%4===0);
    let absolute=0,square=0,large=0,lightA=0,lightB=0;
    for(let i=0;i<a.length;i+=4){
        let diff=0;
        for(let j=i;j<i+3;j++){
            const d=Math.abs(a[j]-b[j]);
            diff=Math.max(diff,d);absolute+=d;square+=d*d;lightA+=a[j];lightB+=b[j];
        }
        if(diff>12)large++;
    }
    const n=a.length*.75;
    for(const light of [lightA,lightB])assert(light>n&&light<254*n,"Blank or saturated frame");
    return {mae:round(absolute/n),rms:round(Math.sqrt(square/n)),over12Pct:round(large*400/a.length)};
}
const errors=[];
async function launch(url,backend){
    const p=await browser.newPage({viewport:{width,height:Math.round(width*9/16)},reducedMotion:"reduce"});
    p.setDefaultTimeout(120000);
    p.on("pageerror",err=>errors.push(String(err)));
    p.on("console",m=>{if(m.type()==="error")errors.push(m.text())});
    url.searchParams.set("backend",backend);
    await p.goto(url.href,{waitUntil:"domcontentloaded"});
    await p.waitForFunction(()=>window.film||document.querySelector("#wait")?.dataset.failed||
        document.querySelector("#progress")?.hidden);
    assert.deepEqual(errors,[]);
    const details=await p.evaluate(({width,backend,software})=>{
        const f=window.film,e=f.e,d=e.device;
        if(e.backend!==backend)throw Error("Expected "+backend+", got "+e.backend+": "+e.fallbackReason);
        if(/swiftshader|llvmpipe/i.test(d.name)!==!!software)throw Error("Unexpected adapter "+d.name);
        const h=Math.round(width/(f.aspect||32/15)/2)*2;
        e.canvas.width=width;e.canvas.height=h;e.reset=true;
        const copy=new OffscreenCanvas(width,h).getContext("2d",{willReadFrequently:true});
        const pixel=new Uint8Array(4),gl=d.gl;
        window.fence=async()=>{
            if(gl){
                gl.readPixels(0,0,1,1,gl.RGBA,gl.UNSIGNED_BYTE,pixel);
                if(gl.getError()||gl.isContextLost())throw Error("WebGL readback failed");
            }else{
                await d.gpu.queue.onSubmittedWorkDone();
                if(d.error)throw d.error;
            }
        };
        window.grab=()=>{
            copy.drawImage(e.canvas,0,0);
            const bytes=copy.getImageData(0,0,width,h).data;
            let raw="";
            for(let i=0;i<bytes.length;i+=16384)raw+=String.fromCharCode(...bytes.subarray(i,i+16384));
            return btoa(raw);
        };
        return {device:d.name,height:h,duration:f.duration,step:f.step};
    },{width,backend,software:arg.software});
    console.log(backend,details.device);
    return {p,details};
}
async function run(page,at,capture){
    return page.evaluate(async({at,frames,capture,png})=>{
        const f=window.film,e=f.e;
        e.api.rewind_effects?.();e.reset=true;f.seek(at);
        for(let i=0;i<16;i++)f.draw(0);
        const start=capture?grab():null;
        await fence();
        const t=performance.now();
        for(let i=0;i<frames;i++)f.draw(1/60);
        // Keep the swapchain image before yielding to the event loop.
        // Only a separate, untimed run performs readback of full images.
        const end=capture?grab():null;
        const image=capture&&png?e.canvas.toDataURL():null;
        await fence();
        const ms=(performance.now()-t)/frames;
        return {ms,start,end,image,time:f.time,stats:capture?{
            triangles:e.stats[1],calls:e.stats[2],
            gpuGeometry:e.gpuGeometryStats?.(),visibility:e.visibilityBufferStats?.()
        }:null};
    },{at,frames,capture,png:arg.png});
}

try{
    const url=await tour();
    for(const [k,v] of new URLSearchParams(arg.query))url.searchParams.set(k,v);
    url.searchParams.set("capture","");
    mkdirSync(arg.out,{recursive:true});
    const args=["--enable-unsafe-webgpu","--enable-gpu","--use-angle=vulkan","--enable-features=Vulkan",
        "--ignore-gpu-blocklist","--disable-dev-shm-usage"];
    if(arg.software)args.push("--enable-unsafe-swiftshader","--use-vulkan=swiftshader","--use-webgpu-adapter=swiftshader");
    else args.push("--use-vulkan=native");
    browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,args});
    const gl=await launch(url,"webgl2"),gpu=await launch(url,"webgpu");
    const {duration,step,height}=gl.details;
    for(const key of ["duration","step","height"])assert.equal(gl.details[key],gpu.details[key]);
    const shots=arg.shots?arg.shots.split(",").map(Number):Array.from({length:duration/step},(_,i)=>i);
    const results={browser:browser.version(),gl:gl.details.device,gpu:gpu.details.device,width,height,
        frames,batches,query:arg.query,views:[]};
    for(const i of shots){
        assert(Number.isInteger(i)&&i>=0&&(i+1)*step<=duration+1e-6);
        const at=i*step+step*.42;
        const a=await run(gl.p,at,true),b=await run(gpu.p,at,true);
        assert(Math.abs(a.time-b.time)<1e-5,"Backend clocks diverged");
        const row={shot:i+1,at,end:round(a.time),static:compare(Buffer.from(a.start,"base64"),Buffer.from(b.start,"base64")),
            moving:compare(Buffer.from(a.end,"base64"),Buffer.from(b.end,"base64")),gl:a.stats,gpu:b.stats,glMs:[],gpuMs:[]};
        if(arg.png)for(const [name,data] of [["webgl2",a],["webgpu",b]])
            writeFileSync(join(arg.out,name+"-"+(i+1)+".png"),Buffer.from(data.image.split(",")[1],"base64"));
        for(let k=0;k<batches;k++){
            const order=[[gl.p,row.glMs],[gpu.p,row.gpuMs]];
            if((i+k)&1)order.reverse();
            for(const [p,series] of order)series.push(round((await run(p,at,false)).ms));
        }
        row.medianMs={gl:median(row.glMs),gpu:median(row.gpuMs)};
        results.views.push(row);
        console.log(row.shot,row.static.mae,row.moving.mae,row.medianMs);
        assert.deepEqual(errors,[]);
        writeFileSync(join(arg.out,"backends.json"),JSON.stringify(results,null,2)+"\n");
    }
    for(const view of results.views)for(const phase of ["static","moving"])
        assert(view[phase].mae<=+arg.tolerance,"Shot "+view.shot+" "+phase+" exceeded RGB tolerance");
}finally{
    try{await browser?.close()}finally{server?.kill()}
}
