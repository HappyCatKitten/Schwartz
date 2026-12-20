#!/usr/bin/env node
// Run directly against a hosted Cove build directory. The private loopback
// server meters compressed bytes and injects bad data without touching disk.
import assert from "node:assert/strict";
import {createReadStream, mkdirSync, readFileSync, statSync, writeFileSync} from "node:fs";
import {createServer} from "node:http";
import {join, resolve} from "node:path";
import {pathToFileURL} from "node:url";
import {parseArgs} from "node:util";

const {values:arg}=parseArgs({options:{
    site:{type:"string",default:"dist/site/scenes/smugglers-cove"},
    out:{type:"string",default:"dist/cove-geometry"},
    profile:{type:"string",default:"both"},width:{type:"string"},
    hardware:{type:"boolean"},png:{type:"boolean"}
}});
const profiles=arg.profile==="both"?["compact","full"]:[arg.profile];
assert(profiles.every(q=>["compact","full"].includes(q)));
const width=Number(arg.width||(arg.hardware?960:480)),height=Math.round(width*15/32);
assert(Number.isInteger(width)&&width>=320&&width<=2048);
const source=resolve(arg.site),out=resolve(arg.out);
mkdirSync(out,{recursive:true});
const html=readFileSync(join(source,"index.html"),"utf8");
const {network}=JSON.parse(html.match(/<script id="stage" type="application\/json">(.*?)<\/script>/s)[1]);
const {models,resident}=network.geometry;
const root=new Set(models.map(m=>m.parts[0][0]));
const pages=new Set(models.flatMap(m=>m.parts.slice(1).map(a=>a[0])));
const staticRuns=new Set(resident.map(a=>a[0]));
const size=jobs=>jobs.reduce((s,j)=>s+j[1],0);
const first=size(models.map(m=>m.parts[0]));
const report={width,height,models:models.length,rootBytes:first,staticBytes:size(resident),
    archiveBytes:size(models.flatMap(m=>m.parts)),profiles:{}};
let traffic,failure=null;
const server=createServer((req,res)=>{
    const path=req.url.split("?")[0];
    if(path==="/")return res.writeHead(200,{"Content-Type":"text/html; charset=utf-8"}).end(html);
    const match=/^\/chunks\/([a-f0-9]{64})\.bin$/.exec(path);
    if(!match)return res.writeHead(404).end();
    const hash=match[1],file=join(source,"chunks",hash+".bin"),n=statSync(file).size;
    const type=root.has(hash)?"root":pages.has(hash)?"detail":staticRuns.has(hash)?"static":"common";
    traffic[type]+=n;
    if(traffic.seen.has(hash))traffic.repeats++;
    traffic.seen.add(hash);
    res.writeHead(200,{"Content-Type":"application/octet-stream","Content-Length":n,"Cache-Control":"no-store"});
    if(failure===type){
        failure=null;
        const data=readFileSync(file);
        data[0]^=1;
        return res.end(data);
    }
    createReadStream(file).pipe(res);
});
const playwright=process.env.SCHWARTZ_PLAYWRIGHT;
const {chromium}=await import(playwright?pathToFileURL(resolve(playwright)).href:"playwright");
const args=arg.hardware?["--ignore-gpu-blocklist","--enable-gpu","--use-angle=vulkan",
    "--enable-features=Vulkan","--disable-vulkan-surface"]:["--use-angle=swiftshader","--enable-unsafe-swiftshader"];
const browser=await chromium.launch({executablePath:process.env.CHROME_BIN,args});
const errors=[];
async function open(quality,mode,missing=0){
    traffic={seen:new Set(),root:0,detail:0,static:0,common:0,repeats:0};
    const p=await browser.newPage({viewport:{width,height}});
    p.on("pageerror",error=>errors.push(error.message));
    // This test instruments WebGL framebuffer binds for the shadow checks.
    await p.goto("http://127.0.0.1:"+server.address().port+"/?capture&backend=webgl2&quality="+quality+"&geometry="+mode);
    await p.waitForFunction(()=>window.film||document.querySelector("#progress").hidden,null,{timeout:120000});
    const result=await p.evaluate(({width,height})=>{
        if(!window.film)throw Error(document.querySelector("#state").textContent);
        const {e,geometry}=film;
        e.canvas.width=width;e.canvas.height=height;
        return {...geometry.stats(),quality:e.quality,device:e.device.name};
    },{width,height});
    report.device=result.device;
    assert.equal(result.quality,quality==="compact"?2:3);
    assert.equal(result.mode,mode);
    assert.equal(result.failures,missing);
    assert.equal(traffic.static,mode==="resident"&&quality==="full"?report.staticBytes:0);
    assert.equal(traffic.root,mode==="resident"?0:first);
    assert.equal(result.mounted,mode==="resident"?0:models.length-missing);
    assert.equal(traffic.detail,0,"The opening sea view must not fetch hidden detail.");
    return p;
}

// Measure an already settled view. Count the two actual framebuffer binds so
// a broken cache cannot hide behind an unchanged list of primary draws.
function sample(){
    const f=film,e=f.e,d=e.device,gl=e.canvas.getContext("webgl2");
    const pixel=new Uint8Array(4),sync=()=>gl.readPixels(0,0,1,1,gl.RGBA,gl.UNSIGNED_BYTE,pixel);
    const bind=gl.bindFramebuffer,times=[],calls=[],cpu=[],shadows=[0,0];
    gl.bindFramebuffer=function(target,object){
        if(target===gl.FRAMEBUFFER&&object){
            if(object===d.targets[4]?.fbo)shadows[0]++;
            if(object===d.targets[5]?.fbo)shadows[1]++;
        }
        return bind.call(this,target,object);
    };
    try{
        sync();
        for(let i=0;i<3;i++){
            const start=performance.now();
            for(let j=0;j<8;j++){
                f.draw(0);
                cpu.push(e.cpuMs);
                calls.push(e.stats[0]);
            }
            sync();
            times.push((performance.now()-start)/8);
        }
    }finally{gl.bindFramebuffer=bind}
    if(gl.getError()!==gl.NO_ERROR)throw Error("GPU sync failed");
    const median=a=>+a.sort((x,y)=>x-y)[Math.floor(a.length/2)].toFixed(3);
    return {frames:24,shadowRefreshes:shadows,syncMs:median(times),cpuMs:median(cpu),
        draws:median(calls),maxDraws:Math.max(...calls),mainTriangles:e.stats[4]};
}

// Snapshots always run with a fixed clock, matching TAA phase and camera. Each
// readback synchronizes the GPU. Loading and readback do not count as CPU time.
async function shot({time,image=true,inject=false}){
    const f=film,e=f.e,gl=e.canvas.getContext("webgl2");
    const start=performance.now();
    f.seek(time);
    const initial=e.geometryStats();
    let frames=0,s=initial;
    while((s.pending||s.requested||s.uploads)&&!(inject&&s.faults&&!s.pending)){
        if(++frames>100||performance.now()-start>45000)throw Error("Page queue failed to converge "+JSON.stringify(s));
        await new Promise(resolve=>setTimeout(resolve,12));
        f.draw(0);s=e.geometryStats();
    }
    if(!inject&&(s.faults||s.lastError))throw Error(s.lastError||"Unexpected stream failure");
    const {instances,sourceTriangles,triangles,calls,pages,resident,gpuBytes,limited,errorPx,faults,fallbacks}=s;
    const result={time,instances,sourceTriangles,triangles,calls,pages,resident,gpuBytes,limited,errorPx,
        faults,fallbacks,frames,initialFallbacks:initial.fallbacks,
        fetched:f.geometry.stats().fetched,requests:f.geometry.stats().requests};
    if(image){
        const {width:w,height:h}=e.canvas;
        e.api.rewind_effects?.();e.reset=true;
        for(let i=0;i<16;i++)f.draw(0);
        const rgba=new Uint8Array(w*h*4);
        gl.readPixels(0,0,w,h,gl.RGBA,gl.UNSIGNED_BYTE,rgba);
        let b64="";
        for(let i=0;i<rgba.length;i+=32768)b64+=String.fromCharCode(...rgba.subarray(i,i+32768));
        result.pixels=btoa(b64);
        result.camera=e.camera.slice();
    }
    if(gl.isContextLost()||gl.getError()!==gl.NO_ERROR)throw Error("WebGL error at "+time);
    return result;
}
async function capture(p,time,name){
    const result=await p.evaluate(shot,{time});
    const raw=Buffer.from(result.pixels,"base64");
    delete result.pixels;
    if(arg.png){
        const png=await p.evaluate(()=>{
            film.draw(0);
            return film.e.canvas.toDataURL("image/png").split(",")[1];
        });
        writeFileSync(join(out,name+".png"),Buffer.from(png,"base64"));
    }
    return {result,raw};
}
function difference(a,b){
    assert.deepEqual(a.result.camera,b.result.camera);
    const x=a.raw,y=b.raw;
    let abs=0,sq=0,large=0;
    for(let i=0;i<x.length;i+=4){
        let max=0;
        for(let c=0;c<3;c++){
            const d=Math.abs(x[i+c]-y[i+c]);
            abs+=d;sq+=d*d;max=Math.max(max,d);
        }
        if(max>12)large++;
    }
    const n=width*height;
    return {mae:+(abs/(3*n)).toFixed(4),psnrDb:sq?+(10*Math.log10(3*n*255**2/sq)).toFixed(2):null,
        over12Pct:+(100*large/n).toFixed(3)};
}
async function verify(profile){
    const time=9,run=report.profiles[profile]={};
    const original=await open(profile,"resident");
    const reference=await capture(original,time,profile+"-resident");
    run.resident=reference.result;
    run.residentPerformance=await original.evaluate(sample);
    run.residentBytes=traffic.common+traffic.static;
    assert.equal(traffic.root+traffic.detail+traffic.repeats,0);
    await original.close();
    const p=await open(profile,"stream");
    run.startupBytes=traffic.common+traffic.root;
    run.tour=[];
    let active=0,shared=false;
    for(const t of [1,5,9,13,17,21,25,29]){
        const row=await p.evaluate(shot,{time:t,image:false});
        run.tour.push(row);
        if(row.instances)active++;
        if(row.pages>row.calls)shared=true;
        assert.equal(row.fetched,traffic.root+traffic.detail);
        assert.equal(traffic.static,0);
        assert.equal(row.fallbacks,0);
    }
    run.tourBytes=traffic.common+traffic.root+traffic.detail;
    run.repeatGETs=traffic.repeats;
    assert.equal(run.repeatGETs,0,"The eight views should fit without fetching the same page twice.");
    assert(active>=3&&shared,"Expected several visible shots with instanced page draws.");
    assert(traffic.detail>0&&traffic.detail+traffic.root<report.archiveBytes);
    const normal=await capture(p,time,profile+"-stream");
    run.stream=normal.result;run.streamDifference=difference(reference,normal);
    run.streamPerformance=await p.evaluate(sample);
    assert(run.streamPerformance.shadowRefreshes.every(n=>n<12),"Stationary shadows were rebuilt continuously.");
    assert(run.streamPerformance.shadowRefreshes.every((n,i)=>n<=run.residentPerformance.shadowRefreshes[i]+1));
    assert(run.stream.pages>run.stream.instances&&run.stream.sourceTriangles>run.stream.triangles);
    await p.keyboard.press("r");
    await p.selectOption("#fx-geometry","pages");
    const colored=await capture(p,time,profile+"-pages");
    run.colors=difference(normal,colored);
    assert(run.colors.mae>.05,"No page coloration in the cliff view.");
    assert.match(await p.textContent("#geometry-stats"),/pages in memory/);
    await p.selectOption("#fx-geometry","roots");
    assert.equal(await p.evaluate(()=>film.e.geometryStats().resident),models.length);
    const coarse=await capture(p,time,profile+"-coarse");
    run.coarseDifference=difference(reference,coarse);
    await p.evaluate(n=>film.e.setGeometryBudget({pages:n,triangles:1}),models.length);
    await p.selectOption("#fx-geometry","stream");
    run.pressure=await p.evaluate(shot,{time,image:false});
    assert.equal(run.pressure.resident,models.length);
    assert(run.pressure.limited>0&&run.pressure.pages===run.pressure.instances);
    await p.evaluate(()=>film.e.setGeometryBudget({pages:2048,bytes:128<<20,triangles:1<<24}));
    await p.selectOption("#fx-geometry-error","0");
    const fine=await capture(p,time,profile+"-maximum");
    run.maximum=fine.result;run.maximumDifference=difference(reference,fine);
    assert.equal(run.maximum.limited+run.maximum.errorPx,0);
    assert(run.maximum.triangles>=run.stream.triangles);
    if(profile==="full"){
        assert(run.streamDifference.mae<2.5&&run.maximumDifference.mae<1.5,
            "Visible divergence from the original full-resolution scans");
        assert(run.startupBytes<run.residentBytes);
    }
    await p.selectOption("#fx-geometry","roots");
    failure="detail";
    await p.selectOption("#fx-geometry","stream");
    run.failure=await p.evaluate(shot,{time,image:false,inject:true});
    assert.equal(failure,null);
    assert(run.failure.faults>0&&run.failure.fallbacks>0&&run.failure.triangles>0);
    await p.close();
    if(profile==="compact"){
        failure="root";
        const partial=await open(profile,"roots",1);
        assert.equal(failure,null);
        const fallback=await partial.evaluate(shot,{time,image:false});
        assert.equal(fallback.resident,models.length-1);
        assert.equal(traffic.detail,0);
        await partial.close();
    }
    console.log(profile,JSON.stringify({transfer:[run.residentBytes,run.startupBytes,run.tourBytes],
        repeatGETs:run.repeatGETs,stream:run.streamDifference,maximum:run.maximumDifference,colors:run.colors}));
}
try{
    await new Promise(resolve=>server.listen(0,"127.0.0.1",resolve));
    for(const profile of profiles)await verify(profile);
    assert.deepEqual(errors,[]);
}finally{
    await browser.close();server.close();
    writeFileSync(join(out,"geometry.json"),JSON.stringify(report,null,2)+"\n");
}
