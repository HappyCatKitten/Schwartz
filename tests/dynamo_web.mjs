// node tests/dynamo_web.mjs Dynamo.html [--hardware] [--save=folder]
// Optional comparison PNGs are full-sized raw swapchain captures of each view.
import assert from "node:assert/strict";
import {mkdirSync,mkdtempSync,rmSync,writeFileSync} from "node:fs";
import {tmpdir} from "node:os";
import {join,resolve} from "node:path";
import {pathToFileURL} from "node:url";
import {readFrame} from "./webgpu_web.mjs";

const {CHROME_BIN,SCHWARTZ_PLAYWRIGHT}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const input=process.argv.slice(2).find(arg=>!arg.startsWith("--"));
if(!input)throw Error("Supply a packed Dynamo.html");
const file=pathToFileURL(resolve(input));
const hardware=process.argv.includes("--hardware");
const save=process.argv.find(arg=>arg.startsWith("--save="))?.slice(7);
const width=save?1920:hardware?960:320,height=width*9/16;
const errors=[];
const browser=await chromium.launch({executablePath:CHROME_BIN,args:[
    "--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-gpu","--enable-features=Vulkan",
    ...(hardware?["--use-angle=vulkan","--use-vulkan=native"]:
        ["--use-angle=swiftshader","--enable-unsafe-swiftshader","--use-vulkan=swiftshader"])]});
const directory=mkdtempSync(join(tmpdir(),"schwartz-dynamo-"));
const wrapper=pathToFileURL(join(directory,"parent.html"));

async function open(page,suffix){
    await page.goto(file.href+"?"+suffix);
    await page.waitForFunction(()=>document.querySelector("#wait").hidden||document.querySelector("#wait").dataset.failed);
    assert.deepEqual(errors,[]);
    if(suffix.includes("capture")){
        assert.equal(await page.locator("nav").isVisible(),false);
        await page.addScriptTag({content:"function check(ok,msg){if(!ok)throw Error(msg)}\n"+readFrame.toString()});
    }
}
async function render(page,view,finish,count,out){
    const result=await page.evaluate(async({view,finish,count,save})=>{
        const {film}=window,{e}=film,{gpu,gl}=e.device;
        film.seek(view*film.step);
        film.setFinish(finish);
        for(let i=0;i<count;i++){
            film.draw();
            if(gpu&&i%4===3&&i+1<count)await gpu.queue.onSubmittedWorkDone();
        }
        const rgba=await window.readFrame(e);
        if(e.device.error||gl&&(gl.isContextLost()||gl.getError()))throw Error("Failed to render");
        const {width:w,height:h}=e.canvas;
        let png;
        if(save){
            const copy=Object.assign(document.createElement("canvas"),{width:w,height:h});
            copy.getContext("2d").putImageData(new ImageData(new Uint8ClampedArray(rgba.buffer),w,h),0,0);
            png=copy.toDataURL("image/png").split(",")[1];
        }
        // Hold one baseline in the page to compare the entire image without
        // repeated multi-megabyte transfers through the automation protocol.
        let sum=0,changed=0,stable=0,back=0;
        if(window.baseline){
            for(let i=0;i<rgba.length;i+=4){
                let difference=0;
                for(let j=0;j<3;j++)difference+=Math.abs(window.baseline[i+j]-rgba[i+j]);
                sum+=difference;
                if(difference>32)changed++;
                if((i/4)%w<w*.12&&i/4<w*h*.20){stable+=difference;back++}
            }
        }
        if(finish==="base")window.baseline=rgba;
        const actors=e.actors.map(row=>row.slice());
        const selector=actors[1][12];
        actors[1][12]=0;
        return {backend:e.backend,device:e.device.name,camera:e.camera,selector,actors,
            time:film.time,paused:film.paused,settings:e.settings,finish:film.finish,
            triangles:e.stats[4],calls:e.stats[0],w,h,png,mae:sum/(w*h*3),
            change:changed/(w*h),background:stable/Math.max(1,back*3)};
    },{view,finish,count,save:Boolean(out)});
    if(out)writeFileSync(resolve(save,out+".png"),Buffer.from(result.png,"base64"));
    delete result.png;
    return result;
}
async function compare(page,backend,view,count,name){
    const before=await render(page,view,"base",count,name===null?null:name+"before");
    const after=await render(page,view,"graph",count,name===null?null:name+"after");
    assert.equal(before.backend,backend);
    if(hardware)assert.doesNotMatch(before.device,/swiftshader|llvmpipe/i);
    assert.ok(before.paused&&after.paused&&before.selector===0&&after.selector===1);
    assert.equal(before.finish,"base");
    assert.equal(after.finish,"graph");
    for(const key of ["camera","actors","time","settings","triangles","calls","w","h"])
        assert.deepEqual(before[key],after[key],key);
    assert.equal(after.time,view*8);
    assert.ok(after.triangles>40000);
    console.log(backend,after.device,view+1,after.triangles,"triangles",{mae:after.mae,
        changed:after.change,background:after.background});
    assert.ok(after.mae>2&&after.change>.04,"missing finish change");
    if(!view){
        assert.ok(after.background<after.mae*.1,"unexpected global grade");
        const again=await render(page,view,"base",count);
        assert.ok(again.mae<1,"unstable comparison replay "+again.mae);
    }
    return after;
}
try{
    if(save)mkdirSync(save,{recursive:true});
    const page=await browser.newPage({offline:true,viewport:{width,height},deviceScaleFactor:1});
    page.on("pageerror",error=>errors.push(error.message));
    page.on("console",m=>{if(m.type()==="error")errors.push(m.text())});
    page.on("request",r=>{
        if(!r.url().startsWith("data:")&&!r.url().startsWith("blob:")&&
            !(r.isNavigationRequest()&&[file.href,wrapper.href].includes(r.url().split("?")[0])))errors.push(r.url());
    });
    await open(page,"capture&backend=webgpu&finish=base");
    assert.equal(await page.evaluate(()=>film.finish),"base");
    const poses=[];
    const names=["","windings-","manifold-","baseplate-"];
    for(let i=0;i<names.length;i++){
        const shot=await compare(page,"webgpu",i,save?24:hardware?10:3,save?names[i]:null);
        assert.deepEqual([shot.w,shot.h],[width,height]);
        poses.push(JSON.stringify(shot.camera));
        const motion=await page.evaluate(()=>{film.draw(3);return film.e.camera});
        assert.notDeepEqual(motion,shot.camera);
    }
    assert.equal(new Set(poses).size,4);
    assert.equal(await page.evaluate(()=>{
        film.seek(film.duration-.25);film.draw(.5);film.dispose();return film.time;
    }),.25);

    await page.setViewportSize({width:384,height:216});
    await open(page,"capture&backend=webgl2&view=3");
    assert.equal(await page.evaluate(()=>film.time),16);
    // All four cameras must also exercise both endpoints on the GL path.
    for(let i=0;i<names.length;i++){
        const shot=await compare(page,"webgl2",i,4,null);
        assert.equal(JSON.stringify(shot.camera),poses[i],"Different camera on WebGL 2");
    }
    await page.evaluate(()=>film.dispose());

    await open(page,"backend=webgpu&paused");
    const pressed=selector=>page.locator(selector).getAttribute("aria-pressed");
    assert.equal(await pressed("#graph"),"true");
    await page.keyboard.press("a");assert.equal(await pressed("#base"),"true");
    await page.keyboard.press("ArrowRight");
    await page.waitForSelector('[data-view="2"][aria-pressed=true]');
    await page.keyboard.press("Space");
    assert.equal(await page.locator("#play").getAttribute("aria-label"),"Pause");
    await page.keyboard.press("b");
    assert.equal(await pressed("#graph"),"true");
    assert.equal(await page.locator("#play").getAttribute("aria-label"),"Play");
    if(await page.locator("#layers").count()){
        await page.keyboard.press("c");
        assert.equal(await pressed("#layers"),"true");
    }
    for(const [w,h] of [[320,600],[360,720],[558,310],[571,320],[711,450],[960,540],[971,546]]){
        await page.setViewportSize({width:w,height:h});
        await page.locator('[data-view="4"]').click();
        assert.ok(await page.evaluate(()=>[...document.querySelectorAll("nav button:not([hidden])")].every(el=>{
            const r=el.getBoundingClientRect();
            return r.left>=0&&r.right<=innerWidth&&r.top>=0&&r.bottom<=innerHeight;
        })),"clipped controls at "+w);
    }
    writeFileSync(wrapper,'<script>window.events=[];onmessage=e=>events.push(e.data)</script><iframe src="'+
        file.href+'?capture&backend=auto"></iframe>');
    await page.goto(wrapper.href);
    await page.waitForFunction(()=>events.some(e=>e.type==="schwartz:ready"));
    const child=page.frames().find(f=>f.parentFrame());
    await page.evaluate(()=>frames[0].postMessage({type:"schwartz:dispose"},"*"));
    await child.waitForFunction(()=>film.e.disposed);
    assert.deepEqual(errors,[]);
    console.log("Matched views, looping motion, WebGL 2, responsive controls and gallery disposal passed.");
}finally{
    await browser.close();
    rmSync(directory,{recursive:true,force:true});
}
