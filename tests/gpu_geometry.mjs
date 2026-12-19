// Real browser tests for two Windward SDKs built from the same manifest.
// Pass the embedded SDK first and its HTTP range version second.
import {testGpuGeometryOracle} from "./gpu_geometry_oracle.mjs";
const check=(value,message)=>{if(!value)throw new Error(message);};
const width=1024,height=576;
const wait=()=>new Promise(resolve=>requestAnimationFrame(resolve));
async function start(sdk,backend="webgpu"){
    const canvas=document.createElement("canvas");
    canvas.width=width;canvas.height=height;
    const engine=await sdk.createEngine(canvas,0,{backend});
    engine.quality=2;
    engine.taa=false;
    engine.setGeometryBudget({pages:384,errorPx:1.75,uploads:16});
    return engine;
}

function checkFrame(e){
    const c=e.geometryStats(),g=e.gpuGeometryStats();
    check(!c.faults&&!c.lastError,"Geometry archive error");
    check(c.resident<=c.budget.pages&&c.gpuBytes<=c.budget.bytes,"Cache exceeded admission budget");
    check(!e.device.error,e.device.error?.message);
    if(e.backend==="webgpu"){
        check(e.device.calls===e.stats[0]&&e.device.triangles===e.stats[1],"Host counter mismatch");
        if(g.active){
            check(c.calls===g.indirectCalls&&c.triangles===g.triangleLimit,"Indirect counters");
            check(g.candidates<=8192&&g.workspaceBytes<=2*1024*1024,"GPU workspace grew beyond cap");
        }
    }
    return c;
}
async function settle(e){
    const start=performance.now();
    let stable=0;
    while(stable<3){
        check(performance.now()-start<60000,"Timed out waiting for the cache");
        e.draw(0);
        const info=checkFrame(e);
        stable=info.pending||info.requested||info.fallbacks?0:stable+1;
        await wait();
    }
}

function inspect(r){
    check(r&&r.active&&r.commands.length===r.indirectCalls,"No indirect submission");
    check(r.nodes.length===r.candidates,"Missing candidate records");
    let at=0,triangles=0,selected=0,coarsened=0;
    for(const cmd of r.commands){
        check(cmd.first===at&&cmd.count<=cmd.capacity&&cmd.capacity<=32,"Invalid batch span");
        check(!cmd.firstIndex&&!cmd.firstInstance&&!cmd.baseVertex&&cmd.indices>0,"Invalid indirect arguments");
        let bits=cmd.mask,n=0;
        while(bits){bits&=bits-1;n++;}
        check(n===cmd.count,"Compaction mask disagrees with instance count");
        triangles+=cmd.indices/3*cmd.count;
        at+=cmd.capacity;
    }
    for(const node of r.nodes){
        let members=Number(node.selected),eligible=node.visible&&!node.split;
        let cur=node;
        while(cur.parent>=0){
            const parent=r.nodes[cur.parent];
            check(parent&&parent.depth+1===cur.depth&&!parent.terminal,"Broken parent link");
            check(parent.object===node.object&&parent.generation===node.generation&&parent.slot===node.slot,
                "Cut crossed a placement or mount boundary");
            members+=Number(parent.selected);
            eligible&&=parent.split;
            cur=parent;
        }
        check(cur.depth===0&&cur.page===0,"Chain has no resident root");
        check(node.selected===eligible&&members<=1,"Parent and descendant selected together");
        if(node.terminal&&node.visible)check(members===1,"Uncovered visible leaf");
        if(node.selected){selected++;if(!node.terminal)coarsened++;}
    }
    check(at===r.nodes.length&&selected===r.pages,"Unexpected page count");
    check(triangles===r.triangles&&triangles<=r.triangleLimit,"Triangle budget overrun");
    const {nodes,commands,...summary}=r;
    return {...summary,coarsened};
}

// Copy immediately after draw, before the browser presents the canvas.
async function image(e){
    e.api.rewind_effects();
    e.draw(0);checkFrame(e);
    const {gpu,context}=e.device;
    const tex=context.getCurrentTexture();
    const stride=Math.ceil(width/64)*256;
    const target=gpu.createBuffer({size:height*stride,usage:GPUBufferUsage.MAP_READ|GPUBufferUsage.COPY_DST});
    try{
        const encoder=gpu.createCommandEncoder();
        encoder.copyTextureToBuffer({texture:tex},{buffer:target,bytesPerRow:stride},[width,height]);
        gpu.queue.submit([encoder.finish()]);
        await target.mapAsync(GPUMapMode.READ);
        const pixels=new Uint8Array(target.getMappedRange()).slice();
        let lo=255,hi=0;
        for(let i=0;i<pixels.length;i+=4){lo=Math.min(lo,pixels[i]);hi=Math.max(hi,pixels[i]);}
        check(hi-lo>30,"Empty color attachment");
        return pixels;
    }finally{target.destroy();}
}
function compare(a,b){
    check(a.length===b.length,"Different capture sizes");
    let sum=0,maximum=0,changed=0;
    for(let i=0;i<a.length;i+=4){
        let largest=0;
        for(let k=0;k<4;k++){
            const delta=Math.abs(a[i+k]-b[i+k]);
            largest=Math.max(largest,delta);sum+=delta;
        }
        maximum=Math.max(maximum,largest);
        if(largest)changed++;
    }
    return {mean:sum/a.length,maximum,changed};
}
function camera(eye,target,fov){
    const [x,y,z]=target.map((n,k)=>n-eye[k]);
    return [...eye,Math.atan2(x,-z),Math.atan2(y,Math.hypot(x,z)),fov];
}

async function scene(sdk,adversarial){
    const e=await start(sdk);
    const d=e.device;
    const info={device:d.name};
    try{
        e.draw(0);
        const initial=inspect(await e.readGpuGeometry());
        check(initial.pages>0&&initial.candidates===initial.views,"Missing first-frame roots");
        await settle(e);
        const pixels=await image(e);
        info.settled=inspect(await e.readGpuGeometry());
        info.cache=e.geometryStats();
        check(info.cache.resident>2&&info.cache.sourceTriangles>1000000,"No streamed detail");
        check(!info.settled.rejected&&info.settled.triangles>initial.triangles,"No refinement");
        if(adversarial)info.oracle=await testGpuGeometryOracle(d);

        e.setGpuGeometry(false);
        await settle(e);
        const direct=await image(e);
        check(!e.gpuGeometryStats().active&&await e.readGpuGeometry()===null,"Stale GPU report");
        info.directDifference=compare(pixels,direct);
        check(info.directDifference.mean<.15,"Indirect image diverged from direct reference");

        e.setGpuGeometry(true);
        e.setGeometryBudget({errorPx:12});
        await settle(e);
        info.reduced=inspect(await e.readGpuGeometry());
        check(info.reduced.coarsened>0&&info.reduced.triangles<info.reduced.triangleLimit,
            "The GPU never chose a coarser resident alternative");
        check(info.reduced.triangles<info.settled.triangles,"Larger tolerance did not reduce work");

        const pose=e.camera.slice();
        const views=[pose,camera([-17,8,11],[-11,6,0],54),camera([53,11,26],[8,9.3,1],44),
            camera([17,21,16],[2,16,-1],50),camera([-28,6.2,41],[5,10,0],41)];
        e.setGeometryBudget({pages:32,uploads:2,errorPx:.25});
        e.setGeometryMode(true,false,true);
        let fallbacks=0,culled=0;
        for(let i=0;i<24;i++){
            e.camera=views[Math.floor(i/3)%views.length].slice();
            e.camera[3]+=(i%3)*.035;
            e.draw(0);
            fallbacks+=checkFrame(e).fallbacks;
            const report=inspect(await e.readGpuGeometry());
            check(report.pages>0,"Empty page list after a camera cut");
            culled+=report.culled;
            await wait();
        }
        check(fallbacks>0&&culled>0,"Camera cuts did not exercise misses and clipping");
        info.motion={frames:24,fallbacks,culled};

        e.camera=pose;e.reset=true;
        e.setGeometryBudget({pages:2});
        e.setGeometryMode(true,false,true);
        await settle(e);
        const coarse=await image(e);
        info.coarse=inspect(await e.readGpuGeometry());
        check(e.geometryStats().resident===2&&info.coarse.triangles<info.settled.triangles,"Missing pinned roots");
        check(compare(coarse,pixels).changed>0,"Coarse and refined captures unexpectedly identical");
        e.setGpuGeometry(false);
        check(!compare(coarse,await image(e)).changed,"Root coverage differs from direct draw");
        e.setGpuGeometry(true);
        e.setGeometryMode(true,true,false);
        const colors=await image(e);
        e.setGpuGeometry(false);
        check(compare(colors,await image(e)).mean<.005,"Debug cluster colors diverged");

        if(adversarial){
            // Deliberately decline a staging attempt before command recording.
            // Rust must keep every draw and report the direct counts.
            e.setGeometryMode(true,false,false);
            e.setGpuGeometry(true);
            const jobs=d.geometryJobs,original=jobs.reserve;
            jobs.reserve=()=>{throw new RangeError("test allocation refusal");};
            try{
                const fallback=await image(e);
                check(!e.gpuGeometryStats().active&&e.gpuGeometryStats().rejected===1,
                    "No fallback after staging rejection");
                check(!compare(fallback,coarse).changed,"Incomplete CPU fallback");
                check(e.geometryStats().calls===2,"Indirect counters survived fallback");
            }finally{jobs.reserve=original;}
            e.draw(0);
            check(e.gpuGeometryStats().active,"Failed to recover after fallback");
            const pending=e.readGpuGeometry();
            e.dispose();
            check(await pending===null,"Disposed readback returned stale data");
        }
        return {info,pixels};
    }finally{
        e.dispose();
        check(!d.geometryJobs.stats().workspaceBytes,"Geometry buffers survived disposal");
    }
}

export async function testGpuGeometry(offline,streamed){
    const a=await scene(offline,true),b=await scene(streamed,false);
    const difference=compare(a.pixels,b.pixels);
    check(difference.maximum===0,"Embedded and HTTP pixels differ");
    for(const key of ["pages","triangles","nonempty","indirectCalls","candidates"])
        check(a.info.settled[key]===b.info.settled[key],"Different streamed "+key);
    const gl=await start(offline,"webgl2");
    try{
        gl.setGpuGeometry(true);
        await settle(gl);
        check(!gl.gpuGeometryStats().enabled&&await gl.readGpuGeometry()===null,"WebGL selected compute");
        check(gl.geometryStats().triangles>0&&gl.device.gl.getError()===gl.device.gl.NO_ERROR,
            "WebGL direct fallback failed");
        return {size:[width,height],difference,embedded:a.info,streamed:b.info,webgl:gl.geometryStats()};
    }finally{gl.dispose();}
}

// Batch completion measures steady-state throughput. The elapsed time includes
// CPU submission and the queue drain. No per-frame map or fence is inserted.
export async function benchmarkGpuGeometry(embedded){
    const warm=24,frames=24,batches=12;
    const cases=[];
    for(const errorPx of [1.75,12]){
        const players=[];
        const runs=[];
        try{
            for(const enabled of [false,true]){
                const e=await start(embedded);
                players.push(e);
                e.setGpuGeometry(enabled);
                e.setGeometryBudget({errorPx});
                await settle(e);
                for(let i=0;i<warm;i++)e.draw(0);
                await e.device.gpu.queue.onSubmittedWorkDone();
                const chosen=enabled?inspect(await e.readGpuGeometry()):null;
                const c=checkFrame(e);
                runs.push({path:enabled?"indirect":"direct",adapter:e.device.name,
                    resident:c.resident,sourceBytes:c.totalRead,pageCalls:c.calls,
                    nonempty:chosen?.nonempty??c.calls,pages:chosen?.pages??c.pages,
                    triangles:chosen?.triangles??c.triangles,
                    workspaceBytes:chosen?.workspaceBytes??0,uploadBytes:chosen?.uploadBytes??0,
                    samples:[]});
            }
            // Alternate which path goes first in each pair.
            for(let pair=0;pair<batches;pair++){
                for(const index of [pair%2,1-pair%2]){
                    const e=players[index];
                    const start=performance.now();
                    for(let i=0;i<frames;i++)e.draw(0);
                    const submitted=performance.now();
                    await e.device.gpu.queue.onSubmittedWorkDone();
                    const complete=performance.now();
                    runs[index].samples.push({submitMs:(submitted-start)/frames,
                                               elapsedMs:(complete-start)/frames});
                    const c=checkFrame(e);
                    check(!c.requested&&!c.pending&&c.totalRead===runs[index].sourceBytes,
                        "Cache changed during timed frames");
                }
            }
            for(const run of runs){
                const median=key=>{
                    const list=run.samples.map(row=>row[key]).sort((a,b)=>a-b);
                    return (list[batches/2-1]+list[batches/2])/2;
                };
                run.medianSubmitMs=median("submitMs");
                run.medianElapsedMs=median("elapsedMs");
            }
            cases.push({errorPx,runs});
        }finally{
            for(const e of players)e.dispose();
        }
    }
    return {size:[width,height],quality:2,warm,batches,frames,cases};
}

// Optional companions. The first SDK adds profiling, occlusion and upscale
// to Windward. The second keeps the normal WebGPU renderer without this
// module. The third is a game with no streaming attachments.
export async function testGpuGeometryVariants(profile,plain,empty){
    const summary={};
    const e=await start(profile);
    try{
        await settle(e);
        const index=e.actors.findIndex(actor=>actor[1]===100);
        check(index>=0,"No moving rock fixture");
        const actor=e.actors[index],x=actor[3];
        e.taa=true;
        e.setRenderScale(75);
        e.startProfile({capacity:24});
        let moved=0;
        for(let i=0;i<24;i++){
            actor[3]=x+.05*Math.sin(i*.17);
            e.buffer().set(actor);
            check(e.api.set_actor(index),"Could not move virtual placement");
            e.draw(1/60);
            checkFrame(e);
            moved+=Number(e.lightingStats().motion.moving>0);
            await wait();
        }
        await e.device.gpu.queue.onSubmittedWorkDone();
        for(let i=0;i<12&&e.profileReport().gpu.pending;i++)await wait();
        const stats=e.stopProfile();
        check(stats.recorded===24&&moved>=20,"Missing transformed instances");
        check(!stats.gpu.enabled||stats.metrics.gpu_ms.count>0,"No asynchronous GPU timings");
        const r=inspect(await e.readGpuGeometry());
        summary.profile={frames:stats.recorded,gpuSamples:stats.metrics.gpu_ms.count,
            movingFrames:moved,candidates:r.candidates,triangles:r.triangles};
    }finally{e.dispose();}
    const direct=await start(plain);
    try{
        check(!direct.gpuGeometryStats&&!direct.device.geometryJobs,
            "Build without gpu_geometry retained geometry jobs");
        direct.draw(0);
        await direct.device.gpu.queue.onSubmittedWorkDone();
        check(!direct.device.error&&direct.geometryStats().triangles>0,"Direct-only build failed");
        summary.directCalls=direct.geometryStats().calls;
    }finally{direct.dispose();}
    const idle=await start(empty);
    try{
        for(let i=0;i<6;i++)idle.draw(0);
        await idle.device.gpu.queue.onSubmittedWorkDone();
        const s=idle.gpuGeometryStats();
        check(s.enabled&&!s.active&&!s.workspaceBytes&&await idle.readGpuGeometry()===null,
            "No attachments should require no work buffers");
        check(!idle.device.error&&idle.device.calls===idle.stats[0],"Unrelated draw list changed");
        summary.idleBytes=s.workspaceBytes;
    }finally{idle.dispose();}
    return summary;
}
