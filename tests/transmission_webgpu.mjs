// End-to-end transmission pass checks. Compare untouched HDR outputs and
// previous-layer snapshots before tone mapping and temporal accumulation.
//   node tests/transmission_webgpu.mjs [--hardware] [SDK.mjs]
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
const scratch=mkdtempSync(join(tmpdir(),"schwartz-pane-"));
const path=supplied?resolve(supplied):join(scratch,"sdk.mjs");

async function verify(hardware){
    const sdk=await import("/sdk.mjs");
    const check=(ok,message)=>{if(!ok)throw new Error(message)};
    const equal=(a,b)=>a.every((v,i)=>Math.abs(v-b[i])<.004);
    const canvas=Object.assign(document.createElement("canvas"),{width:384,height:216});
    const e=await sdk.createEngine(canvas,0,{backend:"webgpu"});
    const d=e.device,{gpu}=d;
    check(hardware?!/swiftshader/i.test(d.name):/swiftshader/i.test(d.name),"Unexpected adapter "+d.name);
    const errors=[];
    gpu.addEventListener("uncapturederror",event=>errors.push(event.error.message));
    e.quality=3;e.taa=false;e.resolution=1;
    e.setRenderScale?.(100);
    e.setRadiance?.(false);
    e.setProbe?.(false);
    e.setContactShadows?.(false);
    e.setIllumination?.(null);
    // Keep an emissive white wall behind two absorbing layers. The front
    // red post must occlude both. Varying IOR must never emit onto the wall.
    for(const i of [4,6,7,11,15,17,18,19,35,36,37,38,39])e.settings[i]=0;
    e.updateSettings();
    e.camera=[0,100,6,0,0,46];
    e.actors=[];
    function box(position,size,tint,pane=false){
        const row=e.createActor(0,position);
        row[2]=4|(pane?1024:0);
        row.splice(9,10,...size,...tint,...(pane?[.12,.55,1.52]:[.9,0,4]),-1);
        row[27]=pane?20:.03;
        e.addActor(row);
        return row;
    }
    const wall=box([0,100,-2],[24,10,.1],[1,1,1]);
    const front=box([-1,100,3],[.25,1,.1],[1,.05,.05]);
    const far=box([0,100,0],[6,3,.02],[.55,.98,.98],true);
    const near=box([0,100,2],[4,2,.02],[.98,.65,.98],true);
    function half(x){
        const sign=x&32768?-1:1,p=x>>10&31,f=x&1023;
        return p===31?NaN:sign*(p?(1024+f)*2**(p-25):f*2**-24);
    }
    async function render(...panes){
        e.actors=[wall,front,...panes];
        e.updateActors();e.reset=true;e.draw(0);
        const t=d.targets[19];
        const positions=[[19,.5,.5],[19,109/384,.5],[19,.05,.05]];
        if(panes.length){
            check(t.glassDepth?.format==="depth24plus","Missing private depth");
            check(d.targets[45].width===t.width&&d.targets[45].height===t.height,"Snapshot size mismatch");
            positions.push([45,.5,.5]);
        }
        const buffer=gpu.createBuffer({size:256*positions.length,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
        try {
            const encoder=gpu.createCommandEncoder();
            for(const [i,[slot,x,y]] of positions.entries()){
                const origin=[Math.floor(x*t.width),Math.floor(y*t.height)];
                const texture=d.textures[slot].tex;
                check(texture.format==="rgba16float","Expected HDR");
                encoder.copyTextureToBuffer({texture,origin},{buffer,offset:i*256,bytesPerRow:256},[1,1]);
            }
            gpu.queue.submit([encoder.finish()]);
            await buffer.mapAsync(GPUMapMode.READ);
            const bytes=buffer.getMappedRange();
            const [center,foreground,outside,prior]=positions.map((_,i)=>Array.from(new Uint16Array(bytes,i*256,4),half));
            check(!d.error&&!errors.length,d.error?.message||errors[0]);
            check([center,foreground,outside,prior??[]].flat().every(Number.isFinite),"Invalid glass output");
            return {center,foreground,outside,prior};
        } finally {buffer.destroy();}
    }
    try {
        const open=await render();
        check(!d.targets[45]&&!d.targets[19].glassDepth,"Unneeded glass allocation");
        const one=await render(far);
        const depth=d.targets[19].glassDepth;
        const two=await render(far,near);
        const reversed=await render(near,far);
        check(d.targets[19].glassDepth===depth,"Reallocated depth");
        check(equal(open.center,one.prior),"First snapshot lost original lighting");
        check(equal(one.center,two.prior),"Second snapshot lost first layer");
        check(equal(two.center,reversed.center),"Actor order changed output");
        check(one.center[0]<open.center[0]*.5&&two.center[1]<one.center[1]*.5,"Missing channel attenuation");
        check(two.center[2]>open.center[2]*.5,"Excessive blue absorption");
        check(open.center[3]>one.center[3]&&one.center[3]>two.center[3],"Incorrect depth order");
        for(const shot of [one,two,reversed]){
            check(equal(shot.outside,open.outside),"Background cleared or lit by glass");
            check(equal(shot.foreground,open.foreground),"Opaque foreground obscured");
        }
        check(equal(one.center,(await render(far)).center),"Stale depth after nearer pane removed");
        check(equal(open.center,(await render()).center),"Removing glass did not restore the scene");
        canvas.width=448;canvas.height=252;
        const resized=await render(near,far);
        check(d.targets[19].glassDepth!==depth,"Depth attachment not resized");
        check(equal(two.center,resized.center),"Resize changed transmission");
        return {device:d.name,centers:[open,one,two].map(s=>s.center.map(v=>+v.toFixed(4)))};
    }finally{e.dispose();}
}

try {
    if(!supplied)execFileSync(PYTHON||"python3",["build.py","--modules","webgpu,transmission",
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
