// Eclipse. Run this from the checkout root after cooking examples/eclipse.rs.
// All three passes load the same level. Only secondary-ray representation varies.
import assert from "node:assert/strict";
import {oracle,checkRays,checkGloss} from "./eclipse_reference.mjs";
import {createHash} from "node:crypto";
import {mkdir,readFile,writeFile} from "node:fs/promises";
import {join,resolve} from "node:path";
import {pathToFileURL} from "node:url";
import {parseArgs} from "node:util";

async function capture({width,height,hardware}){
    const sdk=await import("/sdk.mjs"),{readFrame}=await import("/read.mjs");
    const canvas=Object.assign(document.createElement("canvas"),{width,height});
    const e=await sdk.createEngine(canvas,0,{backend:"webgpu"});
    const d=e.device,{gpu}=d,errors=[],passes={};
    const check=(ok,message)=>{if(!ok)throw new Error(message)};
    const load=async file=>new Uint8Array(await (await fetch("/"+file)).arrayBuffer());
    gpu.addEventListener("uncapturederror",event=>{
        console.error(event.error.message);errors.push(event.error.message);
    });
    function save(bytes,name){
        const c=Object.assign(document.createElement("canvas"),{width,height});
        c.getContext("2d").putImageData(new ImageData(new Uint8ClampedArray(bytes),width,height),0,0);
        return window.capturePNG(name+".png",c.toDataURL().split(",")[1]);
    }
    // Read the engine's half-resolution world reflection before SSR,
    // tone mapping, bloom and presentation. Values encode log2(1 + light).
    const probeXY=new Uint32Array((await load("probes.bin")).buffer);
    const probes={};
    async function gloss(mode){
        const texture=d.textures[58].tex,{width:w,height:h}=texture;
        check(texture.format==="rgba16float"&&w===width/2&&h===height/2,"World reflection target");
        const stride=Math.ceil(w*8/256)*256;
        const buffer=gpu.createBuffer({size:stride*h,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
        try{
            const encoder=gpu.createCommandEncoder();
            encoder.copyTextureToBuffer({texture},{buffer,bytesPerRow:stride},[w,h]);
            gpu.queue.submit([encoder.finish()]);
            await buffer.mapAsync(GPUMapMode.READ);
            const bytes=new Float16Array(buffer.getMappedRange());
            if(mode!=="cleared"){
                probes[mode]=Array.from({length:probeXY.length/2},(_,q)=>{
                    const off=probeXY[2*q+1]*stride/2+4*probeXY[2*q];
                    return [2**(bytes[off]*6)-1,2**(bytes[off+1]*6)-1,
                            2**(bytes[off+2]*6)-1,bytes[off+3]];
                });
            }
            const span=2*4.8*Math.tan(27*Math.PI/180);
            const box=(cx,cy,r)=>{
                let n=0,rgb=[0,0,0],confidence=0;
                for(let y=0;y<h;y++)for(let x=0;x<w;x++){
                    if(Math.abs((x+.5-w/2)*span/h-cx)>r||Math.abs((h/2-y-.5)*span/h-cy)>r)continue;
                    const i=y*stride/2+x*4;
                    for(let k=0;k<3;k++)rgb[k]+=2**(bytes[i+k]*6)-1;
                    confidence+=bytes[i+3];n++;
                }
                check(n>0&&Number.isFinite(confidence+rgb[0]+rgb[1]+rgb[2]),"Invalid HDR patch");
                return {rgb:rgb.map(v=>v/n),confidence:confidence/n,n};
            };
            return {moon:box(.14,.20,.072),crescent:box(-.45,.20,.065)};
        }finally{buffer.destroy();}
    }
    // The matte wall and point source are outside the visible mirror.
    // Decode the four direct-light texels for each side of the baffle.
    async function plate(cards,x){
        const header=new DataView(cards.buffer,cards.byteOffset,64);
        const point=[x,3.48125,8.765];
        const [i,j,k]=point.map((p,q)=>Math.floor((p-header.getFloat32(24+4*q,true))/header.getFloat32(36,true)));
        const offset=64+4*(i+header.getUint32(8,true)*(k+header.getUint32(16,true)*j));
        const cell=cards[offset]+256*cards[offset+1]+65536*cards[offset+2]-1;
        check(cell>=0&&!cards[offset+3],"Missing plate");
        const origin=[2*(cell%512),2*Math.floor(cell/512)];
        const buffer=gpu.createBuffer({size:512,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
        try{
            const encoder=gpu.createCommandEncoder();
            encoder.copyTextureToBuffer({texture:d.textures[54].tex,origin},{buffer,bytesPerRow:256},[2,2]);
            gpu.queue.submit([encoder.finish()]);
            await buffer.mapAsync(GPUMapMode.READ);
            const bytes=new Uint8Array(buffer.getMappedRange());
            let flux=0;
            for(const a of [0,4,256,260]){
                const scale=Math.min(255,2**((bytes[a+3]-160)/8));
                for(let q=0;q<3;q++)flux+=scale*(bytes[a+q]/255)**2/12;
            }
            return flux;
        }finally{buffer.destroy();}
    }
    const shots={hall:[0,2.45,4.8,0,0,54],detail:[.33,2.66,4.46,0,0,35]};
    async function view(mode,name,cards){
        e.camera=shots[name].slice();
        e.reset=true;
        e.configureSurfaceCache({diffuse:0,specular:1});
        e.draw(0);
        const first=e.lightingStats().surfaceCache;
        e.draw(0);
        async function present(label){
            try{
                await save(await readFrame(e),label);
            }catch(err){
                await gpu.queue.onSubmittedWorkDone();
                throw new Error([label,err.message,d.error?.message,...errors].filter(Boolean).join(" | "));
            }
        }
        await present(mode+"-"+name);
        const cache=e.lightingStats().surfaceCache;
        check(!cache.relit&&cache.reflections&&cache.updates===first.updates,"Static cache failed");
        check(e.lightingStats().radiance.updates===0,"CPU fallback active");
        const camera=Array.from(e.stats.slice(8,14));
        check(camera.every((v,i)=>Math.abs(v-shots[name][i])<.0001),"Pose mismatch");
        const result={camera,first,cache};
        if(name==="hall"){
            result.hdr=await gloss(mode);
            result.wall={blocked:await plate(cards,5.34375),exposed:await plate(cards,6.09375)};
            e.configureSurfaceCache({diffuse:0,specular:1,view:2});
            e.draw(0);await present(mode+"-reflection");
        }
        check(!errors.length&&!d.error,errors[0]||d.error?.message||"Graphics error");
        return result;
    }
    try{
        check(!hardware||!(/swiftshader|llvmpipe/i.test(d.name)||gpu.adapterInfo?.isFallbackAdapter),"Hardware required");
        e.loadLevel(await load("eclipse.scw"));
        e.quality=2;e.taa=false;e.setRadiance(false);
        e.setRenderScale?.(100);
        const full=await load("eclipse.bin"),hall=await load("hall.bin");
        const mechanism=new Float32Array((await load("mechanism.bin")).buffer);
        e.setSurfaceCache(full);
        passes.before={hall:await view("before","hall",full),detail:await view("before","detail")};
        e.setSurfaceCache(hall);
        const t=performance.now();
        e.setTraceGeometry(mechanism);
        await gpu.queue.onSubmittedWorkDone();
        const installMs=performance.now()-t;
        passes.after={hall:await view("after","hall",hall),detail:await view("after","detail")};
        const stats={...e.traceStats()};
        check(stats.triangles===mechanism.length/16,"Triangle count changed");
        const rays=new Float32Array((await load("rays.bin")).buffer);
        const first=await e.traceRays(rays),timings=[];
        for(let i=0;i<5;i++){
            const start=performance.now();
            const hits=await e.traceRays(rays);
            timings.push(performance.now()-start);
            check(hits.length===first.length&&hits.every((v,k)=>v===first[k]),"Repeated rays diverged");
        }
        e.setTraceGeometry(null);
        passes.cleared={hall:await view("cleared","hall",hall)};
        check(!e.traceStats().triangles,"Trace geometry remained active");
        return {device:d.name,passes,stats,installMs,probes,hits:Array.from(first),timings};
    }finally{e.dispose();}
}

const {values:arg}=parseArgs({options:{
    sdk:{type:"string"},out:{type:"string"},assets:{type:"string"},hardware:{type:"boolean"},
    width:{type:"string",default:"960"}
}});
assert(arg.sdk&&arg.out&&arg.assets,"Supply --sdk, --assets and --out");
const width=Number(arg.width),height=width*9/16;
assert(Number.isInteger(width)&&width%32===0&&width>=640&&width<=1920);
await mkdir(arg.out);
const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const files=new Map([["sdk.mjs",await readFile(arg.sdk)],["read.mjs",await readFile("tests/webgpu_web.mjs")]]);
for(const name of ["eclipse.scw","eclipse.bin","hall.bin","mechanism.bin"])files.set(name,await readFile(join(arg.assets,name)));
const mesh=files.get("mechanism.bin");
const ref=oracle(new Float32Array(mesh.buffer,mesh.byteOffset,mesh.byteLength/4),width,height);
files.set("rays.bin",Buffer.from(ref.rays.buffer));
files.set("probes.bin",Buffer.from(ref.xy.buffer));
const sha=bytes=>createHash("sha256").update(bytes).digest("hex");
const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,args:[
    "--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-gpu","--use-angle=vulkan",
    "--enable-features=Vulkan","--disable-vulkan-surface",...(arg.hardware?
    ["--use-vulkan=native"]:["--use-vulkan=swiftshader","--enable-unsafe-swiftshader","--use-webgpu-adapter=swiftshader"])
]});
const report={width,height,browser:browser.version(),files:Object.fromEntries([...files].map(([n,b])=>[n,sha(b)])),photos:{}};
try{
    const page=await browser.newPage({viewport:{width,height}});
    const errors=[];
    page.on("pageerror",e=>errors.push(e.message));
    page.on("console",m=>{if(m.type()==="error")console.error(m.text());});
    await page.route("http://localhost/**",route=>{
        const file=new URL(route.request().url()).pathname.slice(1);
        if(!file)return route.fulfill({contentType:"text/html",body:"<!doctype html>"});
        if(!files.has(file))return route.abort();
        return route.fulfill({contentType:file.endsWith(".mjs")?"text/javascript":"application/octet-stream",body:files.get(file)});
    });
    await page.goto("http://localhost/");
    await page.exposeFunction("capturePNG",async(name,data)=>{
        assert(/^(before|after|cleared)-(hall|detail|reflection)\.png$/.test(name));
        const bytes=Buffer.from(data,"base64");
        report.photos[name]=sha(bytes);
        await writeFile(join(arg.out,name),bytes);
    });
    Object.assign(report,await page.evaluate(capture,{width,height,hardware:arg.hardware}));
    await page.close();
    assert.deepEqual(errors,[]);
}finally{await browser.close();}
for(const [mode,{hall}] of Object.entries(report.passes))console.log(mode,hall.hdr,hall.wall);
const {hits,probes,timings}=report;
delete report.hits;delete report.probes;delete report.timings;
report.reflection={before:checkGloss(ref,probes.before),after:checkGloss(ref,probes.after)};
console.log("emissive targets",report.reflection);
try{
    report.rays=checkRays(ref,hits,timings);
}catch(error){
    await writeFile(join(arg.out,"failed-hits.bin"),Buffer.from(new Float32Array(hits).buffer));
    throw error;
}
await writeFile(join(arg.out,"results.json"),JSON.stringify(report,null,2)+"\n");
const {before,after,cleared}=report.passes;
for(const name of ["hall","detail"])assert.deepEqual(before[name].camera,after[name].camera);
assert(after.hall.wall.blocked<.2*after.hall.wall.exposed,"Baffle leak");
assert(cleared.hall.wall.blocked>10*after.hall.wall.blocked,"Stale baffle shadow");
assert(Math.abs(after.hall.wall.exposed-cleared.hall.wall.exposed)<.01,"Unblocked half changed");
assert(after.hall.hdr.moon.rgb[0]<.05&&after.hall.hdr.moon.confidence>.98,"Moon failed to occlude");
assert(after.hall.hdr.crescent.rgb[0]>2&&cleared.hall.hdr.moon.rgb[0]>3,"Offscreen lamp missing");
assert(report.reflection.after.meanEmissionDeficit<.10,"Missing fine emissive details");
assert(report.reflection.after.meanEmissionDeficit<.25*report.reflection.before.meanEmissionDeficit,
    "Triangle visibility did not improve");
