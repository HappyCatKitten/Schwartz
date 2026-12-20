#!/usr/bin/env node
// Run node tests/film_gpu.mjs [sdk.mjs] [--hardware].
// Compare actual WebGPU meter targets against the WebGL 2 camera, with no
// readback during normal engine rendering. This file owns all test copies.
import {execFileSync} from "node:child_process";
import {mkdtempSync,readFileSync,rmSync} from "node:fs";
import {tmpdir} from "node:os";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";
const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT ?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href : "playwright");

function bundle(){
    const file=process.argv.slice(2).find(arg=>!arg.startsWith("--"));
    if(file)return readFileSync(file,"utf8");
    const dir=mkdtempSync(join(tmpdir(),"schwartz-film-"));
    try{
        const path=join(dir,"test.mjs");
        execFileSync(PYTHON||"python3",["build.py","--modules","webgpu,cinematic,exposure",
            "--sdk-only","--compact","--sdk",path,"--report",join(dir,"game.json")],
            {cwd:fileURLToPath(new URL("../",import.meta.url))});
        return readFileSync(path,"utf8");
    }finally{rmSync(dir,{recursive:true,force:true});}
}

async function test(source){
    const url=URL.createObjectURL(new Blob([source],{type:"text/javascript"}));
    const {createEngine}=await import(url);
    URL.revokeObjectURL(url);
    const check=(v,why)=>{if(!v)throw Error(why)};
    const near=(a,b,tolerance,why)=>check(Number.isFinite(a)&&Math.abs(a-b)<tolerance,why+" "+a+" vs "+b);
    const decode=(r,g)=>(Math.round(r*255)+g)*(16/255)-8;
    async function run(backend){
        const canvas=document.createElement("canvas");
        canvas.width=384;canvas.height=216;
        const e=await createEngine(canvas,0,{backend}),d=e.device,gl=d.gl,gpu=d.gpu;
        check(e.backend===backend&&d.hdr,"Missing "+backend+" HDR renderer");
        e.quality=3;e.resolution=1;e.taa=false;
        e.setRenderScale?.(100);
        e.setRadiance?.(false);
        for(const i of [4,6,7,11,12,15,16,17,18,19,31,35,36,37,38,39])e.settings[i]=0;
        e.settings[13]=e.settings[14]=1;
        e.updateSettings();e.actors=[];
        for(const [x,value] of [[-.5,.2],[.5,1]]) {
            const card=e.createActor(0,[x,100,0]);
            card[2]=4;
            card.splice(9,10,.95,1,.02,value,value,value,.9,0,1,-1);
            card[27]=.05;
            e.addActor(card);
        }
        e.updateActors();
        const results=[];
        let passCount=0,slot=0;
        if(gpu){
            const group=d.group.bind(d);
            d.group=(key,offset,input)=>{
                if(key==="meter"||key==="adapt")passCount++;
                if(key==="present")slot=offset;
                return group(key,offset,input);
            };
        }
        // Capture the image and meter before yielding the canvas swapchain.
        const pixelCanvas=document.createElement("canvas");
        pixelCanvas.width=canvas.width;pixelCanvas.height=canvas.height;
        const context=pixelCanvas.getContext("2d",{willReadFrequently:true});
        async function render(x,dt=0,active=true){
            e.camera=[x,100,.5,0,0,40];
            slot=0;passCount=0;e.draw(dt);
            context.drawImage(canvas,0,0);
            const rgb=Array.from(context.getImageData(192,108,1,1).data.slice(0,3));
            const state={rgb};
            if(gl)slot=gl.getUniform(d.programs[9].handle,d.programs[9].param)[1];
            if(gpu)check(passCount===(active?2:0),"Unexpected meter pass count "+passCount);
            check(active?(slot===47||slot===48):slot===0,"History selection "+slot);
            if(active){
                let bytes;
                if(gl){
                    bytes=new Float32Array(4);
                    gl.bindFramebuffer(gl.READ_FRAMEBUFFER,d.targets[slot].fbo);
                    gl.readPixels(0,0,1,1,gl.RGBA,gl.FLOAT,bytes);
                    gl.bindFramebuffer(gl.READ_FRAMEBUFFER,null);
                }else{
                    const buf=gpu.createBuffer({size:8,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
                    try{
                        const encoder=gpu.createCommandEncoder();
                        encoder.copyTextureToBuffer({texture:d.textures[slot].tex},{buffer:buf},[1,1]);
                        gpu.queue.submit([encoder.finish()]);
                        await buf.mapAsync(GPUMapMode.READ);
                        // Both channels are unsigned [0,1] half-floats.
                        bytes=Array.from(new Uint16Array(buf.getMappedRange()),u=>{
                            const exponent=u>>>10,fraction=u&1023;
                            return exponent?(1024+fraction)*2**(exponent-25):fraction*2**-24;
                        });
                    }finally{buf.destroy();}
                }
                state.slot=slot;
                state.ev=decode(bytes[0],bytes[1]);
                state.goal=decode(bytes[2],bytes[3]);
            }
            if(gl)check(!gl.getError(),"Invalid GL state");
            if(d.error)throw d.error;
            results.push(state);
            return state;
        }
        const baseline=await render(-.5,0,false);
        const config={minEV:-1,maxEV:1,grade:0};
        e.setExposure(config);
        const dark=await render(-.5);
        near(dark.ev,1,.005,"Dark");
        check(dark.rgb[1]>baseline.rgb[1]+10,"Missing positive exposure compensation");
        const bright=await render(.5,.1);
        near(bright.goal,-1,.005,"Bright");
        check(bright.slot!==dark.slot,"History did not alternate");
        near(bright.ev,-1+2*Math.exp(-.3),.005,"Darkening");
        near((await render(.5)).ev,bright.ev,.005,"Exposure changed at rest");
        e.reset=true;
        const cut=await render(.5);
        near(cut.ev,-1,.005,"Cut");
        check(cut.rgb[1]<bright.rgb[1]-10,"Wrong history presented");
        const back=await render(-.5,.1);
        near(back.ev,1-2*Math.exp(-.15),.005,"Brightening");
        e.debug=1;
        await render(.5,0,false);
        e.debug=0;
        near((await render(.5)).ev,-1,.005,"Debug state");
        e.setExposure({strength:0,warmth:1});
        const amber=await render(-.5,0,false);
        e.setExposure({strength:0,warmth:-1});
        const blue=await render(-.5,0,false);
        check(amber.rgb[0]>blue.rgb[0]&&amber.rgb[2]<blue.rgb[2],"Incorrect white balance");
        // Neither the sky nor either lamp dominates the median. Exercise
        // fractional-bin accumulation and several source pixel grids.
        for(const x of [-.08,0,.104]){
            e.setExposure({grade:.65,shadows:[0,0,.25],highlights:[.06,0,0]});
            e.reset=true;
            await render(x);
        }
        if(e.modules.includes("cinematic")){
            e.setExposure(null);
            e.settings[35]=4;e.settings[36]=11;e.updateSettings();
            await render(.04,0,false);
            const blurred=context.getImageData(0,0,384,216).data;
            e.settings[36]=0;e.updateSettings();
            await render(.04,0,false);
            const clear=context.getImageData(0,0,384,216).data;
            let changed=0;
            for(let i=0;i<clear.length;i+=4)changed+=Math.abs(clear[i]-blurred[i])>3;
            check(changed>100,"No aperture response "+changed);
        }
        const name=d.name;e.dispose();
        return {name,results};
    }
    const a=await run("webgl2"), b=await run("webgpu");
    let maxEV=0,maxRGB=0;
    for(const [i,state] of a.results.entries()){
        const other=b.results[i];
        if(state.ev!==undefined){
            maxEV=Math.max(maxEV,Math.abs(state.ev-other.ev),Math.abs(state.goal-other.goal));
        }
        maxRGB=Math.max(maxRGB,...state.rgb.map((v,j)=>Math.abs(v-other.rgb[j])));
    }
    check(maxEV<.025&&maxRGB<=4,"Camera disagreement "+JSON.stringify({maxEV,maxRGB,a,b}));
    return {webgpu:b.name,webgl:a.name,frames:a.results.length,maxEV,maxRGB};
}
const hardware=process.argv.includes("--hardware");
const source=bundle();
const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
    args:["--ignore-gpu-blocklist","--enable-gpu","--use-angle=vulkan","--enable-features=Vulkan",
        "--enable-unsafe-webgpu",...(hardware?["--use-vulkan=native"]:["--use-vulkan=swiftshader",
            "--enable-unsafe-swiftshader","--use-webgpu-adapter=swiftshader"])]});
try{
    const page=await browser.newPage();
    await page.route("http://localhost/**",r=>r.fulfill({contentType:"text/html",body:"<!doctype html>"}));
    await page.goto("http://localhost/");
    const result=await page.evaluate(test,source);
    if(hardware&&/swiftshader|llvmpipe|software/i.test(result.webgpu))throw Error("Expected hardware WebGPU");
    console.log("PASS",result);
}finally{await browser.close();}
