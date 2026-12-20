// node tests/water_gpu.mjs [SDK.mjs] [--hardware] [--lake]
// Without an SDK the default build exercises both water materials, shadows,
// indirect light, reflections and temporal upscaling. --lake checks water alone.
import {execFileSync} from "node:child_process";
import {mkdtempSync,readFileSync,rmSync} from "node:fs";
import {tmpdir} from "node:os";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";

const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT ?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href : "playwright");
const flags=process.argv.slice(2);
function bundle() {
    const file=flags.find(arg=>!arg.startsWith("--"));
    if(file)return readFileSync(file,"utf8");
    const dir=mkdtempSync(join(tmpdir(),"schwartz-water-"));
    try {
        const path=join(dir,"test.mjs");
        const modules=flags.includes("--lake")?"webgpu,water":"webgpu,ocean,shadows,indirect,reflections,upscale";
        execFileSync(PYTHON||"python3",["build.py","--modules",modules,"--sdk-only","--sdk",path],
            {cwd:fileURLToPath(new URL("../",import.meta.url))});
        return readFileSync(path,"utf8");
    } finally {
        rmSync(dir,{recursive:true,force:true});
    }
}

async function compare(source) {
    const check=(ok,message)=>{if(!ok)throw Error(message)};
    const url=URL.createObjectURL(new Blob([source],{type:"text/javascript"}));
    const {createEngine}=await import(url);
    URL.revokeObjectURL(url);
    // Compare scene-linear half floats in top-down order, including
    // non-aligned mirror widths and the resolved logarithmic depth.
    async function read(e,slot) {
        const {targets,gl,gpu,textures}=e.device;
        const {width:w,height:h,fbo}=targets[slot],stride=4*w;
        const out=new Float32Array(stride*h);
        if(gl) {
            const data=new Float32Array(out.length);
            const bound=gl.getParameter(gl.READ_FRAMEBUFFER_BINDING);
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,fbo);
            gl.readPixels(0,0,w,h,gl.RGBA,gl.FLOAT,data);
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,bound);
            check(!gl.getError(),"Failed HDR readback");
            for(let y=0;y<h;y++)out.set(data.subarray(y*stride,(y+1)*stride),(h-y-1)*stride);
        } else {
            const bytesPerRow=Math.ceil(stride/128)*256;
            const buffer=gpu.createBuffer({size:bytesPerRow*h,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
            try {
                const encoder=gpu.createCommandEncoder();
                encoder.copyTextureToBuffer({texture:textures[slot].tex},{buffer,bytesPerRow},[w,h]);
                gpu.queue.submit([encoder.finish()]);
                await buffer.mapAsync(GPUMapMode.READ);
                const bytes=buffer.getMappedRange();
                for(let y=0;y<h;y++) {
                    if(typeof Float16Array!=="undefined") {
                        out.set(new Float16Array(bytes,y*bytesPerRow,stride),y*stride);
                    } else {
                        const row=new Uint16Array(bytes,y*bytesPerRow,stride);
                        for(let x=0;x<stride;x++){
                            const v=row[x],exp=(v>>10)&31,m=v&1023;
                            check(exp!==31,"Nonfinite half float");
                            out[y*stride+x]=(v&32768?-1:1)*(exp?(1024+m)*2**(exp-25):m*2**-24);
                        }
                    }
                }
            } finally { buffer.destroy(); }
            if(e.device.error)throw e.device.error;
        }
        check(out.every(Number.isFinite),"Nonfinite HDR value in slot "+slot);
        return out;
    }
    function difference(a,b) {
        check(a.length===b.length,"Render sizes differ");
        let sum=0,depth=0,large=0;
        for(let i=0;i<a.length;i+=4) {
            let peak=0;
            for(let j=0;j<3;j++) {
                const error=Math.abs(a[i+j]-b[i+j]);
                sum+=error;peak=Math.max(peak,error);
            }
            depth+=Math.abs(a[i+3]-b[i+3]);
            if(peak>.25)large++;
        }
        const count=a.length/4;
        return {mean:sum/(3*count),depth:depth/count,large:large/count};
    }
    async function run(backend) {
        const canvas=document.createElement("canvas");
        canvas.width=320;canvas.height=180;
        const e=await createEngine(canvas,0,{backend});
        try {
            check(e.backend===backend&&e.device.hdr,"Requires "+backend+" with HDR");
            check(e.modules.includes("water"),"Missing water feature");
            if(e.mountSurfaces)await e.mountSurfaces({version:1,layers:[],materials:[[1,1,1,-1,.2,0,0,0,0,0,0,0]]},
                ()=>{throw Error("Unexpected material image")});
            e.setRenderScale?.(100);
            e.quality=2;e.resolution=1;e.taa=false;
            e.actors=[];e.camera=[0,102.2,12,0,-.17,55];
            const settings=e.settings;
            for(const i of [7,15,16,19,20,21,22,30,31,36,37,39])settings[i]=0;
            settings[2]=30;settings[3]=43;settings[4]=3;
            settings[9]=100;settings[10]=.9;settings[11]=.65;
            settings[17]=.5;settings[18]=.5;settings[38]=1;
            settings[32]=.02;settings[33]=.22;settings[34]=.3;
            function box(p,size,rgb,emission) {
                const a=e.createActor(0,p);
                a.splice(9,10,...size,...rgb,.35,0,emission,-1);
                e.addActor(a);
            }
            box([0,96.5,0],[60,1,70],[.5,.4,.3],0);
            box([-2,102,0],[2,4,2],[1,0,0],4);
            box([2.5,101,2],[1.5,2,2],[.02,.08,.8],1);
            // This bright submerged marker must never enter the reflection.
            box([0,98.8,2],[1.5,1.3,1.5],[0,1,0],6);
            const lamp=e.createActor(15,[2,102,3]);
            lamp.splice(12,3,.1,.4,1);lamp[17]=6;lamp[27]=5;
            e.addActor(lamp);
            e.updateActors();e.updateSettings();
            const images={};
            async function shot(key,dt=0,count=1) {
                for(let i=0;i<count;i++) {
                    if(key==="moving")e.camera[0]+=.025;
                    e.draw(dt);
                }
                images[key]=await read(e,19);
            }
            await shot("lake");
            images.mirror=await read(e,21);
            let red=0,leak=0;
            for(let i=0;i<images.mirror.length;i+=4) {
                const r=images.mirror[i],g=images.mirror[i+1];
                if(r>2&&r>g*4&&i>images.mirror.length/2)red++;
                if(g>3&&g>r*4)leak++;
            }
            check(red>40&&!leak,"Incorrect mirror projection or submerged marker leaked");
            // At quality 2 a fixed camera normally reuses its mirror for three frames.
            // A camera move must refresh immediately, even at a fixed clock.
            e.camera[0]=1.5;
            await shot("pan");
            images.panMirror=await read(e,21);
            check(difference(images.mirror,images.panMirror).mean>.03,"Stale planar camera");
            e.camera[0]=0;
            if(e.modules.includes("ocean")) {
                settings[38]=3;e.updateSettings();
                await shot("ocean");
            }
            const wet=images.ocean||images.lake;
            await shot("waves",1/30,5);
            settings[38]=0;e.updateSettings();
            await shot("dry");
            settings[38]=e.modules.includes("ocean")?3:1;e.updateSettings();
            e.quality=0;
            await shot("fallback");
            e.quality=1;e.camera[1]=98.5;
            await shot("under");
            const material=settings[38];
            settings[38]=0;e.updateSettings();
            await shot("underDry");
            settings[38]=material;e.updateSettings();
            e.camera[1]=102.2;e.camera[0]=1.8;
            canvas.width=354;canvas.height=202;
            await shot("resized");
            check(e.device.targets[21].width===118&&e.device.targets[21].height===67,"Stale planar target");
            images.movedMirror=await read(e,21);
            if(e.modules.includes("shadows")) {
                e.debug=6;await shot("shadows");e.debug=0;
            }
            if(e.modules.includes("taa")) {
                e.api.rewind_effects?.();e.setRenderScale?.(67);
                e.quality=2;e.taa=true;e.reset=true;
                await shot("moving",1/60,8);
                images.history=await read(e,18);
            }
            const signals={dry:difference(wet,images.dry),motion:difference(wet,images.waves),
                fallback:difference(images.waves,images.fallback),underside:difference(images.under,images.underDry)};
            check(signals.dry.mean>.04&&signals.dry.depth>.03,"No visible water intersection");
            check(signals.motion.mean>.0005,"Surface did not respond to elapsed time");
            check(signals.fallback.mean>.003,"Planar reflection was missing or never switched off");
            check(signals.underside.mean>.01,"Missing attenuation beneath the surface");
            if(images.ocean)signals.ocean=difference(images.ocean,images.lake);
            if(images.shadows) {
                let shadowed=0,lit=0;
                for(let i=images.shadows.length/2;i<images.shadows.length;i+=4) {
                    if(images.shadows[i]<.3)shadowed++;
                    if(images.shadows[i]>.7)lit++;
                }
                check(shadowed>200&&lit>1000,"Missing sunlight or shadow on the water plane");
                signals.shadows={shadowed,lit};
            }
            if(signals.ocean)check(signals.ocean.mean>.02&&signals.ocean.depth>.0003,
                "Swell did not displace the water plane");
            return {images,signals};
        } finally {e.dispose();}
    }
    const a=await run("webgl2"),b=await run("webgpu");
    const errors={};
    for(const key in a.images) {
        const error=errors[key]=difference(a.images[key],b.images[key]);
        const mirror=key==="mirror"||key.endsWith("Mirror");
        check(error.mean<.015&&error.large<.015,"HDR mismatch in "+key+" "+JSON.stringify(error));
        // Only the composed image and temporal history carry scene depth.
        if(mirror)delete error.depth;
        else check(error.depth<.001,"Incorrect water depth in "+key);
    }
    return {signals:b.signals,errors};
}

const source=bundle(),hardware=flags.includes("--hardware");
const args=["--ignore-gpu-blocklist","--enable-gpu","--use-angle=vulkan","--enable-features=Vulkan",
    "--disable-vulkan-surface","--enable-unsafe-webgpu"];
if(!hardware)args.push("--enable-unsafe-swiftshader","--use-vulkan=swiftshader");
const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,args});
try {
    const page=await browser.newPage();
    await page.route("http://127.0.0.1/**",r=>r.fulfill({contentType:"text/html",body:"<html/>"}));
    await page.goto("http://127.0.0.1/");
    const results=await page.evaluate(compare,source);
    console.log("WebGPU water passed",JSON.stringify(results,(_,v)=>typeof v==="number"?+v.toFixed(6):v));
} finally {await browser.close()}
