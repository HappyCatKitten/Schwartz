#!/usr/bin/env node
// Run against generated Pages files, with no modification to the build.
// Usage and units in README.md. Node 20+, Python 3, Playwright and a WebGL 2 browser.
import {spawn} from "node:child_process";
import {createHash} from "node:crypto";
import {existsSync,mkdirSync,writeFileSync} from "node:fs";
import {resolve,dirname,join} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";
import {parseArgs} from "node:util";
import {compareShot,hiddenLight} from "./capture.mjs";
import {inspectSurfaces,checkSurfaces} from "./surfaces.mjs";
import {panelDiagnostic} from "./panel.mjs";
import {checkCaptures} from "./captures.mjs";
import {checkSurfaceCache} from "./cards.mjs";

const {values:arg}=parseArgs({options:{
    site:{type:"string",default:"dist"}, out:{type:"string",default:"dist/verification"},
    mode:{type:"string",default:"gi"}, profile:{type:"string",default:"compact"},
    scene:{type:"string",default:"lower-sector"},
    shots:{type:"string"}, method:{type:"string"}, time:{type:"string",default:"1.2"},
    width:{type:"string",default:"960"}, warm:{type:"string",default:"16"},
    batches:{type:"string",default:"3"}, checkpoint:{type:"string",default:"8"},
    png:{type:"boolean"}, software:{type:"boolean"}, isolated:{type:"boolean"},
    "no-isolation":{type:"boolean"}, "strict-views":{type:"boolean"}, materials:{type:"boolean"},
    panels:{type:"boolean"}, captures:{type:"boolean"}, cards:{type:"boolean"}
}});
const profiles=arg.profile==="both"?["compact","full"]:[arg.profile];
const scene=arg.scene, baseline=arg.mode==="baseline", gi=arg.mode==="gi";
const shots=(arg.shots || (scene==="lower-sector"?"street,bridge,tour":"tour")).split(",");
const dir=resolve(arg.out), local=!/^https?:/.test(arg.site), failures=[];
check(!arg.cards || scene==="lower-sector","Surface cards use the Lower Sector light rigs.");
const where=dirname(fileURLToPath(import.meta.url));
const root=resolve(process.env.SCHWARTZ_ROOT || join(where,"../.."));
const playwright=process.env.SCHWARTZ_PLAYWRIGHT;
const {chromium}=await import(playwright?pathToFileURL(resolve(playwright)).href:"playwright");
const method=gi?"setRadiance":baseline?null:arg.method;
const format=(n)=>n.toFixed(3);
function check(ok,msg){if(!ok)throw Error(msg)}
check(profiles.every(q=>["compact","full"].includes(q)), "Expected compact, full or both.");
check(/^[a-z0-9-]+$/.test(scene), "Invalid scene slug.");
check(shots.every(s=>["street","bridge","tour"].includes(s)), "Unknown camera.");
check(baseline || gi || arg.mode==="toggle" && /^set[A-Z][A-Za-z0-9]+$/.test(method),"Expected baseline, gi, or toggle --method setFeature.");
check(!gi || scene==="lower-sector","GI isolation runs on Lower Sector.");
const steps={warm:+arg.warm,batches:+arg.batches,checkpoint:+arg.checkpoint};
const width=+arg.width, time=+arg.time;
check(Number.isFinite(time)&&time>=0&&time<32,"Invalid film time.");
check(Number.isInteger(width)&&width>=320&&width<=4096,"Width must be between 320 and 4096.");
check(Object.values(steps).every(n=>Number.isInteger(n)&&n>=1&&n<=128),"Unsupported sampling count.");
check((steps.warm+steps.batches*steps.checkpoint)%8===0,"Capture counts must cover full TAA cycles.");
const errors=[];
const report={scene,mode:arg.mode,method,profiles,steps,errors,failures,measurements:{},inputs:{}};
let server,browser;
const trace=()=>writeFileSync(join(dir,"results.json"),JSON.stringify(report,null,2)+"\n");
const expect=(v,msg)=>{if(!v)failures.push(msg)};
function save(name,data){
    for(const [suffix,base64] of Object.entries(data.images))
        writeFileSync(join(dir,name+"-"+suffix+".png"),Buffer.from(base64,"base64"));
    delete data.images;
    report.measurements[name]=data;
    trace();
}
async function launchSite(){
    if(!local)return new URL(arg.site.endsWith("/")?arg.site:arg.site+"/");
    check(existsSync(join(arg.site,"scenes",scene,"index.html")),"Expected a Pages folder with scenes/"+scene+"/index.html");
    server=spawn(process.env.PYTHON || "python3",[join(root,"tools/serve.py"),resolve(arg.site),"--port","0"],{stdio:["ignore","pipe","ignore"]});
    return new Promise((ok,no)=>{
        server.stdout.once("data",b=>{const match=String(b).match(/http:\/\/[^\s]+/);match?ok(new URL(match[0])):no(Error("Missing server URL."))});
        server.once("exit",()=>no(Error("Loopback server stopped.")));
        server.once("error",no);
    });
}
const digest=bytes=>createHash("sha256").update(bytes).digest("hex");
async function open(quality,lighting,site){
    const p=await browser.newPage({viewport:{width,height:Math.round(width*9/16)},deviceScaleFactor:1});
    const id=quality+"-"+lighting, url=new URL("scenes/"+scene+"/index.html",site);
    url.searchParams.set("capture","");
    url.searchParams.set("quality",quality);
    if(lighting==="day"){
        url.searchParams.set("light","day");
        url.searchParams.set("camera","1");
    }
    const chunks=new Set();
    p.on("pageerror",e=>errors.push(id+": "+e.message));
    p.on("crash",()=>errors.push(id+": browser crashed"));
    p.on("response",r=>{
        if(r.status()>=400)errors.push(id+": "+r.status()+" "+r.url());
        if(r.url().endsWith(".bin"))chunks.add(new URL(r.url()).pathname.split("/").pop());
    });
    p.on("console",m=>{if(m.type()==="error")errors.push(id+": "+m.text().slice(0,512))});
    const start=Date.now();
    const response=await p.goto(url.href,{waitUntil:"domcontentloaded",timeout:60000});
    check(response?.ok(),"HTTP failure: "+url.href);
    const hash=digest(await response.body());
    await p.waitForFunction(()=>window.film || document.getElementById("progress")?.hidden,null,{timeout:125000});
    const meta=await p.evaluate(()=>{
        if(!window.film)throw Error(document.getElementById("state").innerText);
        return {device:film.e.device.name,actors:film.e.actors.length,quality:film.e.quality,
            hdr:film.e.device.hdr,moduleCount:film.e.modules.length};
    });
    for (const previous of Object.values(report.inputs)) check(previous.html===hash,"Scene build changed during run.");
    report.inputs[id]={...meta,loadMs:Date.now()-start,html:hash,chunks:Array.from(chunks).sort()};
    check(meta.quality===(quality==="compact"?2:3),id+": Wrong quality selected.");
    check(chunks.size>0,id+": Hosted site loaded no chunks.");
    check(arg.software||!/SwiftShader/.test(meta.device),id+": unexpected software fallback");
    console.log(id,meta.device,meta.actors+" actors",chunks.size+" chunks",Date.now()-start+"ms to ready");
    return p;
}
async function shot(p,quality,name){
    const id=quality+"-"+name, height=2*Math.round(width*(name==="tour"?15/32:9/16)/2);
    const res=await p.evaluate(compareShot,{...steps,name,width,height,time:name==="tour"?time:0,method,png:arg.png});
    save(id,res);
    const a=res.captures, b=a.on??a.original, diff=res.delta;
    console.log(id+" · warm ms",format(b.warmMs),"drained ms/frame",format(b.medianDrainedMs),"submit ms/frame",
        format(b.medianSubmitMs),"noise",format(res.noise.meanAbs),diff?"Δ "+format(diff.meanAbs)+", changed "+format(100*diff.changed3)+"%":"");
    if(gi)expect(a.on.telemetry[4]===a.off.telemetry[4],id+": geometry changed across GI toggle");
    if(gi&&arg["strict-views"])expect(res.hdrDelta.meanAbs>res.hdrNoise.meanAbs+.000001,id+": no linear GI change.");
    if (method&&arg["strict-views"])expect(diff.meanAbs>res.noise.meanAbs+.005&&diff.changed3>res.noise.changed3,
        id+": no resolved change above temporal noise");
}
async function cards(p,quality,name) {
    const height=2*Math.round(width*(name==="tour"?15/32:9/16)/2);
    const data=await p.evaluate(checkSurfaceCache,{
        width,height,time,name,cycles:Math.max(2,steps.batches),checkpoint:steps.checkpoint,png:arg.png
    });
    const id=quality+"-"+name+"-cards";
    save(id,data);
    console.log(id,format(data.ms.before),"→",format(data.ms.after),"ms/frame",
        "Δ",format(data.delta.meanAbs),"noise",format(data.afterNoise.meanAbs),"changed",format(data.delta.changed3*100)+"%");
}
async function isolated(p,quality){
    const id=quality+"-hidden";
    const res=await p.evaluate(hiddenLight,{baseline,png:arg.png});
    save(id,res);
    const d=res.deltas;
    console.log(id,"direct peak",d.directHot.peak,d.directCold.peak,
        baseline?"":"indirect peaks "+d.hot.peak+" "+d.cold.peak+" · restored "+d.restored.peak);
    const floor=Math.max(d.directHot.peak,d.directMoved.peak,d.directCold.peak);
    expect(floor<1e-5,id+": direct spill reached the camera");
    expect(d.front.peak>.01&&d.front.fractionOver001>.005,id+": source did not illuminate the front control");
    if(!baseline){
        for(const [key,c] of [["hot",0],["cold",2]]) {
            const m=d[key];
            expect(m.max[c]>.001 && m.mean[c]>0 && m.fractionOver001>.00025,
                id+": no broad "+key+" response on visible receivers");
            expect(m.mean[c]>1.5*Math.max(...m.mean.filter((_,k)=>k!==c)),
                id+": weak colour selectivity for "+key);
        }
        const fields=["dark","hot","moved","cold","off"].map(name=>res.samples[name].field);
        expect(fields.every((f,k)=>!k || f.updates>fields[k-1].updates),id+": missing dynamic relight");
        expect(fields.every(f=>f.rasterizations===fields[0].rasterizations),id+": static geometry was revoxelized");
        expect(d.movement.peak>.0005 && d.movement.meanAbs>1e-7,id+": source movement had no effect");
        expect(d.moved.x!==null && d.moved.x>d.hot.x+.02,id+": red response did not follow source to the right");
        expect(d.restored.meanAbs<.002*Math.max(d.hot.meanAbs,d.cold.meanAbs)+1e-7,id+": stale light after turning source off");
    }
}
mkdirSync(dir,{recursive:true});
try {
    const site=await launchSite();
    const options={headless:true,args:["--ignore-gpu-blocklist","--disable-dev-shm-usage","--enable-gpu",
        ...(arg.software?["--use-angle=swiftshader","--enable-unsafe-swiftshader"]:
            ["--use-angle=vulkan","--enable-features=Vulkan","--disable-vulkan-surface"])]};
    if(process.env.CHROME_BIN)options.executablePath=process.env.CHROME_BIN;
    browser=await chromium.launch(options);
    report.browser=browser.version();
    for(const q of profiles){
        const hidden=(gi||baseline) && scene==="lower-sector" && !arg["no-isolation"];
        const days=arg.isolated?[]:shots.filter(x=>x!=="tour");
        if(hidden||days.length||arg.materials||arg.panels||arg.captures){
            const p=await open(q,"day",site);
            try {
                for(const name of ["street","bridge"])if(days.includes(name)){
                    if(arg.cards)await cards(p,q,name);
                    await shot(p,q,name);
                }
                if(hidden)await isolated(p,q);
                if(arg.materials){
                    const m=await p.evaluate(inspectSurfaces);
                    report.measurements[q+"-materials"]=m;
                    console.log(q+"-materials",JSON.stringify(m));
                    checkSurfaces(m);
                }
                if(arg.panels){
                    const r=await p.evaluate(panelDiagnostic,{quality:q==="full"?3:2,pictures:arg.png});
                    save(q+"-panels",r);
                    check(!r.issues.length,q+" panels "+r.issues.join(", "));
                    console.log(q+" panel orientation, occlusion, penumbra and cache passed");
                }
                if(arg.captures){
                    const r=await p.evaluate(checkCaptures,q==="full"?3:2);
                    report.measurements[q+"-reflections"]=r;
                    console.log(q+" reflection parallax, GGX and bounds passed",r.levels);
                }
            }finally{await p.close()}
        }
        if(!arg.isolated && shots.includes("tour")){
            const p=await open(q,"night",site);
            try{
                if(arg.cards)await cards(p,q,"tour");
                await shot(p,q,"tour");
            }finally{await p.close()}
        }
    }
    check(Object.keys(report.measurements).length,"No tests selected.");
    if(gi&&!arg.isolated&&!arg["strict-views"])for(const q of profiles){
        const views=Object.entries(report.measurements).filter(([id,r])=>id.startsWith(q+"-")&&r.delta);
        expect(views.some(([,v])=>v.hdrDelta.meanAbs>v.hdrNoise.meanAbs+.000001 &&
            v.delta.meanAbs>v.noise.meanAbs+.005&&v.delta.changed3>v.noise.changed3),
            q+": no dynamic GI effect above temporal noise in any view.");
    }
    check(!errors.length&&!failures.length,[...errors,...failures].join("\n"));
    report.passed=true;
    console.log("PASS",join(dir,"results.json"));
}catch(e){
    report.passed=false;
    report.exception=e.message;
    throw e;
}finally{
    trace();
    await browser?.close();
    server?.kill();
}
