// Browser integration check for a game built with profiling and webgpu.
// Run this same file with Node for controlled timer scheduling tests.
export async function verifyWebGpuProfile({createEngine},{
    width=384,height=216,frames=48,capacity=40,spacingMs=0
}={}){
    const check=(ok,message)=>{if(!ok)throw new Error(message);};
    const tick=()=>new Promise(requestAnimationFrame);
    // Software adapters may need a slower source cadence on small machines.
    // This delay lives entirely outside the measured draw.
    const pace=async()=>{
        await tick();
        if(spacingMs>0)await new Promise(r=>setTimeout(r,spacingMs));
    };
    const canvas=document.createElement("canvas");
    canvas.width=width;canvas.height=height;
    const engine=await createEngine(canvas,0,{backend:"webgpu"});
    const host=engine.device,supported=host.gpu.features.has("timestamp-query");
    const errors=[];
    host.gpu.addEventListener("uncapturederror",e=>errors.push(e.error.message));
    try{
        check(engine.backend==="webgpu"&&!host.profileTimer,"Incorrect initial backend or active timer.");
        for(let i=0;i<3;i++){engine.draw(0);await pace();}
        engine.startProfile({capacity,budget:{gpu_ms_p95:1000}});
        check(!!host.profileTimer===supported,"Timestamp support does not match the device.");
        const draws=host.frames;
        for(let i=0;i<frames;i++){
            engine.replay=i/frames;
            engine.draw(1/60);
            await pace();
        }
        for(let i=0;i<120&&engine.profileReport().gpu.pending;i++)await tick();
        const report=JSON.parse(JSON.stringify(engine.stopProfile()));
        check(!host.profileTimer&&host.frames===draws+frames,"Timer altered frame submission.");
        check(report.frames===Math.min(capacity,frames)&&report.recorded===frames,
            "Incorrect frame window.");
        check(report.gpu.supported===supported&&report.gpu.enabled===supported,
            "Incorrect GPU support in recording.");
        for(const [i,row] of report.samples.entries()){
            check(row.frame===frames-report.frames+i+1,"Incorrect frame assignment.");
            check(row.draw_calls>0&&row.triangles>0&&row.passes>0,"Missing draw statistics.");
            check(row.gpu_state==="ready"?Number.isFinite(row.gpu_ms)&&row.gpu_ms>=0:row.gpu_ms===null,
                "Invalid timestamp state.");
        }
        check(report.metrics.gpu_ms.count===report.samples.filter(s=>s.gpu_ms!==null).length,
            "Invalid GPU sample count.");
        if(supported){
            check(report.metrics.gpu_ms.count>0,"No completed timestamps.");
            check(!report.gpu.pending,"Timed out waiting for timestamp readbacks.");
        }else{
            check(!report.metrics.gpu_ms.count&&report.budget.checks.gpu_ms_p95.status==="unavailable",
                "Unsupported device reported a duration.");
        }
        // Stop immediately, then start again while the old map is outstanding.
        engine.startProfile({capacity:1});
        engine.draw(0);
        const pending=engine.stopProfile();
        check(!host.profileTimer&&pending.samples[0].gpu_ms===null,"Synchronous timestamp read.");
        engine.startProfile({gpu:false});
        engine.draw(0);
        await tick();
        const off=engine.stopProfile();
        check(!off.gpu.enabled&&!off.metrics.gpu_ms.count&&!host.profileTimer,
            "A disabled recording inherited a result.");
        check(pending.samples[0].gpu_ms===null,"A late map modified an exported recording.");
        check(!host.error&&!errors.length,host.error?.message||errors.join("\n"));
        engine.startProfile();
        engine.draw(0);
        engine.dispose();
        check(!host.profileTimer,"Disposal left an active timer.");
        return report;
    }finally{engine.dispose();}
}

async function testTimers(){
    const {default:assert}=await import("node:assert/strict");
    const {readFileSync}=await import("node:fs");
    const source=["gpu-timers.js","profile.js"].map(name=>
        readFileSync(new URL("../web/"+name,import.meta.url),"utf8")).join("\n");
    const Profiler=Function("GPUBufferUsage","GPUMapMode","SCHWARTZ_BUDGET",source+"\nreturn GameProfiler;")(
        {QUERY_RESOLVE:1,COPY_SRC:2,COPY_DST:4,MAP_READ:8},{READ:1},{gpu_ms_p95:2});
    const tick=async()=>{await Promise.resolve();await Promise.resolve();};
    const resource=()=>({destroy(){assert.ok(!this.destroyed);this.destroyed=true;}});
    function host(supported=true){
        const resources=[],reads=[],events=[];
        const gpu={
            features:new Set(supported?["timestamp-query"]:[]),
            createQuerySet({type,count}){
                assert.equal(type,"timestamp");assert.equal(count,2);
                const q=resource();resources.push(q);return q;
            },
            createBuffer({usage,size}){
                assert.ok(usage===3||usage===12);assert.equal(size,16);
                const b={...resource(),usage,
                    mapAsync(mode,offset,n){
                        assert.equal(mode,1);assert.equal(offset,0);assert.equal(n,16);
                        assert.equal(usage,12);assert.ok(!this.mapped&&!this.destroyed);
                        events.push("read");
                        this.mapped=true;
                        return new Promise((ok,fail)=>reads.push({
                            ok:(a,b)=>{this.data=new BigUint64Array([a,b]).buffer;ok();},fail
                        }));
                    },
                    getMappedRange(){assert.ok(this.mapped&&!this.destroyed);return this.data;},
                    unmap(){assert.ok(this.mapped&&!this.destroyed);this.mapped=false;}
                };
                resources.push(b);return b;
            }
        };
        return {device:{gpu,gpuMs:null},resources,reads,events,stats:[1,3,1,1,3,1,16,16],
            api:{memory:{buffer:new ArrayBuffer(16)}},cpuMs:0.1,quality:2,modules:["webgpu","profiling"],
            geometryStats:()=>({}),textureStats:()=>({}),partitionStats:()=>({}),
            lightingStats:()=>({shadowPages:{},radiance:{}})};
    }
    function draw(p,{passes=["mesh","lighting","present"],fail=false}={}){
        const {device,events}=p.engine;
        p.begin();
        const timer=device.profileTimer;
        const output=[];
        for(const label of passes){
            const pass={label};
            timer?.stamp(pass);
            output.push(pass.timestampWrites);
        }
        const encoder={
            resolveQuerySet(q,start,count,buffer,offset){
                assert.equal(q,output[0].querySet);
                assert.deepEqual([start,count,offset,buffer.usage],[0,2,0,3]);
                events.push("resolve");
            },
            copyBufferToBuffer(source,a,dest,b,n){
                assert.deepEqual([source.usage,a,dest.usage,b,n],[3,0,12,0,16]);
                events.push("copy");
            }
        };
        if(!fail){timer?.resolve(encoder);events.push("submit");p.sample();}
        p.end();
        return output;
    }

    for(const [feature,gpu] of [[false,true],[true,false]]){
        const e=host(feature),p=new Profiler(e,{gpu});
        draw(p);
        const report=p.stop();
        assert.equal(e.resources.length,0);
        assert.equal(report.gpu.enabled,false);
        assert.equal(report.gpu.supported,feature);
        assert.equal(report.samples[0].gpu_state,feature?"disabled":"unsupported");
        assert.equal(report.budget.status,"unavailable");
    }
    {
        const e=host(),p=new Profiler(e,{capacity:2});
        const [start,middle,end]=draw(p);
        assert.equal(start.beginningOfPassWriteIndex,0);
        assert.equal(start.endOfPassWriteIndex,undefined);
        assert.equal(middle,undefined);
        assert.equal(end.endOfPassWriteIndex,1);
        assert.equal(end.beginningOfPassWriteIndex,undefined);
        assert.equal(start.querySet,end.querySet);
        assert.deepEqual(e.events,["resolve","copy","submit","read"]);
        const [only]=draw(p,{passes:["present"]});
        assert.equal(only.beginningOfPassWriteIndex,0);
        assert.equal(only.endOfPassWriteIndex,1);
        draw(p);
        const clock=1n<<62n;
        e.reads[2].ok(clock,clock+2345678n);
        e.reads[0].ok(clock,clock+5000000n);
        await tick();
        assert.deepEqual(p.report().samples.map(s=>s.gpu_ms),[null,2.345678]);
        e.reads[1].ok(clock,clock+1000000n);
        await tick();
        const report=p.stop();
        assert.deepEqual(report.samples.map(s=>s.gpu_ms),[1,2.345678]);
        assert.equal(e.device.gpuMs,2.345678);
        assert.equal(report.budget.status,"fail");
        assert.ok(e.resources.every(r=>r.destroyed));
    }
    {
        const e=host(),p=new Profiler(e);
        draw(p,{fail:true});
        assert.equal(p.report().recorded,0);
        draw(p,{passes:["mesh"]});
        assert.equal(p.report().samples[0].gpu_state,"invalid");
        assert.equal(e.reads.length,0);
        for(let i=0;i<12;i++)draw(p);
        assert.equal(e.resources.length,10);
        assert.equal(e.reads.length,8);
        assert.equal(p.report().gpu.pending,8);
        assert.equal(p.report().samples.at(-1).gpu_state,"busy");
        e.reads[0].ok(10n,9n);
        e.reads[1].ok(0n,0n);
        e.reads[2].fail(Error("Lost device"));
        await tick();
        assert.equal(p.report().gpu.disjointEvents,1);
        assert.equal(p.report().metrics.gpu_ms.count,0);
        assert.equal(p.report().gpu.pending,5);
        draw(p);
        assert.equal(e.reads.length,9);
        assert.equal(e.resources.length,10);
        const snap=p.stop();
        assert.ok(!e.device.profileTimer&&e.resources.every(r=>r.destroyed));
        const again=new Profiler(e);
        for(const r of e.reads.slice(3))r.ok(10n,20n);
        await tick();
        assert.equal(snap.samples.at(-1).gpu_ms,null);
        assert.equal(e.device.gpuMs,null);
        draw(again);
        e.reads.at(-1).fail(Error("Destroyed"));
        again.dispose();again.dispose();
        await tick();
        assert.ok(e.resources.every(r=>r.destroyed));
    }

    {
        const e=host(),p=new Profiler(e,{budget:{gpu_ms_max:.25}});
        draw(p);draw(p);draw(p);
        e.reads[0].ok(10n,10n);
        e.reads[1].ok(10n,500010n);
        await tick();
        const snap=p.report();
        assert.equal(snap.gpu.availability,"partial");
        assert.deepEqual(snap.gpu.states,{quantized:1,ready:1,pending:1});
        assert.equal(snap.metrics.gpu_ms.count,1);
        assert.equal(snap.samples[0].gpu_ms,null);
        assert.deepEqual(snap.spikes.gpu_ms,[2]);
        e.reads[2].ok(10n,20n);
        await tick();
        assert.equal(p.stop().gpu.pending,0);
        assert.equal(snap.samples[2].gpu_ms,null);
    }

    console.log("Passed WebGPU timing, backpressure, ring overwrite, unsupported and device-loss checks.");
}

if(typeof process!=="undefined"&&process.versions?.node)await testTimers();
