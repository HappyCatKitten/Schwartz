#!/usr/bin/env node
// Test a real hosted Cove package. Each policy starts in its own browser
// context. Mesh body sizes come from the server, GPU bytes from the engine.
import assert from "node:assert/strict";
import {createReadStream,readFileSync,statSync,writeFileSync} from "node:fs";
import {createServer} from "node:http";
import {join,resolve} from "node:path";
import {pathToFileURL} from "node:url";
import {parseArgs} from "node:util";

const {values:arg}=parseArgs({options:{
    site:{type:"string",default:"dist/site/scenes/smugglers-cove"},
    profile:{type:"string",default:"compact"},out:{type:"string"},
    width:{type:"string"},hardware:{type:"boolean"},tour:{type:"boolean"}
}});
const profiles=arg.profile==="both"?["compact","full"]:[arg.profile];
assert(profiles.every(q=>["compact","full"].includes(q)));
const width=Number(arg.width||(arg.hardware?900:384)),height=Math.round(width*9/16);
assert(Number.isInteger(width)&&width>=320&&width<=1920);
const times=arg.tour?[5,9,13,17,21,1,25,29]:[5];
const site=resolve(arg.site),html=readFileSync(join(site,"index.html"),"utf8");
const {network}=JSON.parse(html.match(/<script id="stage" type="application\/json">(.*?)<\/script>/s)[1]);
const {models}=network.geometry;
const roots=new Set(models.map(m=>m.parts[0][0]));
const details=new Set(models.flatMap(m=>m.parts.slice(1).map(p=>p[0])));
const rootBytes=models.reduce((sum,m)=>sum+m.parts[0][1],0);
const report={width,height,times,rootBytes,profiles:{}};
let meter;
const server=createServer((req,res)=>{
    const path=req.url.split("?")[0];
    if(path==="/")return res.writeHead(200,{"Content-Type":"text/html; charset=utf-8"}).end(html);
    if(path==="/frames.mjs")return res.writeHead(200,{"Content-Type":"text/javascript"})
        .end(readFileSync(new URL("../webgpu_web.mjs",import.meta.url)));
    const hash=/^\/chunks\/([a-f0-9]{64})\.bin$/.exec(path)?.[1];
    if(!hash)return res.writeHead(404).end();
    const file=join(site,"chunks",hash+".bin"),n=statSync(file).size;
    if(roots.has(hash)||details.has(hash)){
        meter.requests++;
        meter[roots.has(hash)?"rootBytes":"detailBytes"]+=n;
    }
    res.writeHead(200,{"Content-Type":"application/octet-stream","Content-Length":n,"Cache-Control":"no-store"});
    createReadStream(file).pipe(res);
});

async function shot({time,samples}){
    const {readFrame}=await import("/frames.mjs");
    const {e,geometry}=film,queue=e.device.gpu.queue;
    const before=geometry.stats();
    let stable=0,frames=0;
    film.seek(time);
    for(;;){
        frames++;
        const c=e.geometryStats(),g=e.gpuGeometryStats();
        if(e.device.error||c.faults||c.lastError||g.rejected||g.feedback.error||g.traversal.error||
            c.resident>c.budget.pages||c.gpuBytes>c.budget.bytes||frames>120)
            throw Error("Page queue failed "+JSON.stringify([c,g,e.device.error]));
        stable=c.pending||c.requested||c.uploads||c.fallbacks?0:stable+1;
        if(stable>=3)break;
        await queue.onSubmittedWorkDone();
        await new Promise(resolve=>setTimeout(resolve,7));
        film.draw(0);
    }
    const settled=geometry.stats();
    // Give each policy the same temporal phase and clock, independent of
    // the number of frames it took to receive the required mesh pages.
    e.api.rewind_effects();
    e.reset=true;
    for(let i=0;i<samples;i++){
        film.draw(0);
        if(i%3===2&&i+1!==samples)await queue.onSubmittedWorkDone();
    }
    const rgba=await readFrame(e),cut=await e.readGpuGeometry();
    let pixels="";
    for(let i=0;i<rgba.length;i+=16384)pixels+=String.fromCharCode(...rgba.subarray(i,i+16384));
    const after=geometry.stats();
    if(after.fetched!==settled.fetched||after.failures||e.device.error)
        throw Error("Unstable settled view "+JSON.stringify([after,settled,e.device.error]));
    return {time,frames,requests:after.requests-before.requests,bytes:after.fetched-before.fetched,
        readback:settled.readbackBytes-before.readbackBytes,pages:cut?.pages??0,
        triangles:cut?.triangles??0,camera:e.camera.slice(),pixels:btoa(pixels)};
}

async function switches(){
    const {e,inputs,geometry}=film,queue=e.device.gpu.queue;
    const selector=inputs.get("geometry-demand"),label=document.querySelector("#geometry-stats");
    const check=(ok,message)=>{if(!ok)throw Error(message)};
    document.querySelector("#effects").click();
    film.seek(5);
    async function choose(id,value,expected,disabled=false){
        await queue.onSubmittedWorkDone();
        await new Promise(resolve=>setTimeout(resolve,0));
        const input=inputs.get(id);
        check(input&&!input.disabled,"Unavailable control "+id);
        if(input.type==="checkbox")input.checked=value;
        else input.value=value;
        input.dispatchEvent(new Event("change"));
        const g=e.gpuGeometryStats(),s=geometry.stats();
        check(film.time===5&&s.demand===expected&&selector.disabled===disabled,"Stale demand "+JSON.stringify(s));
        check(g.feedback.enabled===(expected==="feedback")&&g.traversal.enabled===(expected==="traversal"),
            "Conflicting GPU request modes");
        check(!e.device.error&&!e.geometryStats().faults,"GPU or page failure");
    }
    await choose("geometry-demand","feedback","feedback");
    check(!e.gpuGeometryStats().traversal.workspaceBytes,"Traversal buffers survived shutdown");
    await choose("geometry-demand","cpu","cpu");
    check(!e.gpuGeometryStats().feedback.workspaceBytes,"Feedback buffers survived shutdown");
    await choose("geometry-demand","traversal","traversal");
    await choose("geometry-raster","cpu","cpu",true);
    await choose("geometry-raster","combined","traversal");
    check(e.visibilityBufferStats().enabled,"Visibility buffer unavailable");
    await choose("geometry-raster","hiz","traversal");
    if(inputs.has("temporal")){
        const taa=e.taa;
        await choose("temporal",!taa,"traversal");
        check(e.taa!==taa,"Temporal toggle failed");
        await choose("temporal",taa,"traversal");
    }
    await choose("geometry","roots","cpu",true);
    check(e.geometryStats().resident===geometry.stats().mounted,"Coarse mode retained fine pages");
    await choose("geometry","pages","traversal");
    await choose("geometry","stream","traversal");
    const query=new URLSearchParams(location.search);
    check(query.get("demand")==="traversal"&&query.get("raster")==="hiz","Stale link");
    check(label.textContent.includes("mesh data")&&label.textContent.includes("GPU readback"),"Missing counters");
}

const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const args=["--ignore-gpu-blocklist","--enable-gpu","--use-angle=vulkan","--enable-features=Vulkan",
    "--disable-vulkan-surface","--enable-unsafe-webgpu"];
if(!arg.hardware)args.push("--enable-unsafe-swiftshader","--use-vulkan=swiftshader");
const browser=await chromium.launch({executablePath:CHROME_BIN,args});
const errors=[];
async function run(quality,demand,refs,backend="webgpu"){
    meter={rootBytes:0,detailBytes:0,requests:0};
    const p=await browser.newPage({viewport:{width,height}});
    p.on("pageerror",error=>errors.push(String(error)));
    const params=new URLSearchParams({quality,backend,geometry:"stream",raster:"hiz",capture:""});
    if(demand!=="cpu")params.set("demand",demand);
    try{
        await p.goto("http://127.0.0.1:"+server.address().port+"/?"+params);
        await p.waitForFunction(()=>window.film||document.querySelector("#progress").hidden,null,{timeout:120000});
        const start=await p.evaluate(({width,height})=>{
            if(!window.film)throw Error(document.querySelector("#state").textContent);
            const {e,geometry,inputs}=film;
            e.canvas.width=width;e.canvas.height=height;
            return {...geometry.stats(),backend:e.backend,device:e.device.name,quality:e.quality,
                selector:inputs.get("geometry-demand")?.value};
        },{width,height});
        assert.equal(start.backend,backend);
        assert.equal(start.quality,quality==="compact"?2:3);
        assert.equal(start.mode,"stream");
        assert.equal(start.rootBytes,rootBytes);
        assert.equal(start.mounted,models.length);
        assert.equal(start.detailBytes,0);
        if(backend==="webgl2"){
            assert.equal(start.demand,"cpu");
            assert.equal(start.selector,undefined);
            return;
        }
        report.device=start.device;
        if(arg.hardware)assert(!/swiftshader|llvmpipe/i.test(start.device));
        assert.equal(start.path,"hiz");
        assert.equal(start.selector,demand);
        assert.equal(start.demand,demand);
        const shots=[];
        for(const time of times){
            const result=await p.evaluate(shot,{time,samples:arg.tour?16:4});
            const data=Buffer.from(result.pixels,"base64");
            delete result.pixels;
            assert.equal(data.length,width*height*4);
            if(!refs.has(time))refs.set(time,{data,camera:result.camera});
            const ref=refs.get(time);
            assert.deepEqual(result.camera,ref.camera);
            delete result.camera;
            let abs=0,light=0;
            for(let i=0;i<data.length;i++)if(i%4!==3){
                abs+=Math.abs(data[i]-ref.data[i]);light+=data[i];
            }
            const n=width*height*3;
            result.mae=+(abs/n).toFixed(6);
            assert(light>n&&light<254*n&&result.mae<1,"Dark, saturated or mismatched image at "+time);
            shots.push(result);
        }
        const totals=await p.evaluate(()=>film.geometry.stats());
        for(const [key,value] of Object.entries(meter))assert.equal(totals[key],value,key);
        assert.equal(totals.fetched,meter.rootBytes+meter.detailBytes);
        assert(totals.detailBytes>0);
        const readback=shots.reduce((n,s)=>n+s.readback,0);
        assert.equal(readback>0,demand!=="cpu","Expected GPU readbacks only on an opt-in path");
        report.profiles[quality][demand]={requests:meter.requests,bytes:totals.fetched,readback,shots};
        console.log(quality,demand,totals.fetched,"mesh bytes,",readback,"readback bytes,",shots[0].frames,"frames");
        if(demand==="traversal")await p.evaluate(switches);
    }finally{await p.close()}
}
try{
    await new Promise(resolve=>server.listen(0,"127.0.0.1",resolve));
    for(const quality of profiles){
        const refs=new Map();
        report.profiles[quality]={};
        for(const policy of ["cpu","feedback","traversal"])await run(quality,policy,refs);
    }
    await run("compact","traversal",null,"webgl2");
    assert.deepEqual(errors,[]);
    if(arg.out)writeFileSync(arg.out,JSON.stringify(report,null,2)+"\n");
    console.log("Cove demand controls and transfers passed",report.device);
}finally{
    await browser.close();
    server.close();
}
