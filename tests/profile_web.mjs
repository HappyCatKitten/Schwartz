// Serve a profiling SDK and this file on the same origin. See docs/budgets.md.
function check(value,message){
    if(!value)throw new Error(message);
}
function rejects(operation){
    try{operation();}catch{return;}
    throw new Error("An invalid profiler operation succeeded.");
}
const tick=()=>new Promise(requestAnimationFrame);

// Optional beforeFrame(engine, i) can replace the default camera orbit, load
// another level, or wait for page traffic between measured draws.
export async function verifyProfile({createEngine},{
    width=640,height=360,frames=96,capacity=90,beforeFrame=null
}={}){
    const c=document.createElement("canvas");
    c.width=width;c.height=height;
    const engine=await createEngine(c);
    try{
        const {device:d}=engine;
        const timer=d.timer,gl=d.gl;
        check(!engine.profileReport()&&!engine.stopProfile(),"Profile started automatically.");
        for(const options of [null,{capacity:0},{capacity:2049},{gpu:1},{budget:{mistake:32}}])
            rejects(()=>engine.startProfile(options));
        check(d.timer===timer,"Invalid options changed the dashboard timer.");
        for(let i=0;i<8;i++){
            engine.draw(1/60);
            await tick();
        }
        engine.startProfile({capacity});
        rejects(()=>engine.startProfile());
        check(!engine.profileReport().samples.length,"New recording contains old frames.");
        const observed=[];
        for(let i=0;i<frames;i++){
            if(beforeFrame)await beforeFrame(engine,i);
            else engine.replay=i/frames;
            const replies=engine.geometryStats?.();
            engine.draw(1/60);
            const s=engine.stats;
            const expected={frame:i+1,cpu_ms:engine.cpuMs,draw_calls:s[0],triangles:s[1],
                main_triangles:s[4],passes:s[5],width:s[6],height:s[7],
                wasm_memory_bytes:engine.api.memory.buffer.byteLength};
            if(replies){
                expected.geometry_pages=engine.geometryStats().resident;
                expected.geometry_uploads=replies.uploads;
                expected.geometry_uploaded_bytes=replies.uploadedBytes;
            }
            if(engine.partitionStats)expected.partition_cells=engine.partitionStats().resident;
            if(engine.textureStats)expected.texture_pages=engine.textureStats().resident;
            if(engine.modules.includes("shadow_pages"))
                expected.shadow_pages=engine.lightingStats().shadowPages.resident;
            if(engine.modules.includes("radiance"))
                expected.radiance_bytes=engine.lightingStats().radiance.bytes;
            observed.push(expected);
            await tick();
        }
        // Give the browser a few presentation opportunities to return late
        // samples. Never spin on QUERY_RESULT or call finish/readPixels.
        for(let i=0;i<12&&engine.profileReport().gpu.pending;i++)await tick();
        const snapshot=engine.profileReport();
        snapshot.samples[0].draw_calls=-1;
        const report=JSON.parse(JSON.stringify(engine.stopProfile()));
        check(report.recorded===frames&&report.frames===Math.min(capacity,frames)&&
            report.samples.length===report.frames,"Invalid recording window.");
        for(const [index,row] of report.samples.entries()){
            const expected=observed[index+frames-report.frames];
            for(const [key,value] of Object.entries(expected))
                check(row[key]===value,"Wrong "+key+" at frame "+expected.frame);
            check(row.gpu_state==="ready"?Number.isFinite(row.gpu_ms)&&row.gpu_ms>=0:row.gpu_ms===null,
                "Invalid asynchronous timer result.");
        }
        check(report.metrics.gpu_ms.count===report.samples.filter(s=>s.gpu_ms!==null).length&&
            report.metrics.cpu_ms.count===report.frames,"Wrong sample counts.");
        check(report.metrics.triangles.max>0&&report.metrics.draw_calls.max>0,"Empty scene.");
        check(!engine.profileReport()&&d.timer===timer,"Dashboard timer was not restored.");
        engine.startProfile({capacity:1,gpu:false,budget:{wasm_memory_bytes:0,gpu_ms_p95:999}});
        engine.draw(0);
        const failed=engine.stopProfile();
        check(failed.budget.status==="fail"&&failed.budget.checks.wasm_memory_bytes.status==="fail"&&
            failed.budget.checks.gpu_ms_p95.status==="unavailable"&&!failed.metrics.gpu_ms.count,
            "Dropped or disabled GPU timings counted as valid.");
        engine.draw(0);
        check(!gl.getError(),"Unexpected WebGL error.");
        engine.startProfile();
        engine.draw(0);
        engine.dispose();
        check(d.timer===timer&&!engine.profiler,"Disposal leaked an active recording.");
        rejects(()=>engine.startProfile());
        return report;
    }finally{engine.dispose();}
}
