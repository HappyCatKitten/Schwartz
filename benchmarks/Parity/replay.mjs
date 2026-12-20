#!/usr/bin/env node
// Trusted local Lower Sector player only. Never serve a project directory.
import assert from "node:assert/strict";
import {timingOptions,explanation,summarise} from "./cadence.mjs";
import {execFileSync, spawn} from "node:child_process";
import {createHash, randomBytes} from "node:crypto";
import {once} from "node:events";
import {createReadStream, existsSync, mkdirSync, readFileSync, statSync, writeFileSync} from "node:fs";
import {createServer} from "node:http";
import {join, resolve} from "node:path";
import {pipeline} from "node:stream/promises";
import {fileURLToPath, pathToFileURL} from "node:url";
import {parseArgs} from "node:util";

const string=()=>({type:"string"}),flag=()=>({type:"boolean"});
const {values:arg}=parseArgs({options:{
    site:string(),out:string(),root:string(),route:string(),frames:string(),stills:string(),
    width:string(),until:string(),warmup:string(),backend:string(),
    sustained:string(),batch:string(),headed:flag(),
    film:flag(),timings:flag(),"light-off":flag(),"no-taa":flag()
}});
const here=fileURLToPath(new URL(".",import.meta.url));
const root=resolve(arg.root??join(here,"../.."));
const site=resolve(arg.site??"dist/site/scenes/lower-sector");
const route=arg.route??"street",backend=arg.backend??"webgpu";
assert(["street","bridge"].includes(route)&&["webgpu","webgl2"].includes(backend));
const out=resolve(arg.out??"dist/parity",route);
const width=Number(arg.width??1920),height=width*9/16;
const until=Number(arg.until??1199),warmup=Number(arg.warmup??32);
assert(Number.isInteger(width)&&width>=320&&width<=4096&&width%32===0,"Use width divisible by 32");
assert(Number.isInteger(until)&&until>=0&&until<1200&&Number.isInteger(warmup)&&warmup>=0&&warmup<=300);
const timings=!!arg.timings,film=!!arg.film;
const config=timingOptions(arg,warmup);
assert(!(timings&&(film||arg.frames||arg.stills)),"Timing pass excludes readbacks and stamps");
const hash=x=>createHash("sha256").update(x).digest("hex");
const pathData=execFileSync(process.env.PYTHON??"python3",[join(here,"route.py"),route]);
const sequence=JSON.parse(pathData);
assert.equal(sequence.frames.length,1200);
assert.equal(sequence.fps,60);
const list=s=>s==="all"?Array.from({length:until+1},(_,i)=>i):s.split(",").map(token=>{
    assert(/^\d{1,4}$/.test(token)&&Number(token)<=until,"Expected zero-based frame within route");
    return Number(token);
});
const fixed=[0,1,180,360,430,431,510,588,589,599,600,719,720,733,734,785,919,920,1060,1198,1199];
const regular=Array.from({length:27},(_,i)=>Math.round((i+.5)*1200/27)+4);
const defaults=[...new Set([...fixed,...regular])].sort((a,b)=>a-b);
assert.equal(defaults.length,48);
const stills=new Set(arg.stills?list(arg.stills):[]);
const marks=timings||config?[]:[...new Set([...(arg.frames?list(arg.frames):defaults.filter(f=>f<=until)),...stills])].sort((a,b)=>a-b);
const digest=hash(readFileSync(join(site,"index.html")));
const baseName=config?.mode??(timings?"timing":"replay");
const {chromium}=await import(process.env.SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(process.env.SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const {png}=await import(pathToFileURL(join(root,"tests/showcase/rgba.mjs")).href);
const sink="/read-"+randomBytes(18).toString("hex");
const total=width*height*4, captures=[], errors=[];
const options=["--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-gpu",
    "--use-angle=vulkan","--enable-features=Vulkan","--disable-dev-shm-usage",
    "--use-vulkan=native","--disable-gpu-shader-disk-cache"];
mkdirSync(out,{recursive:true});
const filename=join(out,baseName+".json");
assert(!existsSync(filename),"Choose a fresh output directory");
let video, encoded, browser;
const server=createServer(async(req,res)=>{
    try{
        const path=new URL(req.url,"http://127.0.0.1").pathname;
        if(req.method==="POST"&&path===sink){
            const frame=Number(req.headers["x-frame"]);
            assert.equal(req.headers.origin,origin);
            assert.equal(Number(req.headers["content-length"]),total);
            assert(Number.isInteger(frame)&&frame>=0&&frame<=until);
            assert(film?frame===captures.length:stills.has(frame)&&frame>(captures.at(-1)?.frame??-1));
            const chunks=[];
            for await(const part of req)chunks.push(part);
            const bytes=Buffer.concat(chunks);
            assert.equal(bytes.length,total);
            captures.push({frame,sha256:hash(bytes)});
            if(stills.has(frame))writeFileSync(join(out,`frame-${String(frame).padStart(4,"0")}.png`),
                png(bytes,width,height),{flag:"wx"});
            if(video)await new Promise((ok,no)=>video.stdin.write(bytes,e=>e?no(e):ok()));
            res.writeHead(204);res.end();
            return;
        }
        let source, mime;
        if(path==="/"||path==="/index.html"){
            source=join(site,"index.html");mime="text/html; charset=utf-8";
        }else if(path==="/cadence.mjs"&&config){
            source=join(here,"cadence.mjs");mime="text/javascript";
        }else if(path==="/read.mjs"){
            source=join(root,"tests/webgpu_web.mjs");mime="text/javascript";
        }else if(/^\/chunks\/[a-f0-9]{64}\.bin$/.test(path)){
            source=join(site,path);mime="application/octet-stream";
        }
        if(req.method!=="GET"||!source){res.writeHead(404);res.end();return}
        // Browser interception serializes multi-megabyte request bodies through
        // DevTools. Apply the local-only policy at the document for films.
        if(film)res.setHeader("Content-Security-Policy",[
            "default-src 'self' data: blob:","connect-src 'self'",
            "script-src 'self' blob: 'unsafe-inline' 'wasm-unsafe-eval'",
            "style-src 'self' 'unsafe-inline'","frame-ancestors 'none'",
            "object-src 'none'","form-action 'none'","base-uri 'none'"
        ].join("; "));
        res.writeHead(200,{"Content-Type":mime,"Content-Length":statSync(source).size,
            "Cache-Control":"no-store","Cross-Origin-Opener-Policy":"same-origin",
            "Cross-Origin-Embedder-Policy":"require-corp"});
        await pipeline(createReadStream(source),res);
    }catch(error){
        errors.push(String(error));
        if(!res.headersSent)res.writeHead(500);
        res.end();
    }
});
server.listen(0,"127.0.0.1");await once(server,"listening");
const origin="http://127.0.0.1:"+server.address().port;

// Return stamps from the renderer’s post-draw telemetry. On WebGPU, also
// preserve the exact jittered matrix submitted to the frame uniform buffer.
async function play({sequence,width,height,until,warmup,backend,marks,images,sink,
                     lampDisabled,taa,film,timings,config}){
    const fail=(ok,message)=>{if(!ok)throw Error(message)};
    const {film:player}=window, e=player.e,d=e.device;
    const queue=d.gpu?.queue;
    fail(e.backend===backend&&e.quality===3&&player.mode===1,"Unexpected backend, quality or camera mode");
    fail(!/swiftshader|llvmpipe|lavapipe|software raster/i.test(d.name)&&!d.gpu?.adapterInfo?.isFallbackAdapter,
        "Expected hardware graphics");
    fail(new Uint8Array(new Uint16Array([1]).buffer)[0]===1,"Expected little endian");
    const {readFrame}=await import("/read.mjs");
    e.canvas.width=width;e.canvas.height=height;
    e.taa=taa;player.seek(0);
    const origin=e.camera.slice();
    fail(origin.every((v,i)=>Math.abs(v-sequence.frames[0].camera[i])<1e-5),"Mismatched first camera");
    const sun=e.settings[4],sunSource=0.013689816424814375;
    fail(Math.abs(sun-16.5)<.001,"Expected Lower Sector daylight");
    const cd=.055,radius=3.85,rgb=[.09,.65,1],power=cd*sun/sunSource;
    const row=e.createActor(15,sequence.lamp);
    row[2]=4;
    row.splice(12,3,...rgb.map(Math.sqrt));
    row[17]=0;row[27]=radius;
    const actor=e.addActor(row);
    e.updateActors();e.api.rewind_effects();
    e.reset=true;
    const wait=async()=>{
        if(queue)await queue.onSubmittedWorkDone();
        else d.gl.finish();
    };
    const meta={name:sequence.route,backend:e.backend,adapter:d.name,quality:e.quality,taa:e.taa,
        origin,fps:sequence.fps,size:[width,height],warmup,
        lamp:{actor,position:sequence.lamp,rgb,radius,cd,sun,sunSource,power,disabled:lampDisabled}};
    let active=false;
    function draw(i){
        const s=sequence.frames[i];
        const on=!!s.light&&!lampDisabled;
        // Actor uploads reset temporal state. Mirror the upload in the control.
        const switched=active!==!!s.light;
        if(switched){
            row[17]=on?power:0;
            e.updateActors();
            active=!!s.light;
        }
        e.camera=s.camera;
        // Normal lamp changes invalidate TAA through the material upload.
        e.reset=s.cut||(lampDisabled&&switched);
        e.draw(i===0?0:1/sequence.fps);
        return on;
    }
    if(config){
        const {sustained}=await import("/cadence.mjs");
        const data=await sustained({config,e,sequence,warmup,until,width,height,readFrame,wait,draw});
        return {meta,samples:[],data};
    }
    for(let i=0;i<warmup;i++){
        e.draw(0);
        if(i%8===7)await wait();
    }
    await wait();
    const frames=new Set(marks),save=new Set(images),samples=[],times=[];
    let record=false,submitted=null;
    const original=d.write;
    if(queue&&!timings){
        d.write=function(old,usage,ptr,n,label){
            if(record&&label==="frame"){
                const frame=new Float32Array(this.memory.buffer,ptr,84);
                submitted={clip:Array.from(frame.slice(0,16)),eye:Array.from(frame.slice(80,83))};
            }
            return original.apply(this,arguments);
        };
    }
    let sending=Promise.resolve();
    let transferError=null;
    const upload=async(bytes,i)=>{
        const res=await fetch(sink,{method:"POST",headers:{"X-Frame":String(i)},body:new Blob([bytes])});
        fail(res.ok,"Frame transfer failed at "+i);
    };
    const start=performance.now();
    for(let i=0;i<=until;i++){
        const s=sequence.frames[i];
        record=frames.has(i);
        submitted=null;
        const t0=timings?performance.now():0;
        const on=draw(i);
        if(timings){
            const t1=performance.now();
            await wait();
            const t2=performance.now();
            times.push([t1-t0,t2-t1,t2-t0]);
        }else{
            if(record){
                const a=e.stats;
                fail(a[6]===width&&a[7]===height&&a[1]>0&&a[15]===0,"Bad frame or dimensions");
                const pose=a.slice(8,14);
                fail(pose.every((v,j)=>v===Math.fround(s.camera[j])),"Camera diverged at "+i);
                if(queue)fail(submitted&&submitted.eye.every((v,j)=>v===pose[j]),"GPU eye diverged at "+i);
                const cameraBytes=Array.from(new Uint8Array(pose.buffer),
                    v=>v.toString(16).padStart(2,"0")).join("");
                samples.push({frame:i,seconds:i/sequence.fps,simulation:a[14],
                    cut:s.cut,lamp:on,camera:Array.from(pose),cameraLE:cameraBytes,
                    clip:Array.from(a.slice(16,32)),gpuClip:submitted?.clip??null,
                    triangles:a[1],draws:a[0],passes:a[5]});
            }
            if(film||save.has(i)){
                const pixels=await readFrame(e);
                // Keep one upload in flight, ordered, with one following readback.
                await sending;
                if(transferError)throw transferError;
                sending=upload(pixels,i).catch(error=>{transferError=error});
            }else if(i%4===3)await wait();
        }
        if(queue)fail(!d.error,String(d.error));
    }
    await sending;
    if(transferError)throw transferError;
    await wait();
    if(!queue)fail(!d.gl.isContextLost()&&!d.gl.getError(),"Failed WebGL draw");
    const wall=performance.now()-start;
    if(queue&&!timings)d.write=original;
    return {meta,samples,times,wall};
}

try{
    if(film){
        video=spawn("ffmpeg",["-nostdin","-v","error","-n","-f","rawvideo","-pix_fmt","rgba",
            "-video_size",width+"x"+height,"-r","60","-i","pipe:0","-an","-c:v","libx264",
            "-preset","veryfast","-threads","3","-pix_fmt","yuv420p","-crf","17",
            "-movflags","+faststart",join(out,"replay.mp4")],{stdio:["pipe","ignore","inherit"]});
        video.stdin.on("error",err=>errors.push(String(err)));
        video.on("error",err=>errors.push(String(err)));
        encoded=new Promise(resolve=>video.once("close",resolve));
    }
    browser=await chromium.launch({executablePath:process.env.CHROME_BIN,headless:!arg.headed,args:options});
    const p=await browser.newPage({viewport:{width,height},reducedMotion:"reduce"});
    p.setDefaultTimeout(90000);
    p.on("pageerror",err=>errors.push(String(err)));
    if(!film)await p.route("**/*",r=>{
        const url=new URL(r.request().url());
        return url.origin===origin||["data:","blob:"].includes(url.protocol)?r.continue():r.abort();
    });
    const url=new URL(origin);
    url.search=new URLSearchParams({capture:"",backend,quality:"full",camera:route==="street"?1:2,light:"day"});
    await p.goto(url.href,{waitUntil:"domcontentloaded"});
    await p.waitForFunction(()=>window.film||document.querySelector("#progress")?.hidden);
    assert.deepEqual(errors,[]);
    const evaluation=p.evaluate(play,{sequence,width,height,until,warmup,config,
        backend,marks,images:[...stills],sink,lampDisabled:!!arg["light-off"],taa:!arg["no-taa"],film,timings});
    let timer,reply;
    try{
        const deadline=new Promise((_,reject)=>{
            timer=setTimeout(()=>reject(Error("Timed out waiting for benchmark frames")),300000);
        });
        reply=await (config?Promise.race([evaluation,deadline]):evaluation);
    }finally{clearTimeout(timer)}
    const {meta,samples,times,wall,data}=reply;
    if(video){video.stdin.end();assert.equal(await encoded,0,"FFmpeg failed")}
    assert.deepEqual(errors,[]);
    assert.deepEqual(samples.map(v=>v.frame),marks);
    assert.equal(captures.length,film?until+1:stills.size);
    Object.assign(meta,{frames:until+1,indexSha256:digest,routeSha256:hash(pathData),
        matrixOrder:"column-major clip from world, gpuClip includes temporal jitter",
        browser:browser.version(),query:url.search});
    const result={schema:1,meta};
    if(config){
        assert.equal(data.mode,config.mode);
        assert.equal(data.verifiedFrames,until+1);
        assert.equal(data.submitMs.length,until+1);
        assert.equal(data.canvasAttached,data.mode==="raf");
        assert.deepEqual(data.summary,summarise(data));
        Object.assign(result,data,{scope:explanation[data.mode]});
    }else if(timings){
        const columnNames=["submission","queueWait","total"];
        const summary={};
        for(const [j,key] of columnNames.entries()){
            const sorted=times.map(row=>row[j]).sort((a,b)=>a-b);
            const pct=q=>sorted[Math.ceil(q*sorted.length)-1];
            summary[key]={median:pct(.5),p95:pct(.95),p99:pct(.99),worst:pct(1)};
        }
        Object.assign(result,{scope:"Milliseconds with one completion wait per draw. Includes CPU and GPU work, excludes presentation and image readback. Queue wait is not isolated GPU time.",
            note:"Single run on a shared host. Indicative, not a sustained throughput measurement.",
            summary,wall,columnNames,times});
    }else Object.assign(result,{samples,captures,scope:"Instrumented replay. Pixel hashes cover raw RGBA8 before optional compression."});
    writeFileSync(filename,JSON.stringify(result,null,2)+"\n",{flag:"wx"});
    console.log(JSON.stringify({route,frames:until+1,stamps:samples.length,readbacks:config?2:captures.length,
        timing:config?data.summary:result.summary?.total,adapter:meta.adapter,filename}));
}finally{
    if(browser)await browser.close();
    if(video&&!video.stdin.writableEnded)video.stdin.destroy();
    server.close();server.closeAllConnections();
}
