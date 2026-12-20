#!/usr/bin/env node
// Run from the repository root. See benchmarks/Surface/recovery.md.
import {execFileSync} from "node:child_process";
import {createHash} from "node:crypto";
import {existsSync,mkdirSync,mkdtempSync,readFileSync,rmSync,writeFileSync} from "node:fs";
import {tmpdir} from "node:os";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";
import {parseArgs} from "node:util";

const root=fileURLToPath(new URL("../../",import.meta.url));
const {values:args}=parseArgs({options:{
    sdk:{type:"string"},cards:{type:"string"},out:{type:"string"},hardware:{type:"boolean"},
    width:{type:"string",default:"960"},height:{type:"string",default:"540"}
}});
if(!args.out||existsSync(args.out))throw Error("Choose a new --out directory.");
const width=Number(args.width),height=Number(args.height);
if(![width,height].every(x=>Number.isSafeInteger(x)&&x>=128&&x<=4096&&x%2===0))
    throw Error("Use even image sizes between 128 and 4096.");
const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON="python3"}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const hardware=!!args.hardware;
const output=resolve(args.out),temp=mkdtempSync(join(tmpdir(),"schwartz-recovery-"));

function lightwell(){
    const run=(cmd,...params)=>execFileSync(cmd,params,{cwd:root,stdio:"inherit"});
    const level=join(temp,"open.scw"),cards=join(temp,"open.bin"),sdk=join(temp,"sdk.mjs");
    run("cargo","run","--release","--example","card_room","--features","levels","--",temp);
    run("cargo","run","--release","--example","surface_cards","--features","radiance,surfaces,levels",
        "--",level,"-",cards,"--center","0","1.875",".875","--dims","144","80","104","--pitch",".0625");
    run(PYTHON,"build.py","--modules","render_graph,surface_cache,reflections,cinematic,profiling,exposure,shadows",
        "--level",level,"--renderer-guard","--sdk-only","--compact","--sdk",sdk);
    return {sdk,cards};
}

async function exercise({hardware,width,height,cards}) {
    const sdk=await import("/sdk.mjs");
    const {readFrame}=await import("/frame.mjs");
    const start=sdk.createGuardedEngine??((await import("/guard.mjs")).guardRenderer.bind(null,sdk));
    const atlas=cards?new Uint8Array(await(await fetch("/open.bin")).arrayBuffer()):null;
    const log=[],proof={},images={};
    const check=(test,msg)=>{if(!test)throw Error(msg)};
    const pause=()=>new Promise(resolve=>setTimeout(resolve,10));
    async function until(fn,what){
        const start=performance.now();
        while(!fn()){
            if(performance.now()-start>30000)throw Error("Timed out waiting for "+what);
            await pause();
        }
    }
    function canvas(){
        const c=document.createElement("canvas");
        c.width=width;c.height=height;
        document.body.replaceChildren(c);
        return c;
    }
    function setup(e,context){
        if(atlas){
            e.setRadiance(false);
            e.setSurfaceCache(atlas);
        }
        e.api.rewind_effects?.();
        e.setRenderScale?.(100);
        e.setRenderGraph?.(true,[11]);
        e.setExposure?.(null);
        e.quality=2;
        e.replay=1;
        if(context.state)check(context.state.key==="restored","Lost host state");
    }
    function create(backend){
        return start(canvas(),{backend,setup,maxPixels:width*height,
            capture:()=>({key:"restored"}),
            onState:s=>log.push(s)});
    }
    function encode(session,bytes){
        const {width:w,height:h}=session.canvas;
        const surface=Object.assign(document.createElement("canvas"),{width:w,height:h});
        surface.getContext("2d").putImageData(new ImageData(new Uint8ClampedArray(bytes.buffer),w,h),0,0);
        return surface.toDataURL("image/png").split(",")[1];
    }
    async function frame(session,label){
        const e=session.engine;
        for(let i=0;i<5;i++)check(session.draw(0),"Unexpected pending draw "+label);
        const rgba=await readFrame(e);
        const {width:w,height:h}=session.canvas,t=e.device.targets[6];
        check(t?.width===w&&t?.height===h,"Stale G-buffer "+label);
        check(!e.device.error,"GPU validation error "+label);
        if(e.device.gl)check(e.device.gl.getError()===e.device.gl.NO_ERROR,"WebGL error "+label);
        if(label)images[label]=encode(session,rgba);
        return rgba;
    }
    function compare(before,after){
        check(before.length===after.length,"Restored display extent changed");
        let sum=0,large=0,max=0;
        for(let i=0;i<before.length;i+=4){
            let peak=0;
            for(let c=0;c<3;c++){
                const delta=Math.abs(before[i+c]-after[i+c]);sum+=delta;peak=Math.max(peak,delta);
            }
            if(peak>12)large++;
            max=Math.max(max,peak);
        }
        const result={meanByteError:sum*4/(before.length*3),fractionOver12:large*4/before.length,max};
        check(result.meanByteError<1&&result.fractionOver12<.01,"Unstable restoration "+JSON.stringify(result));
        return result;
    }
    async function replace(session,reason){
        const old=session.engine,canvas=session.canvas,generation=session.generation;
        const history=old.device.textures[17];
        if(reason==="gpu"){
            const gpu=old.device.gpu;
            gpu.destroy();
            const lost=await gpu.lost;
            check(lost.reason==="destroyed","Did not observe actual GPUDevice.destroy()");
        }else if(reason==="gl"){
            const extension=old.device.gl.getExtension("WEBGL_lose_context");
            check(extension,"WEBGL_lose_context required for the loss exercise");
            const event=new Promise(resolve=>canvas.addEventListener("webglcontextlost",resolve,{once:true}));
            extension.loseContext();
            check((await event).defaultPrevented,"Unmanaged WebGL context loss");
        }else await session.restart();
        await until(()=>session.pending||session.generation>generation||session.state.status==="failed","recovery");
        await session.ready();
        check(session.generation===generation+1,"Duplicate recovery");
        check(old.disposed&&session.engine!==old&&session.canvas!==canvas,"Stale runtime after "+reason);
        check(session.canvas.isConnected&&!canvas.isConnected,"Canvas swap failed");
        check(!history||session.engine.device.textures[17]!==history,"Old temporal texture still attached");
    }
    // Same-backend control. The two public PNGs are engine output on consecutive
    // device generations, never a fabricated black screen or an error overlay.
    const gpu=await create("webgpu");
    try{
        const e=gpu.engine;
        check(e.backend==="webgpu","Strict WebGPU backend failed");
        check(!hardware||!(/swiftshader|llvmpipe/i.test(e.device.name)||e.device.gpu.adapterInfo?.isFallbackAdapter),
              "Hardware adapter required");
        proof.adapter=e.device.name;
        const view=e.camera.slice();
        const original=await frame(gpu,"before");
        await replace(gpu,"gpu");
        check(gpu.engine.backend==="webgpu","Strict backend silently changed");
        check(JSON.stringify(gpu.engine.camera)===JSON.stringify(view),"Changed camera");
        proof.deviceLoss=compare(original,await frame(gpu,"after"));
        await replace(gpu,"restart");
        proof.warmRestart=compare(original,await frame(gpu));
        const first=gpu.engine.device.textures[17];
        gpu.resize(width-37,height-27);
        check(gpu.engine.reset&&gpu.canvas.width%2===0&&gpu.canvas.height%2===0,"Unaligned resize");
        await frame(gpu);
        check(!first||gpu.engine.device.textures[17]!==first,"Resize kept stale history");
        check(!gpu.resize(0,0),"Hidden canvas resized");
        gpu.resize(width,height);
        await frame(gpu);
        proof.resize=true;
        const initialQuality=gpu.engine.quality;
        await gpu.pressure();
        await frame(gpu,"pressure");
        const area=gpu.canvas.width*gpu.canvas.height;
        check(area<=width*height/4&&gpu.engine.quality<initialQuality,"Memory pressure budget was ignored");
        proof.pressure={width:gpu.canvas.width,height:gpu.canvas.height,quality:gpu.engine.quality};
    }finally{gpu.dispose()}
    // Auto chooses only hardware WebGPU. On a software host it starts on WebGL 2.
    const auto=await create("auto");
    try{
        if(auto.engine.backend==="webgpu"){
            await replace(auto,"gpu");
            check(auto.engine.backend==="webgl2"&&auto.state.fallback,"Missing post-loss fallback");
            proof.automaticFallback=auto.state.fallback;
        }else check(!hardware&&auto.state.fallback,"Hardware auto path did not start in WebGPU");
        const glOriginal=await frame(auto,"fallback");
        await replace(auto,"gl");
        proof.contextLoss=compare(glOriginal,await frame(auto,"restored-gl"));
    }finally{auto.dispose()}
    // Simulate absent optional browser APIs without changing any rendered data.
    Object.defineProperty(navigator,"gpu",{value:undefined,configurable:true});
    const proto=WebGL2RenderingContext.prototype,extension=proto.getExtension;
    proto.getExtension=function(key){
        if(["EXT_color_buffer_float","EXT_disjoint_timer_query_webgl2"].includes(key))return null;
        return extension.call(this,key);
    };
    try{
        const reduced=await create("auto");
        try{
            check(reduced.engine.backend==="webgl2"&&reduced.state.fallback,"Missing browser fallback");
            check(!reduced.engine.device.hdr&&reduced.state.notes.some(n=>n.includes("RGBA8")),"Missing format note");
            await frame(reduced);
            proof.missingFeatures={fallback:reduced.state.fallback,notes:reduced.state.notes};
        }finally{reduced.dispose()}
    }finally{
        proto.getExtension=extension;
        delete navigator.gpu;
    }
    return {log,proof,images,modules:sdk.modules,inlineGuard:!!sdk.createGuardedEngine};
}

let browser;
try{
    const fixture=args.sdk?{sdk:resolve(args.sdk),cards:args.cards?resolve(args.cards):null}:lightwell();
    const routes={"/sdk.mjs":fixture.sdk,"/frame.mjs":join(root,"tests/webgpu_web.mjs"),
                  "/guard.mjs":join(root,"web/recovery.mjs")};
    if(fixture.cards)routes["/open.bin"]=fixture.cards;
    const requests={};
    browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
        args:["--enable-gpu","--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-features=Vulkan",
            ...(hardware?["--use-angle=vulkan","--use-vulkan=native"]:
                ["--use-angle=swiftshader","--use-vulkan=swiftshader","--enable-unsafe-swiftshader"])]});
    const page=await browser.newPage({viewport:{width,height},deviceScaleFactor:1});
    const errors=[];
    page.on("pageerror",error=>errors.push(error.message));
    await page.route("**/*",route=>{
        const url=new URL(route.request().url()),path=url.pathname;
        requests[path]=(requests[path]??0)+1;
        if(url.origin!=="http://127.0.0.1")return route.abort();
        if(path==="/")return route.fulfill({contentType:"text/html",body:'<link rel="icon" href="data:,"><body style="margin:0">d</body>'});
        if(!Object.hasOwn(routes,path))return route.abort();
        return route.fulfill({contentType:path.endsWith(".mjs")?"text/javascript":"application/octet-stream",path:routes[path]});
    });
    await page.goto("http://127.0.0.1/");
    const {images,...report}=await page.evaluate(exercise,{hardware,width,height,cards:!!fixture.cards});
    for(const [url,count] of Object.entries(requests)){
        if((url!=="/"&&!Object.hasOwn(routes,url))||count!==1)throw Error("Unexpected request "+url+" × "+count);
    }
    if(errors.length)throw Error(errors.join("\n"));
    mkdirSync(output,{recursive:true});
    report.requests=requests;
    report.hardwareRequired=hardware;
    report.extent=[width,height];
    report.sdkSha256=createHash("sha256").update(readFileSync(fixture.sdk)).digest("hex");
    report.frames={};
    for(const [name,base64] of Object.entries(images)){
        const bytes=Buffer.from(base64,"base64"),path=name+".png";
        writeFileSync(join(output,path),bytes);
        report.frames[name]={path,sha256:createHash("sha256").update(bytes).digest("hex")};
    }
    writeFileSync(join(output,"recovery.json"),JSON.stringify(report,null,2)+"\n");
    console.log(JSON.stringify(report.proof,null,2));
}finally{
    await browser?.close();
    rmSync(temp,{recursive:true,force:true});
}
