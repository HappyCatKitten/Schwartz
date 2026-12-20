// Share each camera, frame number and injected stall between the headless
// Wasm check and WebGPU. The page gate is external to the renderer.
export async function play(sdk,{url,slot,width,height,after,control,hardware},readFrame){
    const check=(v,m)=>{if(!v)throw new Error(m)};
    const sleep=()=>new Promise(resolve=>setTimeout(resolve,2));
    const canvas=readFrame?document.createElement("canvas"):{};
    Object.assign(canvas,{width,height});
    const engine=await sdk.createEngine(canvas,0,{backend:"webgpu"});
    const e=engine,errors=[],images={};
    const output={after,device:e.device.name??e.backend,images,frames:0,blockedFrames:0,misses:0,aborts:0,ranges:0};
    const aim=[-8,10,140,.9,0,24],away=[-8,10,140,-1.62,-.13,52],focus=[-9,10,131.25,0,-.12,49];
    const regions=[{center:[-8,10,116],radius:20}];
    const signalGate=new Set();
    let hold=true,open=true,missing=after;
    function unlock(){
        hold=false;
        for(const done of [...signalGate])done();
    }
    const wait=async ready=>{
        const until=performance.now()+20000;
        while(!ready()){
            check(performance.now()<until,"Timed out "+JSON.stringify([e.jobStats(),e.deliveryStats(),e.geometryStats()]));
            await sleep();
        }
    };
    const source=async name=>{
        const index=await (await fetch(url+name+".json")).json();
        const raw=e.jobs.source(url+name+".scd");
        const reader={size:index.bytes,async read(at,n,signal){
            output.ranges++;
            if(!open&&at>=index.parts[0][1]){
                if(hold)await new Promise((resolve,reject)=>{
                    function done(){signalGate.delete(done);signal.removeEventListener("abort",cancel);resolve();}
                    function cancel(){signalGate.delete(done);output.aborts++;reject(signal.reason);}
                    signalGate.add(done);signal.addEventListener("abort",cancel,{once:true});
                });
                signal.throwIfAborted();
                if(missing){
                    missing=false;output.misses++;
                    throw new Error("Injected missing range");
                }
            }
            return raw.get(at,n,signal,hold?1:0);
        }};
        return e.deliverySource(reader,{index,regions});
    };
    const state=()=>{
        const g=e.geometryStats(),t=e.textureStats(),c=e.partitionStats();
        check(!g.faults&&!t.totalFaults&&!c.totalFaults&&!g.lastError&&!t.lastError&&!c.lastError,
            g.lastError||t.lastError||c.lastError||"Page fault");
        check(c.proxies>0&&g.resident>0&&t.resident>0&&e.stats[4]>0&&(!g.instances||g.calls>0),"Lost coarse coverage "+JSON.stringify([c.proxies,g.resident,t.resident,e.stats[4],g.instances,g.calls,e.camera]));
        const d=e.deliveryStats(),s=e.streamingStats();
        check(d.cacheBytes<=d.budget.cacheBytes&&d.prefetchPending<=d.budget.prefetchBytes,"Delivery cache overflow");
        check(s.gpuBytes<=s.budget.gpuBytes&&s.cpuBytes<=s.budget.cpuBytes&&s.pendingBytes<=s.budget.networkBytes,
            "Stream budget overflow");
        return {geometry:g.resident,tiles:t.resident,triangles:g.triangles,
            fallbacks:t.fallbacks,pending:g.pending+t.pending,instances:g.instances,reads:d.ranges};
    };
    async function frame(camera,shot){
        e.camera=camera.slice();e.reset=true;e.draw(0);
        output.frames++;
        if(signalGate.size)output.blockedFrames++;
        if(readFrame&&shot){
            const rgba=await readFrame(e);
            images[shot]=rgba.toBase64();
        }else if(readFrame)await e.device.gpu.queue.onSubmittedWorkDone();
        await sleep();
        check(!e.device.error&&!errors.length,e.device.error?.message||errors[0]||"Invalid GPU state");
        return state();
    }
    const drain=()=>wait(()=>{
        const jobs=e.jobStats();
        return !jobs.running&&!jobs.queued&&!e.deliveryStats().inFlight&&!e.partitionStats().pending;
    });
    try{
        check(!hardware||(e.backend==="webgpu"&&!/swiftshader|llvmpipe|software/i.test(e.device.name)
            &&!e.device.gpu.adapterInfo?.isFallbackAdapter),"Expected hardware WebGPU");
        e.device.gpu?.addEventListener("uncapturederror",event=>errors.push(event.error.message));
        e.loadLevel(await (await fetch(url+"city.scw")).arrayBuffer());
        e.quality=2;e.taa=false;
        e.setStreamingBudget("quality");
        e.setDeliveryBudget({cacheBytes:12<<20,lookAhead:32,prefetchBytes:after?512<<10:0,prefetchPages:16,retryMs:8});
        await e.mountPartition(await (await fetch(url+"city.scpart")).arrayBuffer());
        const mesh=await e.mountGeometry(slot,await source("bezel"));
        const image=await e.mountTexture(await source("dial"),{slots:96,uploads:16,pending:24,transferBytes:16<<20});
        e.setGeometryBudget({pages:128,errorPx:0,uploads:16,transferBytes:1<<20});
        open=false;
        output.start=await frame(aim);
        await frame(away);
        if(after)check(output.aborts>0,"A reversed prefetch did not stop");
        unlock();
        await drain();
        // An approaching camera has time to prepare both assets. Do not mix
        // travel time with network speed or device-dependent draw duration.
        for(let i=0;i<32;i++){await frame(aim);await drain();}
        output.warm={...state(),delivery:e.deliveryStats()};
        hold=!control;
        for(let i=0;i<12;i++){
            const s=await frame(focus,i===11?"delayed":null);
            check(s.instances&&s.triangles>0,"The clock has no drawable representation");
            if(after||control)await drain();
        }
        output.delayed=state();
        unlock();await drain();
        for(let i=0;i<13;i++){await frame(focus,i===12?"recovered":null);await drain();}
        output.recovered=state();
        check(output.recovered.geometry===mesh.pages&&output.recovered.tiles>1&&output.recovered.triangles===mesh.triangles,
            "Incomplete clock "+JSON.stringify([mesh,output.recovered]));
        if(after){
            const d=e.deliveryStats();
            check(d.used>0&&d.retried===1&&!d.failed&&output.misses===1,"Failed range did not recover");
            check(!output.delayed.pending&&output.delayed.triangles===mesh.triangles&&
                output.delayed.tiles===output.recovered.tiles,"Warm detail lost during a stalled range");
        }else if(!control)check(output.blockedFrames>=10&&output.delayed.pending,"The network gate was ineffective");
        // Clear all optional mesh pages while the camera faces the clock.
        // Reverse once more with actual requested (not speculative) ranges
        // on hold, then return and verify a single complete reload.
        e.setDeliveryBudget({cacheBytes:0,prefetchPages:0});
        e.setGeometryMode(true,false,true);
        const first=output.aborts;
        hold=true;
        let firstHeld;
        for(let i=0;i<5&&!signalGate.size;i++)firstHeld=await frame(focus);
        const awaiting=signalGate.size;
        await frame(away);await frame(away);
        output.cancelledDemand=output.aborts-first;
        check(awaiting&&output.cancelledDemand&&e.geometryStats().pending===0,"Stale mesh tickets survived reversal "+JSON.stringify([firstHeld,awaiting,output.cancelledDemand,state(),e.deliveryStats()]));
        unlock();await drain();
        for(let i=0;i<13;i++){await frame(focus);await drain();}
        output.returned=state();
        check(!output.returned.pending&&output.returned.triangles===mesh.triangles,"Return did not recover");
        output.jobs=e.jobStats();output.delivery=e.deliveryStats();
        check(output.delivery.meshes>=2*(mesh.pages-1)&&output.delivery.texturePages>1,"Unexercised codecs");
        check(output.delivery.ranges<=mesh.pages*2+image.pages+6,"Request storm");
        if(readFrame)check(output.jobs.workerMeshes>0&&output.jobs.workerPages>0,"No worker decoder");
        return output;
    }finally{unlock();e.dispose();}
}
