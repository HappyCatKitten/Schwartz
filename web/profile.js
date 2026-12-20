// Included only for profiling builds. One timer belongs to one frame, even when
// GPU results arrive several draws later or the retained window has moved on.
class GameProfiler {
    static counters=new Set([
        "wasm_memory_bytes","draw_calls","triangles","main_triangles","passes","visible","objects",
        "geometry_pages","geometry_bytes","geometry_uploads","geometry_pending",
        "geometry_fallbacks","geometry_faults","geometry_uploaded_bytes",
        "texture_pages","texture_bytes","texture_uploads","texture_pending",
        "texture_fallbacks","texture_faults","texture_read_bytes",
        "partition_cells","partition_bytes","partition_actors","partition_proxies",
        "partition_pending","partition_fallbacks","partition_faults","partition_read_bytes",
        "shadow_pages","shadow_requested","shadow_drawn","shadow_hits","shadow_refreshed","shadow_evicted",
        "radiance_bytes","radiance_active","radiance_occupied","radiance_updates"
    ]);
    static maxFrames=2048;
    static timings=["cpu_ms","gpu_ms","frame_interval_ms"];
    static settings(options){
        const object=value=>value!==null&&typeof value==="object"&&!Array.isArray(value)&&
            [null,Object.prototype].includes(Object.getPrototypeOf(value));
        if(!object(options)||Object.keys(options).some(k=>!["capacity","gpu","budget"].includes(k)))
            throw new TypeError("Expected profiling options {capacity, gpu, budget}.");
        const {capacity=240,gpu=true,budget={}}=options;
        if(!Number.isInteger(capacity)||capacity<1||capacity>this.maxFrames)
            throw new RangeError("Profile capacity must be 1.."+this.maxFrames+" frames.");
        if(typeof gpu!=="boolean"||!object(budget))throw new TypeError("Invalid GPU or budget option.");
        const limits={...SCHWARTZ_BUDGET,...budget};
        for(const [name,value] of Object.entries(limits)){
            const ms=this.timings.some(key=>name===key+"_p95"||name===key+"_max");
            const min=name==="min_frames"||name==="min_gpu_samples";
            if(!ms&&!min&&!this.counters.has(name))throw new TypeError("Unknown runtime budget "+name);
            if(!Number.isFinite(value)||value<0||value>(min?this.maxFrames:Number.MAX_SAFE_INTEGER)||
                (!ms&&!Number.isInteger(value)))throw new RangeError("Invalid limit for "+name);
        }
        return {capacity,gpu,limits};
    }
    constructor(engine,options={}){
        const {capacity,gpu,limits}=GameProfiler.settings(options);
        this.engine=engine;
        this.capacity=capacity;
        this.limits=limits;
        this.ring=new Array(capacity);
        this.seen=0;
        this.pending=[];
        this.current=null;
        this.disjointEvents=0;
        this.closed=false;
        const d=engine.device;
// @if wgsl
        if(d.gpu){
            this.gpuTimers=new WebGpuTimers(d,gpu);
            return;
        }
// @end
        // The dashboard periodically times submit() itself. Prevent nested
        // TIME_ELAPSED queries and never count pre-recording GPU work.
        if(d.query)throw new Error("Start profiling between frames.");
        this.previousTimer=d.timer;
        this.timer=gpu?d.timer:null;
        for(const query of d.queries)d.gl.deleteQuery(query);
        d.queries.length=0;
        d.timer=null;
    }
    poll(){
        if(!this.timer||!this.pending.length)return;
        const d=this.engine.device,gl=d.gl;
        let ready=0;
        while(ready<this.pending.length&&
              gl.getQueryParameter(this.pending[ready].query,gl.QUERY_RESULT_AVAILABLE))ready++;
        const invalid=gl.isContextLost()||gl.getParameter(this.timer.GPU_DISJOINT_EXT);
        if(invalid){
            this.disjointEvents++;
            ready=this.pending.length;
        }
        for(let i=0;i<ready;i++){
            const {query,row}=this.pending[i];
            if(invalid)row.gpu_state="disjoint";
            else{
                const ns=gl.getQueryParameter(query,gl.QUERY_RESULT);
                if(ns===0)row.gpu_state="quantized";
                else if(Number.isFinite(ns)&&ns>0){
                    row.gpu_ms=ns/1000000;
                    row.gpu_state="ready";
                    d.gpuMs=row.gpu_ms;
                }else row.gpu_state="invalid";
            }
            gl.deleteQuery(query);
        }
        this.pending.splice(0,ready);
    }
    begin(){
        this.start=performance.now();
        this.poll();
// @if virtual_geometry
        // The browser commits mesh replies between draws. Cache.begin() clears
        // these two event counters before the next visibility pass starts.
        this.geometryReplies=this.engine.geometryStats();
// @end
// @if wgsl
        if(this.gpuTimers){
            this.state=this.gpuTimers.begin();
            this.current=this.state==="pending";
            return;
        }
// @end
        this.state=this.previousTimer?"disabled":"unsupported";
        if(!this.timer)return;
        const gl=this.engine.device.gl;
        this.state="busy";
        if(this.pending.length>=8||gl.isContextLost()||
           gl.getQuery(this.timer.TIME_ELAPSED_EXT,gl.CURRENT_QUERY))return;
        const query=gl.createQuery();
        if(!query)return;
        gl.beginQuery(this.timer.TIME_ELAPSED_EXT,query);
        this.current=query;
        this.state="pending";
    }
    end(){
        // Also called in finally when a draw throws. Uncommitted frames have
        // no row and their queries must never leak into a later measurement.
        if(!this.current)return;
// @if wgsl
        if(this.gpuTimers){
            this.gpuTimers.end(this.row);
            this.current=this.row=null;
            return;
        }
// @end
        const gl=this.engine.device.gl;
        if(!gl.isContextLost())gl.endQuery(this.timer.TIME_ELAPSED_EXT);
        if(this.row)this.pending.push({query:this.current,row:this.row});
        else gl.deleteQuery(this.current);
        this.row=this.current=null;
    }
    sample(){
        const e=this.engine,s=e.stats;
        const row={
            frame:this.seen+1,cpu_ms:e.cpuMs,gpu_ms:null,gpu_state:this.state,
            frame_interval_ms:this.lastStart===undefined?null:this.start-this.lastStart,
            wasm_memory_bytes:e.api.memory.buffer.byteLength,
            draw_calls:s[0],triangles:s[1],visible:s[2],objects:s[3],
            main_triangles:s[4],passes:s[5],width:s[6],height:s[7],quality:e.quality
        };
// @if virtual_geometry
        const g=e.geometryStats(),replies=this.geometryReplies;
        Object.assign(row,{geometry_pages:g.resident,geometry_bytes:g.gpuBytes,
            geometry_uploads:replies.uploads,geometry_pending:g.pending,geometry_fallbacks:g.fallbacks,
            geometry_faults:g.faults,geometry_uploaded_bytes:replies.uploadedBytes});
// @end
// @if texture_stream
        const t=e.textureStats();
        Object.assign(row,{texture_pages:t.resident,texture_bytes:t.bytes,texture_uploads:t.uploads,
            texture_pending:t.pending,texture_fallbacks:t.fallbacks,texture_faults:t.faults,
            texture_read_bytes:t.bytesRead});
// @end
// @if partition
        const w=e.partitionStats();
        Object.assign(row,{partition_cells:w.resident,partition_bytes:w.bytes,partition_actors:w.actors,
            partition_proxies:w.proxies,partition_pending:w.pending,partition_fallbacks:w.fallbacks,
            partition_faults:w.faults,partition_read_bytes:w.bytesRead});
// @end
// @if advanced
        const lighting=e.lightingStats();
// @if shadow_pages
        const h=lighting.shadowPages;
        Object.assign(row,{shadow_pages:h.resident,shadow_requested:h.requested,shadow_drawn:h.drawn,
            shadow_hits:h.hits,shadow_refreshed:h.refreshed,shadow_evicted:h.evicted});
// @end
// @if radiance
        const r=lighting.radiance;
        Object.assign(row,{radiance_bytes:r.bytes,radiance_active:r.active,
            radiance_occupied:r.occupied,radiance_updates:r.updates});
// @end
// @end
        this.lastStart=this.start;
// @if jobs
        if(e.jobs){
            row.jobs_running=e.jobs.counts.running;
            row.job_bytes=e.jobs.counts.bytes;
// @if surfaces
            row.surface_upload_bytes=e.jobs.counts.surfaceBytes;
            row.surface_copies=e.jobs.counts.surfaceCopies;
// @end
        }
// @end
        if(this.current)this.row=row;
        this.ring[this.seen++%this.capacity]=row;
    }
    static summary(rows,key){
        const numbers=rows.map(r=>r[key]).filter(Number.isFinite).sort((a,b)=>a-b);
        const count=numbers.length;
        const rank=p=>count?numbers[Math.ceil(count*p/100)-1]:null;
        return {count,min:numbers[0]??null,max:numbers[count-1]??null,
            mean:count?numbers.reduce((a,b)=>a+b,0)/count:null,p50:rank(50),p95:rank(95)};
    }
    checks(metrics,frames){
        const checks={};
        const actuals={min_frames:frames,min_gpu_samples:metrics.gpu_ms.count};
        for(const key of GameProfiler.timings){
            actuals[key+"_p95"]=metrics[key].p95;
            actuals[key+"_max"]=metrics[key].max;
        }
        let status="pass";
        for(const [name,limit] of Object.entries(this.limits)){
            const actual=Object.hasOwn(actuals,name)?actuals[name]:metrics[name]?.max??null;
            const ok=name.startsWith("min_")?actual>=limit:actual<=limit;
            const verdict=actual===null?"unavailable":ok?"pass":"fail";
            checks[name]={limit,actual,status:verdict};
            if(verdict==="fail"||status==="pass")status=verdict;
        }
        return {status,checks};
    }
    report(){
        this.poll();
        const samples=[],metrics={};
        for(let i=Math.max(0,this.seen-this.capacity);i<this.seen;i++)
            samples.push({...this.ring[i%this.capacity]});
        for(const key of [...GameProfiler.timings,...GameProfiler.counters])
            if(!GameProfiler.counters.has(key)||Object.hasOwn(samples[0]??{},key))
                metrics[key]=GameProfiler.summary(samples,key);
        const e=this.engine;
        const gpu=
// @if wgsl
            this.gpuTimers?.status()??
// @end
            {supported:!!this.previousTimer,enabled:!!this.timer,pending:this.pending.length,
                disjointEvents:this.disjointEvents};
        gpu.states={};
        for(const {gpu_state:s} of samples)gpu.states[s]=(gpu.states[s]??0)+1;
        gpu.availability=!gpu.states.ready?"unavailable":gpu.states.ready<samples.length?"partial":"available";
        // Keep slow isolated frames visible even when the 95th percentile passes.
        const spikes={};
        for(const key of GameProfiler.timings){
            const limit=this.limits[key+"_max"];
            if(limit!==undefined)spikes[key]=samples.filter(r=>Number.isFinite(r[key])&&r[key]>limit)
                .map(r=>r.frame);
        }
        return {version:1,modules:[...e.modules],device:e.device.name,spikes,
            capacity:this.capacity,recorded:this.seen,frames:samples.length,gpu,
            metrics,budget:this.checks(metrics,samples.length),samples};
    }
    stop(){
        try{return this.report();}
        finally{this.dispose();}
    }
    dispose(){
        if(this.closed)return;
        this.closed=true;
        this.end();
// @if wgsl
        if(this.gpuTimers){this.gpuTimers.dispose();return;}
// @end
        const d=this.engine.device;
        for(const {query} of this.pending)d.gl.deleteQuery(query);
        this.pending.length=0;
        d.timer=this.previousTimer;
    }
}
