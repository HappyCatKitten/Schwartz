// End-to-end virtual shadow receiver feedback. The engine submits nonblocking
// readbacks. Only this test waits, to pin the observation age to one frame.
//   node tests/shadow_feedback.mjs [--hardware] [--timings] [path/to/shadows.mjs]
import {execFileSync} from "node:child_process";
import {mkdtempSync,rmSync} from "node:fs";
import {tmpdir} from "node:os";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";

const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const hardware=process.argv.includes("--hardware");
const timings=process.argv.includes("--timings");
const supplied=process.argv.slice(2).find(arg=>!arg.startsWith("--"));
const root=fileURLToPath(new URL("../",import.meta.url));

async function feedbackTest({hardware,timings}){
    const {createEngine}=await import("/sdk.mjs");
    const check=(ok,message)=>{if(!ok)throw new Error(message)};
    const width=512,height=288;
    const canvas=()=>Object.assign(document.createElement("canvas"),{width,height});
    const options={backend:"webgpu"};
    const fallback=await createEngine(canvas(),0,{backend:"webgl2"});
    try{
        fallback.setShadowFeedback(true);
        fallback.draw(0);
        const s=fallback.lightingStats().shadowFeedback;
        check(!s.supported&&!s.enabled&&!s.bytes&&!s.submitted,"WebGL should keep prediction only");
    }finally{fallback.dispose()}
    const e=await createEngine(canvas(),0,options);
    const h=e.device,gpu=h.gpu,pipe=h.shadowFeedback,errors=[];
    const stats=()=>e.lightingStats().shadowFeedback;
    try{
        check(!hardware||!(/swiftshader|llvmpipe/i.test(h.name)||gpu.adapterInfo?.isFallbackAdapter),
            "Requested hardware, got "+h.name);
        gpu.addEventListener("uncapturederror",event=>errors.push(event.error.message));
        const healthy=()=>check(!errors.length&&!h.error&&!stats().errors,
            h.error?.message||errors[0]||"GPU feedback error");
        check(stats().supported&&!stats().bytes&&!stats().enabled,"Feedback must start disabled");
        e.quality=1;e.taa=false;e.setRenderScale?.(100);
        e.setRadiance?.(false);
        Object.assign(e.settings,{2:180,3:55,4:6,7:0,11:0,38:0});
        e.updateSettings();
        e.actors=[];
        function box(x,y,z,w,height,d){
            const row=e.createActor(0,[x,y,z]);
            row.splice(9,3,w,height,d);
            row[19]=row[23]=row[25]=0;
            e.addActor(row);
            return row;
        }
        // Thin overhead louvers project horizontal shadow bands onto a flat
        // receiver 24 m in front of the camera. Most of the near field is air.
        box(0,26,-.1,54,28,.2);
        for(let i=0;i<9;i++)box(0,26+i*.25,1.95,48,.065,.027);
        e.updateActors();
        const home=[0,26,24,0,0,41];
        e.camera=home.slice();
        e.draw(0);
        check(!stats().submitted,"Drawing with feedback off dispatched work");
        const wait=async()=>{
            await Promise.all(pipe.slots.map(slot=>slot.pending));
            healthy();
        };
        // The coverage comparison below measures a frozen predictor by
        // observing the same GPU counters while withholding planner input.
        const frame=async()=>{
            e.draw(0);
            await wait();
            const p=e.lightingStats().shadowPages;
            check(p.drawn<=e.quality+1&&p.resident<=64&&p.requested<=52,"Page budget exceeded");
            const data=pipe.ready?.data;
            check(data?.length===512,"Missing receiver packet");
            let samples=0,misses=0,weighted=0,cells=0;
            for(let i=0;i<data.length;i+=2){
                const n=data[i],w=data[i+1];
                check(!w||(n<=w&&w<=n*256),"Out of range page blend");
                samples+=n;
                cells+=n>0;
                if(w)weighted+=w-n;
                else misses+=n;
            }
            return {samples,cells,misses,coverage:weighted/(255*Math.max(1,samples)),drawn:p.drawn};
        };
        // Independently inspect the actual lighting pass, before grade or
        // temporal filtering. Width is a multiple of the WebGPU row pitch.
        async function pixels(){
            const texture=h.textures[11].tex;
            check(texture.width===width&&texture.height===height,"Unexpected HDR target size");
            const bytesPerRow=width*8;
            const buffer=gpu.createBuffer({size:bytesPerRow*height,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
            try{
                const encoder=gpu.createCommandEncoder();
                encoder.copyTextureToBuffer({texture},{buffer,bytesPerRow},[width,height]);
                gpu.queue.submit([encoder.finish()]);
                await buffer.mapAsync(GPUMapMode.READ);
                healthy();
                return new Float16Array(buffer.getMappedRange()).slice();
            }finally{buffer.destroy()}
        }
        const report={device:h.name};
        async function measure(assist){
            // Reset the physical atlas and capture queue before each run.
            e.setShadowPages(false);
            e.setShadowFeedback(true);
            check(!stats().bytes,"Feedback allocated despite disabled pages");
            e.setShadowPages(true);
            check(stats().bytes===8192,"Expected a 2 KiB histogram and three read slots");
            if(assist)delete pipe.apply;
            else pipe.apply=()=>{pipe.ready=null};
            e.debug=6;
            e.camera=home.slice();
            const cold=await frame();
            check(!stats().active,"First frame consumed stale data");
            let settled;
            for(let i=0;i<23;i++)settled=await frame();
            check(settled.drawn===0&&settled.samples===width*height,"Unstable wall coverage "+JSON.stringify(settled));
            const s=stats();
            if(assist)check(s.active&&s.age===1&&s.samples===settled.samples&&s.missing===settled.misses&&
                s.observed===settled.cells&&Math.abs(s.coverage-settled.coverage)<1e-5,
                "Planner/readback mismatch "+JSON.stringify({s,settled}));
            const shades=await pixels();
            // The wall below the louvers contains nine narrow shadows. Measure
            // the average change from one row to the next within this strip.
            let variation=0,total=0;
            for(let y=height/2+6;y<height/2+84;y++)for(let x=8;x<width-8;x++){
                const i=4*(y*width+x);
                variation+=Math.abs(shades[i]-shades[i-4*width]);
                total++;
            }
            e.debug=8;
            await frame();
            const colors=await pixels();
            let fine=0;
            for(let i=0;i<colors.length;i+=4)fine+=colors[i+1]>colors[i];
            const motion={coverage:0,misses:0,drawn:0};
            const steps=24;
            for(let t=1;t<=steps;t++){
                e.camera[0]=t*.25;
                const current=await frame();
                check(stats().active===assist&&current.samples===width*height,"Moving receiver lost");
                motion.coverage+=current.coverage/steps;
                motion.misses+=current.misses/steps;
                motion.drawn+=current.drawn/steps;
            }
            return {cold,settled,fine:fine/(width*height),change:variation/total,motion};
        }
        const a=report.predicted=await measure(false);
        const b=report.assisted=await measure(true);
        const label=JSON.stringify(report);
        check(b.settled.coverage>a.settled.coverage+.40&&b.motion.coverage>a.motion.coverage+.40,
            "Visible receiver coverage did not improve "+label);
        check(b.settled.misses<a.settled.misses*.5&&b.motion.misses<a.motion.misses*.5,
            "Too many uncovered samples "+label);
        check(b.fine>a.fine+.4&&b.change>a.change*1.35,"Expected visibly finer louver shadows "+label);

        // Optional isolated dispatch cost. A batch amortizes coarse browser
        // timestamp quantization. No copy, map or CPU work is inside these
        // timestamp pairs. These are warm-cache timings, not total frame time.
        if(timings&&gpu.features.has("timestamp-query")){
            const count=9,repeats=16,bytes=16*count;
            const querySet=gpu.createQuerySet({type:"timestamp",count:2*count});
            const resolve=gpu.createBuffer({size:bytes,usage:GPUBufferUsage.QUERY_RESOLVE|GPUBufferUsage.COPY_SRC});
            const read=gpu.createBuffer({size:bytes,usage:GPUBufferUsage.MAP_READ|GPUBufferUsage.COPY_DST});
            try{
                const encoder=gpu.createCommandEncoder();
                for(let i=0;i<count;i++){
                    encoder.clearBuffer(pipe.storage);
                    const pass=encoder.beginComputePass({timestampWrites:{querySet,
                        beginningOfPassWriteIndex:i*2,endOfPassWriteIndex:i*2+1}});
                    pass.setPipeline(h.pipelines.shadowReceivers);
                    pass.setBindGroup(0,h.group("shadowReceivers"));
                    for(let r=0;r<repeats;r++)pass.dispatchWorkgroups(width/8,height/8);
                    pass.end();
                }
                encoder.resolveQuerySet(querySet,0,count*2,resolve,0);
                encoder.copyBufferToBuffer(resolve,0,read,0,bytes);
                gpu.queue.submit([encoder.finish()]);
                await read.mapAsync(GPUMapMode.READ);
                healthy();
                const stamps=new BigUint64Array(read.getMappedRange());
                const times=Array.from({length:count},(_,i)=>Number(stamps[i*2+1]-stamps[i*2])/(1e6*repeats));
                report.dispatchMs=times.sort((a,b)=>a-b)[count>>1];
            }finally{read.destroy();resolve.destroy();querySet.destroy()}
        }else if(timings)report.dispatchMs=null;

        // A cut must reject previous observations even if first submitted
        // during the cut. The next valid measurement restarts selection.
        e.camera[0]=-5;
        await frame();
        check(!stats().active&&!stats().age,"Camera jump retained an earlier frustum");
        await frame();
        check(stats().active,"Failed to recover after a cut");
        e.settings[2]=157;e.updateSettings();
        await frame();
        check(!stats().active&&!stats().age,"Sun move retained old light-space demand");
        await frame();
        check(stats().active,"Failed to recover after a sun move");
        e.settings[2]=180;e.updateSettings();
        e.quality=2;
        e.camera=home.slice();
        await frame();
        check(!stats().active,"Reallocated atlas used old measurements");
        await frame();
        check(stats().active,"Missing measurement for new atlas");

        // A non-multiple of eight and of the 512-sample stride. Every depth
        // location intersects the wall. Include the last partial row and column.
        e.canvas.width=1034;
        e.canvas.height=584;
        const resized=await frame();
        const {width:w,height:y}=e.lightingStats();
        const stride=Math.ceil(Math.max(w,y)/512);
        const limit=Math.ceil(w/stride)*Math.ceil(y/stride);
        check(!stats().active&&resized.samples===limit&&limit<=512*512,
            "Incorrect resized sample count "+JSON.stringify({w,y,limit,resized}));
        await frame();
        check(stats().active&&stats().samples===limit,"Failed to accept resized packet");
        report.resized={width:w,height:y,stride,samples:limit};
        e.canvas.width=width;e.canvas.height=height;
        e.camera=[0,80,0,0,1.1,50];
        await frame();
        const empty=await frame();
        const sky=report.sky=stats();
        check(!empty.samples&&!empty.cells&&!sky.active&&!sky.samples&&!sky.coverage&&sky.age===1,
            "Empty sky supplied fake demand");
        check(e.lightingStats().shadowPages.requested>0,"No fallback to frustum planner");

        // One synchronous burst occupies all three slots. None of the
        // promises can resolve until this task yields. Draw must never wait,
        // queue more copies or promote a packet older than the history ring.
        e.camera=home.slice();
        await frame();
        await frame();
        check(stats().active,"No measurement before burst");
        const start=stats();
        for(let i=0;i<11;i++)e.draw(0);
        const burst=stats();
        check(burst.pending===3&&burst.submitted-start.submitted===3&&burst.dropped-start.dropped===8,
            "Unbounded or blocked readback "+JSON.stringify(burst));
        check(!burst.active&&!burst.age,"Old observation outlived its frame window");
        await wait();
        await frame();
        check(stats().rejected===burst.rejected+1&&!stats().active,"Stale result reached planner");
        await frame();
        check(stats().active&&stats().age===1,"Readback failed to restart");
        report.burst={inFlight:burst.pending,skipped:burst.dropped-start.dropped,rejected:stats().rejected-burst.rejected};

        // Cancelling in-flight reads must release every slot. No result may
        // leak between distinct enable cycles or outlive the device.
        e.draw(0);
        const pending=pipe.slots.map(slot=>slot.pending);
        e.setShadowFeedback(false);
        check(!stats().enabled&&!stats().active&&!stats().bytes&&!stats().pending,"Feedback did not stop");
        const submitted=stats().submitted;
        e.draw(0);
        check(stats().submitted===submitted,"Disabling feedback still dispatched work");
        e.setShadowFeedback(true);
        await Promise.all(pending);
        await frame();
        check(!stats().active&&stats().age===0,"Old result leaked into fresh readback slots");
        await frame();
        check(stats().active,"Re-enabling feedback failed");
        e.setShadowPages(false);
        e.draw(0);
        check(!stats().active&&!stats().bytes&&!stats().pending,"Disabling pages retained feedback");
        await gpu.queue.onSubmittedWorkDone();
        healthy();
        e.setShadowPages(true);
        e.draw(0);
        const final=pipe.slots.map(slot=>slot.pending);
        e.dispose();
        await Promise.all(final);
        check(!pipe.stats().bytes&&!pipe.stats().pending&&!pipe.stats().errors&&!errors.length,
            "Receiver buffers survived disposal");
        return report;
    }finally{if(!e.disposed)e.dispose()}
}
async function main(dir){
    const file=supplied?resolve(supplied):join(dir,"feedback.mjs");
    if(!supplied)execFileSync(PYTHON||"python3",["build.py","--modules",timings?"shadow_feedback,profiling":"shadow_feedback",
        "--sdk-only","--compact","--sdk",file],{cwd:root,stdio:"inherit"});
    const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
        args:["--enable-gpu","--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-features=Vulkan",
            ...(hardware?["--use-angle=vulkan","--use-vulkan=native"]:
                ["--use-angle=swiftshader","--use-vulkan=swiftshader","--enable-unsafe-swiftshader"])]});
    try{
        const page=await browser.newPage();
        await page.route("http://127.0.0.1/**",route=>{
            const path=new URL(route.request().url()).pathname;
            if(path==="/")return route.fulfill({contentType:"text/html",body:"<html/>"});
            if(path==="/sdk.mjs")return route.fulfill({contentType:"text/javascript",path:file});
            return route.abort();
        });
        await page.goto("http://127.0.0.1/");
        console.log(JSON.stringify(await page.evaluate(feedbackTest,{hardware,timings})));
    }finally{await browser.close()}
}
const directory=mkdtempSync(join(tmpdir(),"schwartz-feedback-"));
try{await main(directory)}finally{rmSync(directory,{recursive:true,force:true})}
