// node tests/radiosity.mjs [--hardware] [path/to/sdk.mjs]
// Verify the radiance itself, independently of display mapping and denoising.
import {execFileSync} from "node:child_process";
import {mkdtempSync,rmSync} from "node:fs";
import {tmpdir} from "node:os";
import {resolve,join} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";
const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const hardware=process.argv.includes("--hardware");
const supplied=process.argv.slice(2).find(a=>!a.startsWith("--"));
const scratch=mkdtempSync(join(tmpdir(),"schwartz-radiosity-"));
const file=supplied?resolve(supplied):join(scratch,"test.mjs");

async function verify({backend,hardware}){
    const check=(ok,message)=>{if(!ok)throw new Error(message)};
    const {createEngine}=await import("/test.mjs");
    const canvas=Object.assign(document.createElement("canvas"),{width:160,height:90});
    const e=await createEngine(canvas,0,{backend}),d=e.device,{gpu,gl}=d,errors=[];
    gpu?.addEventListener("uncapturederror",event=>errors.push(event.error.message));
    const stats=()=>e.lightingStats().radiosity;
    function frame(){
        e.draw(0);
        const s=stats();
        check(s.written*512*s.raysPerCard<=s.budget,"Exceeded ray budget");
        return s;
    }
    function run(target){
        for(let i=0;i<32;i++){
            const s=frame();
            if(s.visible===target)return s;
        }
        throw Error("Did not reach "+target+" transfers. "+JSON.stringify(stats()));
    }
    // Two 4 m square Lambertian panels 50 cm apart. The far panel
    // emits red. A single transfer lights only the near panel. Its
    // reflection then reaches the far panel on the next iteration.
    const n=32,zMax=4,pitch=.125,cards=2*n*n,rows=cards/512;
    const albedo=(180/255)**2,radiance=2**(8*51/255)-1;
    function fixture(){
        const points=Math.ceil(n*n*(zMax+1)/2048)*2048;
        const data=new Uint8Array(64+4*(points+cards*13));
        data.set(new TextEncoder().encode("SCCARDS1"));
        new Uint32Array(data.buffer,8,4).set([n,n,zMax+1,cards]);
        new Float32Array(data.buffer,24,4).set([-2,98,-.5*pitch,pitch]);
        const meta=64+points*4,base=meta+cards*4,layer=cards*16;
        for(let y=0;y<n;y++)for(let z=0;z<=zMax;z++)for(let x=0;x<n;x++){
            const offset=64+4*(x+n*(z+(zMax+1)*y));
            if(z&&z<zMax){data[offset+3]=8*Math.min(z,zMax-z);continue;}
            const i=x+y*n+(z?n*n:0);
            data[offset]=(i+1)&255;data[offset+1]=(i+1)>>8;
            data.set([x,y,z,2],meta+4*i);
            const first=2*(i%512)+2048*Math.floor(i/512);
            for(const q of [0,1,1024,1025]){
                const p=base+4*(first+q);
                data.set([180,180,180,128],p);
                data.set([z?255:128,z?255:128,255,0],p+layer);
                if(z)data[p+2*layer]=51;
            }
        }
        return data;
    }
    async function read(){
        const id=59+stats().visible%2;
        const bytes=new Uint8Array(cards*4);
        if(gl){
            const old=gl.getParameter(gl.READ_FRAMEBUFFER_BINDING);
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,d.targets[id].fbo);
            gl.readPixels(0,0,512,rows,gl.RGBA,gl.UNSIGNED_BYTE,bytes);
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,old);
            check(gl.getError()===gl.NO_ERROR,"GL readback");
        }else{
            const b=gpu.createBuffer({size:bytes.length,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
            try{
                const enc=gpu.createCommandEncoder();
                enc.copyTextureToBuffer({texture:d.textures[id].tex},{buffer:b,bytesPerRow:2048},[512,rows]);
                gpu.queue.submit([enc.finish()]);
                await b.mapAsync(GPUMapMode.READ);bytes.set(new Uint8Array(b.getMappedRange()));
            }finally{b.destroy();}
        }
        const red=[0,0];
        for(let i=0;i<cards;i++){
            const k=i*4;
            check(!bytes[k+1]&&!bytes[k+2],"Transfer introduced non-red energy");
            red[Math.floor(i/(n*n))]+=bytes[k]/255*2**(bytes[k+3]-32)/(n*n);
        }
        check(!d.error&&!errors.length,d.error?.message||errors[0]);
        return red;
    }
    function invalid(...args){
        try{e.setRadiosity(...args);}catch(err){if(err instanceof RangeError)return;}
        throw Error("Invalid configuration accepted "+args);
    }
    try{
        check(e.backend===backend&&d.hdr,"Expected HDR "+backend);
        check(hardware?!/swiftshader/i.test(d.name):/swiftshader/i.test(d.name),"Unexpected adapter "+d.name);
        e.actors=[];e.camera=[0,100,.25,0,0,60];
        const door=e.createActor(0,[6,100,.25]);
        door[0]=42002;
        door.splice(9,10,5,5,.02,0,0,0,1,0,0,-1);
        door[27]=.05;e.addActor(door);
        function move(x){
            door[3]=x;e.buffer().set(door);
            check(e.api.set_actor(e.actors.indexOf(door)),"Invalid shutter pose");
        }
        for(const i of [4,6,7,11,15,17,19,20,21,22,30,31,35,36,37,38,39])e.settings[i]=0;
        e.settings[18]=1;e.quality=3;e.taa=false;e.resolution=1;
        e.updateSettings();e.updateActors();e.setRadiance(false);
        check(!stats().bounces,"Must start disabled");
        invalid(-1);invalid(5);invalid(.5);invalid(1,16383);invalid(2,4194305);invalid(2,NaN);
        const data=fixture();
        e.setRadiosity(4,16384);
        check(!frame().active,"No capture installed");
        e.setSurfaceCache(data);e.setSurfaceOccluders([door[0]]);
        check(frame().visible===0,"Exposed a partial result");
        const energy=[];
        for(let i=1;i<=4;i++){
            const s=run(i);
            check(s.passes===Math.min(i*rows+1,rows*4)&&s.bytes===rows*4096,"Unexpected progress "+JSON.stringify(s));
            energy.push(await read());
            check(!e.lightingStats().surfaceCache.history,"Reused stale screen probes");
        }
        // Every bounce is bounded by the albedo times the preceding energy.
        // On this fixture all but the outer edges face the other panel.
        const [[a,b],[c,f],[g,h],[j,k]]=energy;
        const bound=albedo*radiance;
        check(a>.66*bound&&a<=1.01*bound&&b===0,"Incorrect first transfer "+energy);
        check(a===c&&f>.55*a*albedo&&f<=1.01*bound*albedo,"Incorrect second transfer "+energy);
        check(g>1.08*a&&g<1.26*bound&&h===f,"Missing return transfer "+energy);
        check(g===j&&k>h*1.08&&k<1.26*bound*albedo,"Incorrect fourth transfer "+energy);
        e.reset=true;e.camera[0]=.12;
        e.setRadiosity(4,32768);
        check(frame().passes===16&&stats().visible===4&&!stats().written,"Recomputed solved lighting after camera cut");
        move(0);
        check(!frame().visible&&!stats().written,"Stale energy during a shutter edit");
        run(2);
        check((await read()).every(x=>x===0),"Energy leaked through an opaque shutter");
        move(6);check(!frame().visible,"Exposed a stale transfer");
        frame();move(0);frame();move(6);frame();
        run(4);
        check((await read()).every((x,i)=>x===energy[3][i]),"Stale partial solve after re-opening");
        e.configureSurfaceCache({emission:0});
        check(!frame().visible,"Stale energy after blackout");
        run(4);check((await read()).every(x=>x===0),"Emission leaked after blackout");
        e.configureSurfaceCache({emission:1});
        e.quality=0;check(!frame().active,"Active at quality zero");
        e.quality=2;run(1);check(stats().raysPerCard===12,"Wrong quality");
        e.setSurfaceCache(null);
        check(!stats().bytes&&!frame().active,"Leaked detached cache");
        e.setSurfaceCache(data);
        check(!frame().visible&&stats().bounces===4,"Lost configuration on remount");
        e.setRadiosity(0);
        check(!frame().active&&!stats().bytes&&!stats().visible,"Failed to release targets");
        if(gpu)await gpu.queue.onSubmittedWorkDone();
        check(!d.error&&!errors.length,d.error?.message||errors[0]);
        return {device:d.name,backend,energy};
    }finally{e.dispose();}
}

try{
    if(!supplied)execFileSync(PYTHON||"python3",["build.py","--modules","webgpu,radiosity,card_occluders",
        "--compact","--sdk-only","--sdk",file],{cwd:fileURLToPath(new URL("../",import.meta.url)),stdio:"inherit"});
    const results=[];
    for(const backend of ["webgpu","webgl2"]){
        const args=["--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-gpu"];
        if(hardware||backend==="webgpu")args.push("--use-angle=vulkan","--enable-features=Vulkan");
        else args.push("--use-angle=swiftshader");
        if(!hardware)args.push("--enable-unsafe-swiftshader","--use-vulkan=swiftshader","--use-webgpu-adapter=swiftshader");
        const browser=await chromium.launch({executablePath:CHROME_BIN,args});
        try{
            const p=await browser.newPage();
            await p.route("http://127.0.0.1/**",r=>new URL(r.request().url()).pathname==="/test.mjs"?
                r.fulfill({contentType:"text/javascript",path:file}):r.fulfill({contentType:"text/html",body:"<html/>"}));
            await p.goto("http://127.0.0.1/");
            const result=await p.evaluate(verify,{backend,hardware});
            console.log(JSON.stringify(result));results.push(result.energy.flat());
        }finally{await browser.close();}
    }
    if(!results[0].every((x,i)=>Math.abs(x-results[1][i])<.01))throw Error("Backend disagreement");
}finally{rmSync(scratch,{recursive:true,force:true});}
