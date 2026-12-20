// Verify the packaged lab. Only this test drives a fixed clock and waits for
// WebGPU packets, so each measured frame uses the preceding frame's depth.
// node tests/sundial_web.mjs dist/Sundial.html [--hardware] [--capture DIR]
import {mkdirSync,writeFileSync} from "node:fs";
import {join,resolve} from "node:path";
import {pathToFileURL} from "node:url";
import {strict as assert} from "node:assert";
import {parseArgs} from "node:util";

const {values:{hardware,capture},positionals}=parseArgs({
    options:{hardware:{type:"boolean"},capture:{type:"string"}},allowPositionals:true
});
assert.equal(positionals.length,1,"Pass the path to the packaged Sundial.html");
const file=resolve(positionals[0]);
const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
    args:["--enable-gpu","--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-features=Vulkan",
        ...(hardware?["--use-angle=vulkan","--use-vulkan=native"]:
            ["--use-angle=swiftshader","--use-vulkan=swiftshader","--enable-unsafe-swiftshader"])]});

// Uses the actual court built by examples/sundial.rs. Sample the unobstructed
// floor between the pots and posts and away from the transverse tie beams.
async function measure({feedback,backend,save}){
    const e=lab.engine,canvas=e.canvas;
    const check=(v,why)=>{if(!v)throw Error(why)};
    const button=id=>document.getElementById(id);
    const pipe=e.device.shadowFeedback;
    const gpuErrors=[];
    e.device.gpu?.addEventListener("uncapturederror",event=>gpuErrors.push(event.error.message));
    const tick=async()=>{
        window.drawLabFrame(0);
        if(pipe)await Promise.all(pipe.slots.map(slot=>slot.pending));
        check(!e.device.error&&!gpuErrors.length,gpuErrors[0]||"GPU failure");
    };
    check(e.backend===backend&&lab.index===5&&e.quality===1,"Wrong Aerial test settings");
    const support=backend==="webgpu";
    check(button("feedback").disabled!==support,"Incorrect feedback availability");
    const tag=feedback?"after":"before";
    const snapshot=(name)=>save?window.saveSun(name+"-"+tag,canvas.toDataURL()):null;
    const {width:w,height:h}=canvas;
    const ctx=Object.assign(document.createElement("canvas"),{width:w,height:h}).getContext("2d",{willReadFrequently:true});
    function read(){
        ctx.drawImage(canvas,0,0);
        return ctx.getImageData(0,0,w,h).data;
    }
    const stats=()=>e.lightingStats();
    const cold=stats().shadowPages;
    check(cold.drawn===2&&!cold.hits,"Initial page raster budget");
    for(let i=1;i<47;i++)await tick();
    // Exactly 48 frames on both paths, including the first at boot. Read
    // synchronously before presentation, without labels or DOM overlays.
    window.drawLabFrame(0);
    const beauty=read();
    await snapshot("sundial");
    const {shadowPages:pages,shadowFeedback:f}=stats();
    check(pages.drawn===0&&pages.requested===32&&pages.hits===32,"Atlas did not settle");
    check(f.active===feedback&&f.enabled===feedback&&f.bytes===(feedback?8192:0)&&!f.errors,
        "Unexpected receiver state "+JSON.stringify(f));
    check(feedback?f.age===1&&f.coverage>.8:f.submitted===0,"Stale or unexpected observation");

    // Diagnostic passes do not use temporal reconstruction. Transform a
    // predicted point on y=0 through the current camera to the canvas.
    e.taa=false;
    button("only").click();
    await tick();
    window.drawLabFrame(0);
    const shadow=read();
    await snapshot("sundial-shadow");
    const [ex,ey,ez,yaw,pitch,vfov]=e.camera;
    const sy=Math.sin(yaw),cy=Math.cos(yaw),sp=Math.sin(pitch),cp=Math.cos(pitch);
    function floor(x,z){
        const across=(x-ex)*cy+(z-ez)*sy;
        const ahead=(x-ex)*sy-(z-ez)*cy;
        const depth=ahead*cp-ey*sp;
        const focal=h/(2*Math.tan(vfov*Math.PI/360));
        const u=Math.floor(w/2+across*focal/depth);
        const v=Math.floor(h/2+(ey*cp+sp*ahead)*focal/depth);
        check(depth>0&&u>=0&&u<w&&v>=0&&v<h,"Floor point outside view");
        return 4*(u+v*w);
    }
    const luma=i=>(beauty[i]+2*beauty[i+1]+beauty[i+2])/1020;
    const radians=Math.PI/180;
    const offset=4.95*Math.sin(e.settings[2]*radians)/Math.tan(e.settings[3]*radians);
    let dark=0,light=0,count=0,distinct=0,litContrast=0;
    for(let k=35;k<59;k++){
        const x=.32+(k-31)*.126-offset;
        let delta=0;
        for(let r=0;r<13;r++){
            const z=1.27+.05*r;
            const center=floor(x,z),gap=floor(x+.063,z);
            const a=shadow[center]/255,b=shadow[gap]/255;
            litContrast+=luma(gap)-luma(center);
            dark+=a;light+=b;delta+=b-a;count++;
        }
        distinct+=delta/13>.3;
    }
    lab.setMode(2);
    await tick();
    window.drawLabFrame(0);
    const overlay=read();
    await snapshot("sundial-coverage");
    let fine=0;
    for(let i=0;i<overlay.length;i+=4)fine+=overlay[i+1]>overlay[i];
    const report={device:e.device.name,camera:e.camera.slice(),width:w,height:h,pages,
        cold:cold.drawn,feedback:f,teal:fine/(w*h),dark:dark/count,light:light/count,
        contrast:(light-dark)/count,litContrast:litContrast/count,distinct};
    // Verify the live controls too. Cascades must stop in-flight reads. A
    // return to fine pages restores the choice. The dial is a dynamic caster.
    lab.setMode(1);await tick();
    check(!stats().shadowPages.requested&&!stats().shadowFeedback.bytes&&button("feedback").disabled,
        "Cascades retained pages or feedback");
    lab.setMode(0);await tick();
    check(stats().shadowFeedback.enabled===feedback,"Lost planner selection");
    button("only").click();
    button("predict").click();await tick();
    check(!stats().shadowFeedback.bytes,"Prediction kept feedback buffers");
    button("feedback").click();await tick();
    check(stats().shadowFeedback.enabled===support,"Feedback button");
    button("refresh").click();await tick();
    check(stats().shadowPages.drawn===2&&!stats().shadowPages.hits,"Refill did not clear the atlas");
    const dial=e.actors.find(a=>a[0]===48001),angle=dial[7];
    lab.play(true);
    window.drawLabFrame(20);
    check(dial[7]!==angle,"Dial is stationary");
    lab.play(false);
    // The original close-up test works with ordinary pages on both APIs.
    // Count complete bright-dark-bright cycles on a fixed patch of the floor.
    button("predict").click();
    const quality=button("quality");
    quality.value=2;
    quality.dispatchEvent(new Event("input"));
    lab.preset(1);
    button("only").click();
    check(e.debug===6&&e.quality===2,"Pergola controls");
    for(let i=0;i<20;i++)await tick();
    function cycles(){
        window.drawLabFrame(0);
        const rgba=read(),counts=[];
        for(let y=150;y<185;y++){
            let lit=false,dim=false,n=0;
            const row=Math.floor(y*h/288);
            for(let x=Math.floor(200*w/512);x<380*w/512;x++){
                const red=rgba[4*(row*w+x)];
                if(red>=204){
                    if(dim)n++;
                    lit=true;dim=false;
                }else if(red<=102&&lit)dim=true;
            }
            counts.push(n);
        }
        return counts.sort((a,b)=>a-b)[17];
    }
    report.pergola={fine:cycles()};
    lab.setMode(1);
    report.pergola.cascades=cycles();
    check(report.pergola.fine>report.pergola.cascades+6,"Pergola slats lost");
    return report;
}

async function run(backend,feedback){
    const save=!!capture&&backend==="webgpu";
    const viewport=save?{width:1920,height:1080}:{width:512,height:288};
    const page=await browser.newPage({viewport});
    const errors=[];
    page.on("pageerror",error=>errors.push(String(error)));
    try{
        if(save)await page.exposeFunction("saveSun",(name,png)=>{
            assert.match(name,/^sundial(-shadow|-coverage)?-(before|after)$/);
            writeFileSync(join(capture,name+".png"),Buffer.from(png.split(",")[1],"base64"));
        });
        await page.addInitScript(()=>{
            const next=requestAnimationFrame;
            window.requestAnimationFrame=fn=>{
                if(fn.name!=="frame")return next(fn);
                window.drawLabFrame=fn;
                return 1;
            };
        });
        await page.goto(pathToFileURL(file).href+"?view=aerial&backend="+backend+"&feedback="+Number(feedback));
        await page.waitForFunction(()=>window.lab&&window.drawLabFrame,undefined,{polling:25});
        await page.evaluate(async()=>{
            window.drawLabFrame(0);
            const pipe=lab.engine.device.shadowFeedback;
            if(pipe)await Promise.all(pipe.slots.map(slot=>slot.pending));
        });
        const result=await page.evaluate(measure,{feedback,backend,save});
        assert.deepEqual(errors,[]);
        if(hardware)assert.doesNotMatch(result.device,/swiftshader|llvmpipe/i);
        return result;
    }finally{await page.close()}
}

try{
    if(capture)mkdirSync(capture,{recursive:true});
    const prediction=await run("webgpu",false),feedback=await run("webgpu",true);
    const fallback=await run("webgl2",false);
    const report={prediction,feedback,fallback};
    console.log(JSON.stringify(report,null,2));
    assert.deepEqual(prediction.camera,feedback.camera);
    assert.ok(feedback.teal>prediction.teal+.40,"Receiver coverage did not improve");
    assert.ok(feedback.contrast>prediction.contrast+.25,"Insufficient slat contrast");
    assert.ok(feedback.litContrast>prediction.litContrast+.04,"Lit image lost the slat gaps");
    assert.ok(feedback.distinct>18&&prediction.distinct<8,"Expected distinct projected gaps");
    assert.ok(Math.abs(fallback.teal-prediction.teal)<.04,"WebGL 2 lost ordinary fine pages");
    if(capture)writeFileSync(join(capture,"sundial.json"),JSON.stringify(report,null,2)+"\n");
}finally{await browser.close()}
