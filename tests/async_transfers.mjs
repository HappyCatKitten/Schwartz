// Exercise a real renderer while delaying one fetched layer and delivery of GPU replies.
// No timing shims, artificial scene edits or replacement frame pixels.
import assert from "node:assert/strict";
import {createHash} from "node:crypto";
import {existsSync,mkdirSync,readFileSync,writeFileSync} from "node:fs";
import {join,resolve} from "node:path";
import {pathToFileURL} from "node:url";
import {parseArgs} from "node:util";
import {png} from "./showcase/rgba.mjs";

const {values:arg}=parseArgs({options:{
    ...Object.fromEntries(["work","sdk","before","out","backend","summary"].map(k=>[k,{type:"string"}])),
    hardware:{type:"boolean"},"check-inputs":{type:"boolean"}
}});
const hash=bytes=>createHash("sha256").update(bytes).digest("hex");
// Compare independent draw timestamps, so cadence is available even for a
// baseline SDK that predates frame_interval_ms. Never merge calibration frames.
function summarize(directory){
    const read=name=>JSON.parse(readFileSync(join(directory,name+".json")));
    const {browser,hardware,builds,width,height,inputs}=read("inputs");
    const result={browser,hardware,builds,width,height,inputDigest:hash(JSON.stringify(inputs)),runs:{}};
    for(const backend of ["webgpu","webgl2"]){
        if(!existsSync(join(directory,backend+"-comparison.json")))continue;
        const comparison=read(backend+"-comparison");
        const records=result.runs[backend]={comparison};
        for(const version of ["before","after"]){
            const name=backend+"-"+version;
            const {device,starts,elapsed,blocked,feedback,recovery,stats,profile,calibration,rgba}=read(name);
            const intervals=starts.slice(1).map((t,i)=>Math.round((t-starts[i])*1000)/1000);
            assert.equal(starts.length,profile.frames);
            assert(intervals.every(dt=>dt>=0));
            const sorted=intervals.slice().sort((a,b)=>a-b);
            const counts={};
            for(const row of profile.samples)counts[row.gpu_state]=(counts[row.gpu_state]??0)+1;
            const {frames,progress,held}=blocked;
            records[version]={device,frames:starts.length,capture_ms:elapsed,
                held:{frames,progress,maps:held,feedbackDropped:blocked.feedback.dropped},
                intervals_ms:intervals,p95_ms:sorted[Math.ceil(.95*sorted.length)-1],max_ms:sorted.at(-1),
                peak_frame:intervals.indexOf(sorted.at(-1))+2,gpuStates:counts,
                sdkSpikes:profile.spikes,gpuAvailability:profile.gpu.availability,
                feedbackReceived:feedback.received,afterRecovery:recovery?.received,
                workerImages:stats.workerImages,surfaceCopies:stats.surfaceCopies,surfaceBytes:stats.surfaceBytes,
                maxSurfaceBurst:stats.maxSurfaceBurst,maxSurfaceCopies:stats.maxSurfaceCopies,rgba,
                separateCalibration:calibration&&{checks:calibration.budget.checks,spikes:calibration.spikes}};
        }
        assert.equal(records.before.device,records.after.device);
        assert(records.after.held.progress>records.before.held.progress,"No overlap gain");
        for(const camera of Object.keys(comparison)){
            const image=version=>readFileSync(join(directory,backend+"-"+version+"-"+camera+".png"));
            assert(image("before").equals(image("after")),"PNG mismatch in "+camera);
            assert.equal(records.before.rgba[camera],records.after.rgba[camera]);
        }
    }
    assert(Object.keys(result.runs).length,"No completed comparisons");
    return result;
}
if(arg.summary){
    console.log(JSON.stringify(summarize(resolve(arg.summary)),null,2));
    process.exit(0);
}
const work=resolve(arg.work??"");
const backends=arg.backend?[arg.backend]:["webgpu","webgl2"];
assert(backends.every(name=>["webgpu","webgl2"].includes(name)));
assert(arg.work&&arg.sdk&&arg.before,"Use --work DIR --before ORIGINAL.mjs --sdk CANDIDATE.mjs");
const files=new Map([
    ["/reader.mjs",resolve("tests/webgpu_web.mjs")],
    ["/highline.scw",resolve("games/highline/mini.scw")],
    ...["stage.scw","pack.json","meta.json"].map(file=>["/"+file,join(work,"cooked",file)])
]);
const pack=JSON.parse(readFileSync(files.get("/pack.json")));
const layers=[...pack.layers.flatMap(({a,b,c})=>[a,b,c]),...pack.images,...pack.lightmaps];
for(const file of layers){
    assert(/^(?:materials|bake)\/[A-Za-z0-9._-]+\.webp$/.test(file),"Unexpected Lower Sector file "+file);
    files.set("/input/"+file,join(work,file.replace(/^materials\//,"materials/compact/")));
}
const sdk={before:resolve(arg.before),after:resolve(arg.sdk)};
for(const file of [...files.values(),...Object.values(sdk)])assert(existsSync(file),"Missing "+file);
const inputs=Object.fromEntries([...files].map(([name,path])=>[name,hash(readFileSync(path))]));
const builds=Object.fromEntries(Object.entries(sdk).map(([name,path])=>[name,hash(readFileSync(path))]));
assert.notEqual(builds.before,builds.after,"Identical builds");
assert(layers.length>4&&pack.layers.length>1);
console.log(layers.length+" surface inputs",builds);
if(arg["check-inputs"])process.exit(0);

async function record({backend,after,hardware,width,height,total}){
    const check=(ok,message)=>{if(!ok)throw new Error(message)};
    const tick=()=>new Promise(resolve=>requestAnimationFrame(resolve));
    const gate=()=>{let open;const wait=new Promise(resolve=>{open=resolve});return {open,wait}};
    async function bytes(name){
        const r=await fetch(name);
        check(r.ok,"Missing "+name);
        return new Uint8Array(await r.arrayBuffer());
    }
    const {createEngine}=await import("/engine.mjs");
    const {readFrame}=await import("/reader.mjs");
    const canvas=Object.assign(document.createElement("canvas"),{width,height});
    document.body.append(canvas);
    const e=await createEngine(canvas,0,{backend}), d=e.device;
    const asset=gate(), maps=gate(), held={feedback:0,timers:0};
    const errors=[];
    const frame=async()=>{const image=await readFrame(e);return image.toBase64()};
    let raw,waiting=true;
    try{
        check(e.backend===backend,"Unexpected backend "+e.backend);
        check(!hardware||!(/swiftshader|llvmpipe|software/i.test(d.name)||d.gpu?.adapterInfo?.isFallbackAdapter),
            "Expected hardware, got "+d.name);
        d.gpu?.addEventListener("uncapturederror",event=>errors.push(event.error.message));
        const [highline,sector,pack,meta]=await Promise.all([
            bytes("/highline.scw"),bytes("/stage.scw"),
            fetch("/pack.json").then(r=>r.json()),fetch("/meta.json").then(r=>r.json())
        ]);
        e.loadLevel(highline);
        e.quality=1;e.taa=false;e.setShadowPages(true);
        // Keep the sun above the horizon so the shadow planner has a valid history.
        Object.assign(e.settings,{2:180,3:55,4:6,7:0,11:0,38:0});e.updateSettings();
        for(let i=0;i<4;i++){await tick();e.draw(0)}
        if(d.gpu){
            raw=GPUBuffer.prototype.mapAsync;
            GPUBuffer.prototype.mapAsync=function(...args){
                const result=raw.apply(this,args);
                if(!waiting)return result;
                if(this.label==="receiver readback")held.feedback++;
                else if(this.label.startsWith("Frame timestamp readback "))held.timers++;
                else return result;
                // Submit a real map as usual, withhold delivery to the consumer.
                return result.then(()=>maps.wait);
            };
        }
        e.setShadowFeedback(true);
        e.startProfile({capacity:2048,budget:after?
            {frame_interval_ms_max:45,cpu_ms_max:45,gpu_ms_max:45}:{}});
        let reached=false,progress=0,finished=false,failure,frames=0;
        const yaw=e.camera[3],started=performance.now(),starts=[];
        const read=async file=>{
            const data=await bytes("/input/"+file);
            if(file===pack.layers[0].a){reached=true;await asset.wait}
            return data;
        };
        const jobs=e.mountSurfaces(pack,read,(n,m)=>{
            check(m===total&&n>progress&&n<=total,"Progress out of order");progress=n;
        }).then(()=>finished=true,error=>{failure=error});
        const draw=async()=>{
            if(failure)throw failure;
            check(frames<2048&&performance.now()-started<120000,"Surface load stalled");
            await tick();
            starts.push(performance.now()-started);
            e.camera[3]=yaw+Math.sin(++frames*.1)*.025;
            e.draw(0);
        };
        do{await draw()}while(frames<16||!reached||after&&!progress);
        const blocked={frames,progress,ms:performance.now()-started,held:{...held},
            feedback:e.lightingStats().shadowFeedback,gpu:e.profileReport().gpu,jobs:e.jobStats()};
        check(!finished&&reached&&progress<total,"Delayed asset was bypassed");
        if(d.gpu){
            check(held.feedback===3&&blocked.feedback.pending===3&&blocked.feedback.dropped>0,
                "Shadow feedback failed to saturate its bounded ring: "+JSON.stringify(blocked));
            if(blocked.gpu.enabled){
                check(held.timers===8&&blocked.gpu.pending===8,"Timestamp ring did not saturate");
                if(after)check(blocked.gpu.states.busy>0,"Saturated timestamps unlabelled");
            }
        }
        // Keep validation readback out of the measured frame loop.
        waiting=false;maps.open();asset.open();
        while(!finished||frames<blocked.frames+8)await draw();
        await jobs;
        const elapsed=performance.now()-started;
        for(let i=0;i<120&&e.profileReport().gpu.pending;i++)await tick();
        const profile=e.stopProfile(),stats=e.jobStats(),feedback=e.lightingStats().shadowFeedback;
        check(progress===total&&!stats.running&&!stats.queued&&!stats.bytes,"Pending loader work");
        check(profile.frames===frames&&!feedback.errors,"Incomplete capture or feedback fault");
        check(!profile.gpu.pending,"GPU timer replies did not drain");
        let recovery;
        if(d.gpu){
            // Delayed packets older than six draws are intentionally rejected. Verify
            // queue turnover in the recording, then independently pin latency to one
            // draw to check acceptance without contaminating measured frame cadence.
            check(feedback.submitted>held.feedback,"Readback slots not reused: "+JSON.stringify(feedback));
            for(let i=0;i<3;i++){
                await Promise.all(d.shadowFeedback.slots.map(slot=>slot.pending));e.draw(0);
            }
            recovery=e.lightingStats().shadowFeedback;
            check(!recovery.errors&&recovery.received>feedback.received,
                "Fresh feedback not accepted: "+JSON.stringify({feedback,recovery,pages:e.lightingStats().shadowPages}));
        }
        if(after){
            check(stats.workerImages===total&&!stats.fallbackImages,"Worker decode unavailable: "+JSON.stringify(stats));
            check(stats.surfaceCopies>total&&stats.maxSurfaceBurst<=4194304&&stats.maxSurfaceCopies<=2&&
                stats.surfaceYields>0,"Invalid copy budget: "+JSON.stringify(stats));
            check(profile.metrics.frame_interval_ms.count===frames-1,"Missing frame intervals");
            check(profile.samples.every(r=>r.gpu_state==="ready"?r.gpu_ms>0:r.gpu_ms===null),
                "Unavailable timestamp counted as a real measurement");
            check(profile.samples.some(r=>r.surface_copies>0&&r.surface_copies<stats.surfaceCopies),
                "No animation between surface copies");
        }
        e.setShadowFeedback(false);e.setShadowPages(false);
        let calibration;
        if(after){
            // Deliberate gap tests the alarm in a distinct profile. Never mix with timings above.
            e.startProfile({gpu:false,budget:{frame_interval_ms_max:35,gpu_ms_max:7}});
            e.draw(0);await new Promise(resolve=>setTimeout(resolve,70));e.draw(0);
            calibration=e.stopProfile();
            check(calibration.spikes.frame_interval_ms.join(",")==="2"&&
                calibration.budget.checks.frame_interval_ms_max.status==="fail"&&
                calibration.budget.checks.gpu_ms_max.status==="unavailable"&&
                calibration.gpu.availability==="unavailable","Spike detection or unavailable timing failed");
        }
        e.loadLevel(sector);e.quality=2;e.taa=false;
        e.setIllumination({sky:meta.skyTint,sun:meta.solarTint});
        const images={};
        for(const [i,name] of ["Street","Bridge"].entries()){
            e.camera=meta.cameras[i].slice();e.reset=true;e.api.rewind_effects?.();
            for(let n=0;n<4;n++){await tick();e.draw(0)}
            images[name]=await frame();
        }
        check(!d.error&&!errors.length&&!d.gl?.getError(),d.error?.message||errors[0]||"GL error");
        return {device:d.name,elapsed,starts,blocked,feedback,recovery,stats,profile,calibration,images};
    }finally{
        asset.open();maps.open();
        if(raw)GPUBuffer.prototype.mapAsync=raw;
        e.dispose();
    }
}

assert(arg.out,"Choose a new --out capture directory");
const out=resolve(arg.out);
mkdirSync(out);
const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,args:[
    "--ignore-gpu-blocklist","--enable-gpu","--use-angle=vulkan","--disable-vulkan-surface",
    "--enable-features=Vulkan","--enable-unsafe-webgpu",...(arg.hardware?
    ["--use-vulkan=native"]:["--use-vulkan=swiftshader","--enable-unsafe-swiftshader","--use-webgpu-adapter=swiftshader"])
]});
const width=960,height=540;
const save=(name,data)=>writeFileSync(join(out,name+".json"),JSON.stringify(data,null,2)+"\n");
try{
    save("inputs",{browser:browser.version(),hardware:!!arg.hardware,builds,width,height,inputs});
    for(const backend of backends){
        const baseline={},comparison={};
        for(const [version,path] of Object.entries(sdk)){
            const page=await browser.newPage({viewport:{width,height}});
            const errors=[];
            page.on("pageerror",error=>errors.push(error.message));
            page.on("console",message=>{if(message.type()==="error")console.error(message.text())});
            files.set("/engine.mjs",path);
            await page.route("http://localhost/**",route=>{
                const name=new URL(route.request().url()).pathname;
                if(name==="/")return route.fulfill({contentType:"text/html",body:"<!doctype html><body>"});
                if(!files.has(name))return route.fulfill({status:404,body:"Unknown asset"});
                return route.fulfill({path:files.get(name),contentType:name.endsWith(".mjs")?
                    "text/javascript":"application/octet-stream"});
            });
            await page.goto("http://localhost/");
            const result=await page.evaluate(record,{backend,after:version==="after",
                hardware:!!arg.hardware,width,height,total:layers.length});
            assert.deepEqual(errors,[]);
            await page.close();
            const images=result.images;delete result.images;
            const key=backend+"-"+version;
            result.rgba={};
            for(const [name,data] of Object.entries(images)){
                const pixels=Buffer.from(data,"base64");
                writeFileSync(join(out,key+"-"+name+".png"),png(pixels,width,height));
                result.rgba[name]=hash(pixels);
                if(version==="before")baseline[name]=pixels;
                else{
                    let channels=0,max=0;
                    for(let i=0;i<pixels.length;i++){
                        const delta=Math.abs(baseline[name][i]-pixels[i]);
                        if(delta)channels++;
                        max=Math.max(max,delta);
                    }
                    comparison[name]={channels,max};
                }
            }
            save(key,result);
            console.log(key,result.device,"held frame",result.blocked.frames,"completed",result.blocked.progress,
                "of",layers.length,"while delayed",result.blocked.held,result.profile.gpu,result.stats);
        }
        save(backend+"-comparison",comparison);
        console.log(backend,comparison);
        for(const {channels} of Object.values(comparison))assert.equal(channels,0,"Post-load pixels diverged");
    }
    save("summary",summarize(out));
}finally{await browser.close()}
