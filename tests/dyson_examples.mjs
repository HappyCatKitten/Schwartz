// node tests/dyson_examples.mjs <packed HTML or directory> [--hardware] [--webgpu]
// Playwright only. Load offline, with a small buffer and no video encoding.
import assert from "node:assert/strict";
import {resolve} from "node:path";
import {pathToFileURL} from "node:url";

const {CHROME_BIN,SCHWARTZ_PLAYWRIGHT}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const input=process.argv.slice(2).find(arg=>!arg.startsWith("--"));
if(!input)throw Error("Supply Dyson Sphere.html or its directory.");
const file=pathToFileURL(resolve(input,/\.html?$/i.test(input)?"":"Dyson Sphere.html"));
const hardware=process.argv.includes("--hardware");
const webgpu=process.argv.includes("--webgpu");

function capture(){
    const f=window.film,e=f.e,gl=e.device.gl;
    const expect=(ok,why)=>{if(!ok)throw Error(why+" at "+f.time+" s")};
    const delta=(a,b)=>a.reduce((n,x,i)=>n+Math.abs(x-b[i]),0)/a.length;
    expect(f.duration===32&&f.step===4&&f.aspect===32/15&&typeof f.renderAudio==="function","capture contract");
    const {width:w,height:h}=e.canvas;
    const sampler=gl?null:new OffscreenCanvas(w,h).getContext("2d",{willReadFrequently:true});
    let pixels=new Uint8Array(w*h*4);
    // Compare coarse luminance tiles instead of hashes, so subpixel jitter
    // can't turn eight copies of a single still into eight distinct shots.
    function picture(){
        if(gl){
            gl.readPixels(0,0,w,h,gl.RGBA,gl.UNSIGNED_BYTE,pixels);
            expect(!gl.getError()&&!gl.isContextLost(),"WebGL frame failed");
        }else{
            sampler.drawImage(e.canvas,0,0);
            pixels=sampler.getImageData(0,0,w,h).data;
            expect(!e.device.error,"WebGPU frame failed");
        }
        const bins=new Float32Array(16*6);
        let sum=0,square=0;
        for(let y=0,i=0;y<h;y++)for(let x=0;x<w;x++,i+=4){
            const l=(pixels[i]+2*pixels[i+1]+pixels[i+2])/4;
            bins[Math.floor(y*6/h)*16+Math.floor(x*16/w)]+=l;
            sum+=l;square+=l*l;
        }
        const mean=sum/(w*h);
        expect(square/(w*h)-mean*mean>9,"blank or saturated frame");
        return bins.map(x=>x*bins.length/(w*h));
    }
    const shots=[],convoy=()=>e.actors.filter(a=>a[0]>=210&&a[0]<=214).flatMap(a=>a.slice(3,9));
    const sails=e.actors.find(a=>a[0]===3001);
    const jets=e.actors.filter(a=>a[0]>=220&&a[0]<230);
    expect(sails&&jets.length===10,"missing solar sails or drive lamps");
    // Project the nozzles back into the hull's local frame. Both emitters
    // must follow the banked ship, including when a cut changes mesh LOD.
    function formation(active){
        for(const [j,lamp] of jets.entries()){
            expect((lamp[17]>0)===active,"exhaust state leaked across a cut");
            const ship=e.actors.find(a=>a[0]===210+(j>>1));
            const [a,b,c]=ship.slice(6,9).map(angle=>angle*Math.PI/180);
            const [dx,dy,dz]=lamp.slice(3,6).map((v,k)=>v-ship[3+k]);
            const x=dx*Math.cos(b)-dz*Math.sin(b),z=dx*Math.sin(b)+dz*Math.cos(b);
            const y=dy*Math.cos(a)+z*Math.sin(a);
            const local=[x*Math.cos(c)+y*Math.sin(c),y*Math.cos(c)-x*Math.sin(c),
                z*Math.cos(a)-dy*Math.sin(a)];
            expect(delta(local,[j%2?1.12:-1.12,-.074,2.15])<.0001,"detached thruster");
        }
    }
    f.seek(0);
    const parked=convoy(),startAngle=sails[7];
    expect(parked.length>0,"missing service convoy");
    let closest=Infinity;
    for(let i=0;i<8;i++){
        expect(Math.abs(f.time-i*f.step)<1e-6,"shot clock");
        const start=picture();
        for(const other of shots)closest=Math.min(closest,delta(start,other));
        shots.push(start);
        const flight=i===2||i===4,pose=convoy();
        formation(flight);
        if(i>0)expect(sails[7]>startAngle,"stationary sail fleet");
        if(!flight)expect(delta(parked,pose)<.001,"convoy left its parked position");
        if(flight||[1,3,6].includes(i)){
            f.draw(f.step-1/60);
            expect(delta(start,picture())>1,"stationary macro or flyby");
            if(flight){
                // The solar-panel shot may also feature an active formation.
                formation(true);
                expect(delta(pose,convoy())>.01,"convoy did not move");
                f.seek(i*f.step);
                expect(delta(pose,convoy())<.001,"convoy position changed on replay");
            }
        }
        f.next();
    }
    expect(f.time===0&&closest>1,"repeated shot or broken loop");
    expect(delta(parked,convoy())<.001,"convoy leaked into another shot");

    expect(sails[7]===startAngle,"sail phase changed on loop");
    // Bypass the film's per-frame setter and exercise the real Wasm binding.
    // Rewind camera jitter before every comparison, without advancing time.
    const options={center:[0,0,0],time:0,radius:39};
    function fixed(settings){
        if(settings!==undefined)e.setStellar(settings);
        e.api.rewind_effects();
        e.reset=true;e.draw(0);
        return picture();
    }
    const orbit={center:[-48.8,92.67,160.91],radius:13};
    const eclipse=fixed(options);
    e.setSatellite(null);
    const clear=fixed(options);
    expect(delta(eclipse,clear)>5,"moon failed to occult the photosphere");
    e.setSatellite(orbit);
    for(const bad of [{center:[]},{center:[0,0,0],radius:0},{...orbit,radius:Infinity}]){
        let rejected=false;
        try{e.setSatellite(bad)}catch(error){rejected=error instanceof RangeError}
        expect(rejected,"invalid moon state accepted");
    }
    expect(delta(eclipse,fixed(options))<.5,"lunar depth changed on restore");
    const star=fixed(options),off=fixed(null);
    expect(delta(star,off)>1,"stellar disable had no effect");
    expect(delta(star,fixed(options))<.5,"stellar restore changed the scene");
    // At this angle most of the plumes are over empty space. Removing
    // their spotlights should reduce the resolved blue-white wake.
    f.seek(16.45);
    const drive=fixed();
    for(const lamp of jets){
        lamp[17]=0;
        e.buffer().set(lamp);
        expect(e.api.set_actor(e.actors.indexOf(lamp)),"failed to disable exhaust");
    }
    const coast=fixed();
    const jetGain=drive.reduce((n,x,i)=>n+x-coast[i],0)/drive.length;
    expect(jetGain>.1,"missing luminous exhaust");
    f.seek(27.1);
    const previous=Array.from(e.settings);
    const weak=fixed({...options,time:f.time,output:.05});
    for(const invalid of [false,{unknown:1},{radius:0},{center:[0,0]},{center:[0,NaN,0]},
        {brightness:Infinity},{activity:-1},{time:-.01},{rotation:1e6},{dust:-1},{output:9}]){
        let rejected=false;
        try{e.setStellar(invalid)}catch(error){rejected=error instanceof TypeError||error instanceof RangeError}
        expect(rejected,"bad stellar settings accepted");
    }
    expect(delta(weak,fixed())<.5,"invalid update changed the active settings");
    const full=fixed({...options,time:f.time,output:8});
    const gain=full.reduce((n,x,i)=>n+x-weak[i],0)/full.length;
    expect(gain>.05,"collector output did not brighten the hardware");
    expect(previous.every((x,i)=>x===e.settings[i]),"stellar controls changed level settings");
    return {shots:shots.length,nearestDelta:closest.toFixed(2),jetGain:jetGain.toFixed(2),outputGain:gain.toFixed(2),gpu:e.device.name};
}

async function live(page){
    // Reduced motion starts paused. Sample within the key handler because
    // the browser discards the drawing buffer after compositing.
    await page.evaluate(()=>{
        const canvas=document.querySelector("canvas"),{width:w,height:h}=canvas;
        const sampler=new OffscreenCanvas(w,h).getContext("2d",{willReadFrequently:true});
        window.cuts=[];
        window.addEventListener("keydown",event=>{
            if(!event.code.startsWith("Arrow"))return;
            sampler.drawImage(canvas,0,0);
            const rgba=sampler.getImageData(0,0,w,h).data;
            let sum=0;
            for(let i=0;i<rgba.length;i+=4)sum+=rgba[i]+rgba[i+1]+rgba[i+2];
            window.cuts.push(sum/(3*w*h));
        });
    });
    const label=()=>page.locator("#play").getAttribute("aria-label");
    const sound=()=>page.locator("#audio").getAttribute("aria-pressed");
    assert.equal(await label(),"Play");
    for(const key of ["ArrowRight","ArrowRight","ArrowLeft"])await page.keyboard.press(key);
    const [a,b,c]=await page.evaluate(()=>window.cuts);
    assert.ok(Math.abs(a-b)>.1&&Math.abs(a-c)<2,"live cut or rewind did not change shots");
    assert.equal(await sound(),"false");
    await page.keyboard.press("m");assert.equal(await sound(),"true");
    await page.keyboard.press("Space");assert.equal(await label(),"Pause");
    await page.keyboard.press("m");assert.equal(await sound(),"false");
    await page.keyboard.press("Space");assert.equal(await label(),"Play");
}

const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
    args:[...(webgpu?["--enable-unsafe-webgpu"]:[]),...(hardware?
        ["--ignore-gpu-blocklist","--enable-gpu","--use-angle=vulkan","--enable-features=Vulkan","--use-vulkan=native"]:
        webgpu?["--use-angle=vulkan","--enable-features=Vulkan","--enable-unsafe-swiftshader",
            "--use-vulkan=swiftshader","--use-webgpu-adapter=swiftshader"]:
            ["--use-angle=swiftshader","--enable-unsafe-swiftshader"])]});
try{
    const viewport=hardware?{width:448,height:210}:{width:256,height:120};
    const page=await browser.newPage({offline:true,viewport,reducedMotion:"reduce"});
    const errors=[];
    page.on("pageerror",error=>errors.push(error.message));
    page.on("console",m=>{if(m.type()==="error")errors.push(m.text())});
    page.on("request",r=>{
        if(!r.url().startsWith("data:")&&!r.url().startsWith("blob:")&&
            !(r.isNavigationRequest()&&r.url().split("?")[0]===file.href))errors.push(r.url());
    });
    for(const mode of ["?capture",""]){
        const backend=webgpu?"webgpu":"webgl2";
        await page.goto(file.href+(mode?mode+"&":"?")+"backend="+backend);
        await page.waitForFunction(()=>!document.querySelector("#wait")||document.querySelector("#wait").dataset.failed);
        assert.deepEqual(errors,[]);
        if(mode){
            assert.equal(await page.evaluate(()=>film.e.backend??"webgl2"),backend);
            console.log("Dyson Sphere",await page.evaluate(capture));
        }
        else await live(page);
        assert.deepEqual(errors,[]);
    }
    console.log("Live controls and offline loading passed.");
}finally{await browser.close()}
