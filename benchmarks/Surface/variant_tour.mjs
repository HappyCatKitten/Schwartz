// Instrument a fresh browser for each WebGPU build. No pixel readback during either tour.
import assert from "node:assert/strict";
import {createHash} from "node:crypto";
import {png} from "../../tests/showcase/rgba.mjs";
import {readFileSync,writeFileSync,mkdirSync} from "node:fs";
import {resolve} from "node:path";
import {pathToFileURL} from "node:url";
import {parseArgs} from "node:util";

const string={type:"string"}, flag={type:"boolean"};
const {values:args}=parseArgs({options:{before:string,after:string,out:string,frames:string,
    hardware:flag,webgl:flag,images:string}});
const frames=Number(args.frames??120);
assert(args.before&&args.after&&args.out&&Number.isInteger(frames)&&frames>=8&&frames<=1200,
    "Use --before reference.mjs --after fixed.mjs --out fresh.json [--hardware] [--webgl] [--frames 120]");
const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");

async function tour({hardware,backend,frames,save}){
    const check=(ok,message)=>{if(!ok)throw new Error(message)};
    const ms=start=>Math.round((performance.now()-start)*1000)/1000;
    const ids=new WeakMap(), pipelines=[], errors=[];
    let active=new Set(), phase="startup";
    if(backend==="webgpu"){
        // Observe driver calls outside the engine. A missed creation in a helper
        // or a new pipeline with the same label must also fail the warm pass.
        for(const kind of ["Render","Compute"]){
            for(const suffix of ["","Async"]){
                const method="create"+kind+"Pipeline"+suffix;
                const create=GPUDevice.prototype[method];
                GPUDevice.prototype[method]=function(desc){
                    const record={id:pipelines.length+1,phase,label:desc.label,kind,sync:!suffix,
                        stages:[desc.vertex,desc.fragment,desc.compute].filter(Boolean)
                            .map(s=>[s.module.label,s.entryPoint]),
                        formats:desc.fragment?.targets?.map(x=>x?.format)??[]};
                    pipelines.push(record);
                    const start=performance.now();
                    const observe=pipe=>{
                        record.ms=ms(start);ids.set(pipe,record.id);return pipe;
                    };
                    const promise=create.call(this,desc);
                    return suffix?promise.then(observe):observe(promise);
                };
            }
            const proto=globalThis["GPU"+kind+"PassEncoder"].prototype, bind=proto.setPipeline;
            proto.setPipeline=function(pipeline){
                check(ids.has(pipeline),"Unknown WebGPU pipeline");
                active.add(ids.get(pipeline));
                return bind.call(this,pipeline);
            };
        }
    }
    const {createEngine}=await import("/engine.mjs");
    const width=960,height=540,canvas=Object.assign(document.createElement("canvas"),{width,height});
    document.body.style.margin=0;
    document.body.append(canvas);
    const start=performance.now();
    const e=await createEngine(canvas,0,{backend}), d=e.device, {gl,gpu}=d;
    try{
        const startupMs=ms(start);
        check(e.backend===backend&&(!hardware||!(/swiftshader|llvmpipe|lavapipe|software raster/i.test(d.name)
            ||gpu?.adapterInfo?.isFallbackAdapter)),"Unexpected adapter "+d.name);
        gpu?.addEventListener("uncapturederror",event=>errors.push(event.error.message));
        const healthy=()=>check(!d.error&&!errors.length&&(!gl||(!gl.isContextLost()&&!gl.getError())),
            String(d.error||errors[0]||"Invalid WebGL draw"));
        const drain=async()=>{if(gpu)await gpu.queue.onSubmittedWorkDone();else gl.finish();healthy()};
        const pose=e.camera.slice();
        const measure=async label=>{
            phase=label;active=new Set();
            const durations=[], count=pipelines.length, begin=performance.now();
            for(let i=0;i<frames;i++){
                const t=i/frames*2*Math.PI;
                e.camera=pose.slice();
                e.camera[0]+=.16*Math.sin(t);
                e.camera[3]-=.028*Math.sin(t);
                e.camera[4]+=.015*Math.sin(t*2);
                e.quality=Math.floor(i*4/frames);
                e.taa=i%24<12;
                e.reset=i===0;
                const at=performance.now();
                e.draw(1/60);
                durations.push(ms(at));
                check(e.stats[1]>0&&e.stats[6]===width&&e.stats[7]===height&&e.stats[15]===0,
                    "No geometry or unexpected frame size at "+i);
                if(i%8===7||i+1===frames)await drain();
            }
            const elapsedMs=ms(begin);
            durations.sort((a,b)=>a-b);
            return {frames,elapsedMs,newPipelines:pipelines.length-count,
                ids:[...active].sort((a,b)=>a-b),submitP95Ms:durations[Math.ceil(frames*.95)-1],
                submitMaxMs:durations.at(-1)};
        };
        // Bring optional link passes into the same cache without allocating links.
        if(gpu&&e.warmTransportLinks){
            phase="prewarm";
            await e.warmTransportLinks();
            const n=pipelines.length;
            await e.warmTransportLinks();
            check(n===pipelines.length&&!d.transportLinks,"Link warm-up did not reuse descriptors");
        }
        const first=await measure("first"), warm=await measure("warm");
        check(warm.newPipelines===0&&first.ids.join()===warm.ids.join()&&(!gpu||warm.ids.length>0),
            "Pipeline set changed on warm tour");
        phase="readback";e.camera=pose.slice();e.reset=true;e.quality=2;e.taa=false;
        e.draw(0);
        const hashes=[];
        let image;
        for(const slot of [0,8]){
            const bytes=new Uint8Array(width*height*4);
            if(gl){
                gl.bindFramebuffer(gl.READ_FRAMEBUFFER,slot?d.targets[6].fbo:null);
                gl.readBuffer(slot?gl.COLOR_ATTACHMENT2:gl.BACK);
                gl.readPixels(0,0,width,height,gl.RGBA,gl.UNSIGNED_BYTE,bytes);
                if(slot)gl.readBuffer(gl.COLOR_ATTACHMENT0);
                gl.bindFramebuffer(gl.READ_FRAMEBUFFER,null);
            }else{
                const buffer=gpu.createBuffer({size:bytes.length,
                    usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
                try{
                    const encoder=gpu.createCommandEncoder();
                    encoder.copyTextureToBuffer({texture:slot?d.textures[slot].tex:d.context.getCurrentTexture()},
                        {buffer,bytesPerRow:width*4},[width,height]);
                    gpu.queue.submit([encoder.finish()]);
                    await buffer.mapAsync(GPUMapMode.READ);
                    bytes.set(new Uint8Array(buffer.getMappedRange()));
                }finally{buffer.destroy()}
            }
            if(slot===0){
                let low=255,high=0;
                for(let i=0;i<bytes.length;i+=4){
                    low=Math.min(low,bytes[i]);high=Math.max(high,bytes[i]);
                }
                check(high-low>12,"Blank final colour");
                if(save){
                    // Convert the exact readback into top-left RGBA with explicit swizzles.
                    const rgba=new Uint8Array(bytes.length);
                    const stride=4*width;
                    for(let y=0;y<height;y++){
                        const row=gl?height-1-y:y;
                        rgba.set(bytes.subarray(row*stride,(row+1)*stride),y*stride);
                    }
                    if(!gl&&d.format.startsWith("bgra")){
                        for(let i=0;i<rgba.length;i+=4){
                            const b=rgba[i];rgba[i]=rgba[i+2];rgba[i+2]=b;
                        }
                    }
                    const chunks=[];
                    for(let i=0;i<rgba.length;i+=32768)chunks.push(String.fromCharCode(...rgba.subarray(i,i+32768)));
                    image=btoa(chunks.join(""));
                }
            }
            const digest=new Uint8Array(await crypto.subtle.digest("SHA-256",bytes));
            hashes.push(Array.from(digest,b=>b.toString(16).padStart(2,"0")).join(""));
        }
        await drain();
        const profile=e.pipelineStats?.()??null;
        if(profile)check(profile.pipelines.length===pipelines.length&&profile.pipelines.every(
            (p,i)=>Number.isFinite(p.ms)&&p.label===pipelines[i].label),"Incomplete pipeline profile");
        return {image,backend,adapter:d.name,size:[width,height],startupMs,pipelines,first,warm,
            hashes,hashOrder:["finalColour","materialAndId"],textureArrays:e.resources().textureArrays,profile};
    }finally{e.dispose()}
}

async function run(path,backend,phase){
    const bytes=readFileSync(path);
    const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
        args:["--enable-gpu","--enable-unsafe-webgpu","--ignore-gpu-blocklist",
            "--enable-features=Vulkan","--disable-dev-shm-usage","--disable-gpu-shader-disk-cache",
            ...(args.hardware?["--use-angle=vulkan","--use-vulkan=native"]:
                ["--use-angle=swiftshader","--use-vulkan=swiftshader","--enable-unsafe-swiftshader"])]});
    try{
        const errors=[],page=await browser.newPage({viewport:{width:960,height:540}});
        page.on("pageerror",error=>errors.push(error.message));
        await page.route("**/*",route=>{
            const url=route.request().url();
            const headers={"Cross-Origin-Opener-Policy":"same-origin","Cross-Origin-Embedder-Policy":"require-corp"};
            if(url==="http://127.0.0.1/engine.mjs")return route.fulfill({contentType:"text/javascript",headers,body:bytes});
            if(url==="http://127.0.0.1/")return route.fulfill({contentType:"text/html",headers,body:"<!doctype html><body>"});
            return route.abort();
        });
        await page.goto("http://127.0.0.1/");
        const {image,...result}=await page.evaluate(tour,{backend,hardware:!!args.hardware,frames,save:!!args.images});
        if(args.images){
            mkdirSync(args.images,{recursive:true});
            const data=png(Buffer.from(image,"base64"),...result.size);
            writeFileSync(resolve(args.images,backend+"-"+phase+".png"),data,{flag:"wx"});
            result.pngSha256=createHash("sha256").update(data).digest("hex");
        }
        assert.deepEqual(errors,[]);
        return {...result,browser:browser.version(),sdkBytes:bytes.length,
            sdkSHA256:createHash("sha256").update(bytes).digest("hex")};
    }finally{await browser.close()}
}

const report={schema:1,hardware:!!args.hardware,
    scope:"Fresh headless processes. Host elapsed compilation promises overlap. Two repeated tours with queue drain per eight frames. Pipeline identities are per device. No GPU-only or display latency claim."};
for(const name of args.webgl?["webgpu","webgl2"]:["webgpu"]){
    const before=await run(args.before,name,"before"),after=await run(args.after,name,"after");
    assert.equal(before.adapter,after.adapter,name+" adapter changed");
    assert.deepEqual(before.hashes,after.hashes,name+" material output changed");
    if(args.images)assert.equal(before.pngSha256,after.pngSha256,"Converted images differ");
    if(name==="webgpu")assert(after.profile,"Cook the optimized build with profiling");
    console.log(name,before.sdkBytes,"->",after.sdkBytes,"bytes",before.pipelines.length,"->",
        after.pipelines.length,"pipelines",after.warm.newPipelines,"created on warm tour");
    report[name]={before,after};
}
writeFileSync(args.out,JSON.stringify(report,null,2)+"\n",{flag:"wx"});
