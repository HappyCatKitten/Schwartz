// End-to-end particle and weather tests on hardware or software WebGPU.
//   node tests/weather_webgpu.mjs [--hardware] [SDK.mjs]
// Supply a webgpu,particles SDK to exercise ambient motes alone.
import {execFileSync} from "node:child_process";
import {mkdtempSync,rmSync} from "node:fs";
import {tmpdir} from "node:os";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";

const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const options=process.argv.slice(2);
const hardware=options.includes("--hardware");
const supplied=options.find(s=>!s.startsWith("--"));
const scratch=mkdtempSync(join(tmpdir(),"schwartz-weather-"));
const path=supplied?resolve(supplied):join(scratch,"sdk.mjs");

async function verify(hardware){
    const sdk=await import("/sdk.mjs");
    const check=(ok,message)=>{if(!ok)throw new Error(message)};
    const width=320,height=180;
    const canvas=Object.assign(document.createElement("canvas"),{width,height});
    const e=await sdk.createEngine(canvas,0,{backend:"webgpu"});
    const d=e.device,{gpu}=d;
    check(hardware?!/swiftshader/i.test(d.name):/swiftshader/i.test(d.name),"Unexpected adapter "+d.name);
    const errors=[];
    gpu.addEventListener("uncapturederror",event=>errors.push(event.error.message));
    check(e.modules.includes("particles"),"Requires at least webgpu,particles");
    e.setRenderScale?.(100);
    e.setRadiance?.(false);
    e.setContactShadows?.(false);
    e.setIllumination?.(null);
    e.quality=2;e.taa=false;e.resolution=1;
    e.camera=[0,101.4,6,0,-.12,56];
    e.actors=[];
    const settings=e.settings;
    for(const i of [7,15,16,17,18,19,20,21,22,30,31,36,37,38,39])settings[i]=0;
    settings[2]=30;settings[3]=43;settings[4]=4;settings[6]=.55;
    settings[9]=100;settings[10]=.9;settings[11]=.65;
    function box(position,size,tint,power=0){
        const row=e.createActor(0,position);
        row.splice(9,10,...size,...tint,.41,.02,power,-1);
        e.addActor(row);
    }
    // A level road supports the rain film. The elevated bright signs illuminate
    // the reflection. The short blue light also illuminates the low mist.
    box([0,99.89,-4],[26,.2,32],[.36,.40,.42]);
    box([-2,102,0],[.65,4,1],[1,.09,.04],2);
    box([2.5,101,-1],[1,2,1],[.02,.08,1],1);
    const lamp=e.createActor(15,[1,101.1,2]);
    lamp.splice(12,3,.1,.4,1);lamp[17]=20;lamp[27]=7;
    e.addActor(lamp);
    e.updateActors();e.updateSettings();
    const out={device:d.name};
    const bytes=width*height*8;
    const buffer=gpu.createBuffer({size:bytes,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
    // Read linear HDR before grading. Alpha is the logarithmic depth used for
    // history rejection. Additive drawing must leave every alpha bit intact.
    function half(x){
        const sign=x&32768?-1:1,p=x>>10&31,f=x&1023;
        return p===31?NaN:sign*(p?(1024+f)*2**(p-25):f*2**-24);
    }
    async function frame(dt=0){
        e.draw(dt);
        check(d.calls===e.stats[0]&&d.triangles===e.stats[1],"Draw or triangle count mismatch");
        const texture=d.textures[19].tex;
        check(texture.format==="rgba16float"&&texture.width===width&&texture.height===height,"Expected full HDR");
        const encoder=gpu.createCommandEncoder();
        encoder.copyTextureToBuffer({texture},{buffer,bytesPerRow:width*8},[width,height]);
        gpu.queue.submit([encoder.finish()]);
        await buffer.mapAsync(GPUMapMode.READ);
        const image=Float32Array.from(new Uint16Array(buffer.getMappedRange()),half);
        buffer.unmap();
        check(image.every(Number.isFinite),"Nonfinite HDR");
        check(!d.error&&!errors.length,d.error?.message||errors[0]);
        return {image,draws:d.calls,triangles:d.triangles};
    }
    function compare(a,b,preserveDepth=false){
        let mae=0,brighter=0,darker=0,peak=0;
        for(let i=0;i<a.image.length;i+=4){
            if(preserveDepth)check(a.image[i+3]===b.image[i+3],"Particles overwrote depth");
            const r=b.image[i]-a.image[i],g=b.image[i+1]-a.image[i+1],blue=b.image[i+2]-a.image[i+2];
            mae+=Math.abs(r)+Math.abs(g)+Math.abs(blue);
            if(Math.max(r,g,blue)>.01)brighter++;
            if(Math.min(r,g,blue)<-.01)darker++;
            peak=Math.max(peak,r,g,blue);
        }
        return {mae:+(mae/(a.image.length*.75)).toFixed(6),brighter,darker,peak:+peak.toFixed(5)};
    }
    function budget(base,shot,count){
        check(shot.draws===base.draws+Number(count>0)&&shot.triangles===base.triangles+count*2,
            "Expected "+count+" particle quads, got "+(shot.triangles-base.triangles)/2);
    }
    try{
        e.quality=0;
        const low=await frame();
        settings[39]=2;e.updateSettings();
        const muted=await frame();
        budget(low,muted,0);
        check(compare(low,muted,true).peak===0,"Ambient motes at quality zero");
        e.quality=2;
        settings[39]=0;e.updateSettings();
        const base=await frame();
        settings[39]=2;e.updateSettings();
        const dust=await frame();
        budget(base,dust,360);
        out.dust=compare(base,dust,true);
        check(out.dust.brighter>=3&&out.dust.darker===0,"Ambient motes must add light");
        settings[39]=0;e.updateSettings();
        if(!e.setWeather)return out; // Standalone particles profile.
        const dry={rain:0,wetness:0,clouds:0,mist:0,wind:[0,0]};
        e.setWeather(dry);
        const clear=await frame();
        e.setWeather({clouds:1});
        const cloudy=await frame();
        out.clouds=compare(clear,cloudy,true);
        const road=shot=>({image:shot.image.subarray(4*width*120)});
        out.shadow=compare(road(clear),road(cloudy),true);
        check(out.shadow.darker>5000,"Clouds failed to shade the road");
        e.setWeather({...dry,mist:1});
        const mist=await frame();
        out.mist=compare(clear,mist,true);
        // Subtract dry light from the lamp response. Only the mist itself
        // should add positive energy as the lamp is switched on.
        lamp[17]=0;e.updateActors();
        const offMist=await frame();
        e.setWeather(dry);
        const offClear=await frame();
        lamp[17]=20;e.updateActors();
        const difference=(lit,off)=>({image:lit.image.map((v,i)=>v-off.image[i])});
        out.scatter=compare(difference(clear,offClear),difference(mist,offMist));
        check(out.scatter.brighter>100,"Mist failed to scatter local light");
        e.setWeather({...dry,wetness:1});
        out.wet=compare(clear,await frame());
        for(const key of ["clouds","mist","wet"])check(out[key].mae>.001,"Missing "+key);
        // Same camera and simulation time at every quality. Rain-only mode
        // does not change the opaque geometry, depth, or reflection passes.
        out.rain=[];
        for(const [quality,count] of [3200,8400,16800,26400].entries()){
            e.quality=quality;
            e.setWeather(dry);
            const before=await frame();
            e.setWeather({rain:1,wind:[3,-1]});
            const after=await frame();
            budget(before,after,count);
            const change=compare(before,after,true);
            check(change.brighter>50&&change.peak>.1,"No visible rain at Q"+quality);
            out.rain.push(change);
            if(quality===3){
                e.setWeather({rain:.25});
                budget(before,await frame(),count/2);
            }
        }
        // Freeze both time and camera after a fast pan. Only the streak
        // velocity should change when a cut invalidates the previous view.
        e.setWeather({rain:1});
        await frame();
        e.camera[0]+=.23;e.camera[3]+=.024;
        const moving=await frame(1/60);
        e.reset=true;
        out.shutter=compare(moving,await frame(),true);
        check(out.shutter.brighter>100&&out.shutter.darker>100,"No streak velocity response");
        e.camera[0]-=.23;e.camera[3]-=.024;
        e.setWeather(dry);
        await frame();
        e.setWeather({rain:1,wetness:.6,wind:[2,-2]},.4);
        for(let i=0;i<6;i++)e.draw(1/30);
        const mid=e.weatherState();
        check(Math.abs(mid.rain-.5)<.001&&Math.abs(mid.wetness-.3)<.001&&
              Math.abs(mid.wind[0]-1)<.001,"Weather blend did not reach midpoint");
        e.camera[0]-=4;e.camera[3]-=.42;e.reset=true;
        await frame(1/60);
        settings[38]=2;settings[39]=1.64;e.updateSettings();e.setWeather(null);
        await frame();
        const restored=e.weatherState();
        check(restored.wetness===1&&Math.abs(restored.rain-.82)<.001,"Authored weather not restored");
        return out;
    }finally{buffer.destroy();e.dispose();}
}

try {
    if(!supplied)execFileSync(PYTHON||"python3",["build.py","--modules","webgpu,weather",
        "--compact","--sdk-only","--sdk",path],{cwd:fileURLToPath(new URL("../",import.meta.url))});
    const args=["--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-gpu",
        "--use-angle=vulkan","--enable-features=Vulkan"];
    if(!hardware)args.push("--enable-unsafe-swiftshader","--use-vulkan=swiftshader","--use-webgpu-adapter=swiftshader");
    const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,args});
    try{
        const page=await browser.newPage();
        await page.route("http://127.0.0.1/**",r=>r.request().url().endsWith("/sdk.mjs")?
            r.fulfill({contentType:"text/javascript",path}):r.fulfill({contentType:"text/html",body:"<html/>"}));
        await page.goto("http://127.0.0.1/");
        console.log(JSON.stringify(await page.evaluate(verify,hardware)));
    }finally{await browser.close();}
}finally{rmSync(scratch,{recursive:true,force:true});}
