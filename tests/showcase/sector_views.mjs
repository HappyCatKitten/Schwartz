#!/usr/bin/env node
// Compare fixed-clock frames from hosted Lower Sector builds. A second site
// supplies the ordinary card capture when comparing projection counts.
import assert from "node:assert/strict";
import {spawn} from "node:child_process";
import {mkdirSync,writeFileSync} from "node:fs";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";
import {parseArgs} from "node:util";
import {png} from "./rgba.mjs";

const {values:arg}=parseArgs({options:{
    site:{type:"string",default:"dist/site/scenes/lower-sector"},reference:{type:"string"},
    out:{type:"string",default:"dist/sector-views"},width:{type:"string",default:"960"},
    backend:{type:"string",default:"webgpu"},profile:{type:"string",default:"full"},
    software:{type:"boolean"},save:{type:"boolean"},
    paired:{type:"string"},light:{type:"string",default:"day"},identical:{type:"boolean"}
}});
const width=Number(arg.width),height=Math.round(width*9/16);
assert.ok(Number.isInteger(width)&&width>=320&&width<=2560);
assert.ok(["webgpu","webgl2"].includes(arg.backend));
assert.ok(["compact","full"].includes(arg.profile));
const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const host=fileURLToPath(new URL("../../tools/serve.py",import.meta.url));
const reader=fileURLToPath(new URL("../webgpu_web.mjs",import.meta.url));
if(arg.paired){
    assert.ok(arg.reference&&/^[a-z0-9-]+$/.test(arg.paired),"--paired needs --reference and a filename prefix");
    assert.ok(["day","night"].includes(arg.light));
}else assert.ok(!arg.identical&&arg.light==="day","Use --paired to compare two lit builds");
const panels=arg.paired?[1,2].map(camera=>({
    name:arg.paired+(camera===1?"-street":"-bridge"),camera,reference:true,settings:[{}]
})):[
    {name:"18-bridge",camera:2,settings:[{ao:"standard"},{ao:"half"}]},
    {name:"18-mask",camera:2,settings:[{ao:"standard","ao-view":true},{ao:"half","ao-view":true}]},
    {name:"18-street",camera:1,settings:[{ao:"standard"},{ao:"half"}]},
    ...arg.reference?[
        {name:"19-street",camera:1,reference:true,settings:[{"cache-view":"coverage"}]},
        {name:"19-bridge",camera:2,reference:true,settings:[{"cache-view":"coverage"}]},
        {name:"19-lit",camera:1,reference:true,settings:[{}]}
    ]:[]
];
async function sample({width,height,settings,backend,profile,software}){
    const {readFrame}=await import("/schwartz-read.mjs");
    const {e,inputs}=film;
    if(film.mode!==1||e.quality!==(profile==="full"?3:2)||e.backend!==backend||
        !!software!==/llvmpipe|swiftshader/i.test(e.device.name))throw Error("Unexpected camera or renderer "+e.device.name);
    e.canvas.width=width;e.canvas.height=height;
    film.seek(0);
    for(const [key,value] of Object.entries(settings)){
        const control=inputs.get(key);
        if(!control)throw Error("Missing "+key);
        const field=control.type==="checkbox"?"checked":"value";
        control[field]=value;
        control.dispatchEvent(new Event("change"));
        if(control[field]!==value)throw Error("Invalid "+key);
    }
    const position=e.camera.slice();
    e.api.rewind_effects();
    e.reset=true;
    for(let i=0;i<32;i++){
        film.draw(0);
        if(i%4===3&&i!==31)await e.device.gpu?.queue.onSubmittedWorkDone();
    }
    const bytes=await readFrame(e);
    if(film.time!==0||e.camera.some((v,i)=>v!==position[i])||e.device.error||
        e.device.gl?.getError()||e.debug!==(settings["ao-view"]?3:0))throw Error("Unstable frame");
    let rgba="";
    for(let i=0;i<bytes.length;i+=16384)rgba+=String.fromCharCode(...bytes.subarray(i,i+16384));
    const {cards,staticBytes}=e.lightingStats().surfaceCache;
    return {image:btoa(rgba),position,device:e.device.name,cards,staticBytes};
}
function diff(a,b){
    assert.equal(a.length,width*height*4);
    assert.equal(a.length,b.length);
    let absolute=0,bias=0,large=0,max=0;
    for(let i=0;i<a.length;i+=4){
        let peak=0;
        for(let c=0;c<3;c++){
            const delta=b[i+c]-a[i+c];
            absolute+=Math.abs(delta);bias+=delta;peak=Math.max(peak,Math.abs(delta));
        }
        max=Math.max(max,peak);
        large+=peak>=3;
    }
    const n=width*height*3;
    return {mae:absolute/n,bias:bias/n,large,max};
}
const errors=[],results={width,height,backend:arg.backend,profile:arg.profile,frames:32,views:{}};
if(arg.paired)results.light=arg.light;
const reference=new Map();
let browser;
async function capture(site,side){
    const server=spawn(process.env.PYTHON||"python3",[host,resolve(site),"--port","0"],{stdio:["ignore","pipe","ignore"]});
    try{
        const base=await new Promise((ok,no)=>{
            server.stdout.once("data",b=>ok(String(b).match(/http:\/\/[^\s]+/)[0]));
            server.once("exit",()=>no(Error("Scene server stopped.")));
            server.once("error",no);
        });
        for(const camera of [1,2]){
            const p=await browser.newPage({viewport:{width,height},reducedMotion:"reduce"});
            p.setDefaultTimeout(120000);
            p.on("pageerror",err=>errors.push(String(err)));
            p.on("console",m=>{if(m.type()==="error")errors.push(m.text())});
            await p.route("**/schwartz-read.mjs",r=>r.fulfill({path:reader,contentType:"text/javascript"}));
            const url=new URL(base);
            url.search=new URLSearchParams({capture:"",backend:arg.backend,quality:arg.profile,camera,light:arg.light});
            await p.goto(url.href,{waitUntil:"domcontentloaded"});
            await p.waitForFunction(()=>window.film||document.querySelector("#progress")?.hidden);
            assert.deepEqual(errors,[]);
            for(const view of panels.filter(v=>v.camera===camera&&(!side||v.reference))){
                for(const phase of view.reference?[side??"after"]:["before","after"]){
                    const settings={ao:"standard","ao-view":false,"cache-view":"lit",
                        ...(view.settings[phase==="before"?0:1]??view.settings[0])};
                    const {image,...row}=await p.evaluate(sample,{width,height,settings,
                        backend:arg.backend,profile:arg.profile,software:arg.software});
                    assert.deepEqual(errors,[]);
                    const buffer=Buffer.from(image,"base64"),id=view.name;
                    if(arg.save)writeFileSync(join(arg.out,id+"-"+phase+".png"),png(buffer,width,height));
                    const report=results.views[id]??={};
                    report[phase]=row;
                    if(phase==="before")reference.set(id,buffer);
                    else{
                        assert.deepEqual(report.before.position,row.position);
                        assert.equal(report.before.device,row.device);
                        if(view.reference&&!arg.paired)assert.ok(report.before.cards<row.cards);
                        else assert.equal(report.before.cards,row.cards);
                        report.delta=diff(reference.get(id),buffer);
                        if(arg.identical)assert.ok(buffer.equals(reference.get(id)),"Render changed "+id);
                        else assert.ok(report.delta.mae>0,"Unchanged "+id);
                        console.log(id,report.delta);
                        reference.delete(id);
                    }
                }
            }
            await p.close();
        }
    }finally{server.kill()}
}
try{
    mkdirSync(arg.out,{recursive:true});
    const args=["--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-gpu","--use-angle=vulkan",
        "--enable-features=Vulkan","--disable-dev-shm-usage",...(arg.software?
            ["--enable-unsafe-swiftshader","--use-vulkan=swiftshader","--use-webgpu-adapter=swiftshader"]:
            ["--use-vulkan=native"])];
    browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,args});
    results.browser=browser.version();
    if(arg.reference)await capture(arg.reference,"before");
    await capture(arg.site,null);
    assert.equal(reference.size,0);
    writeFileSync(join(arg.out,"views.json"),JSON.stringify(results,null,2)+"\n");
}finally{await browser?.close()}
