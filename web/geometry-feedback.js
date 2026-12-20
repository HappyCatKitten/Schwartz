// The GPU chooses which missing refinements merit I/O. Labels are sorted
// (logical parent, mount generation) pairs produced by Rust. Only the score
// is copied off the device, never mesh data or a physical buffer address.
class GeometryFeedback {
    constructor(jobs){
        this.jobs=jobs;
        this.slots=Array.from({length:3},()=>({busy:false}));
        this.enabled=false;
        this.epoch=this.submitted=this.completed=this.dropped=this.fallbacks=0;
        this.totalBytes=this.stale=0;
        this.invalidate();
    }
    invalidate(){
        this.epoch++;
        this.latest=null;
    }
    setEnabled(enabled){
        this.enabled=enabled;
        this.failure=null;
        this.last=this.stale=0;
        this.invalidate();
        if(enabled)return;
        this.storage?.destroy();
        this.storage=null;
        for(const slot of this.slots){
            slot.buffer?.destroy();
            slot.buffer=null;
            slot.labels=null;
        }
    }
    // Called synchronously by the planner. A zero return leaves the ordinary
    // CPU request list intact. Never retain a view into growable Wasm memory.
    request(ptr,count){
        if(!this.enabled||this.failure||this.jobs.disposed)return 0;
        if(!count)return 1;
        const {host,pending:p}=this.jobs;
        if(!p||count<1||count>4096||count>p.candidates)return 0;
        const frame=host.frames+1;
        if(this.last+1!==frame){
            this.stale=0;
            this.invalidate();
        }
        this.last=frame;
        const words=new Uint32Array(host.memory.buffer,ptr,count*3);
        const info=p.requests={parents:count,visible:0,waiting:count,bytes:0};
        const slot=this.slots.find(s=>!s.busy);
        if(slot){
            if(!slot.labels||slot.labels.length<words.length)
                slot.labels=new Uint32Array(3*2**Math.ceil(Math.log2(count)));
            slot.labels.set(words);
            info.slot=slot;
        }else this.dropped++;
        // Keep requesting fresh results after a stall. Revert to ordinary
        // CPU streaming for the intervening frames rather than block detail.
        this.stale=this.latest?frame-this.latest.frame:this.stale+1;
        if(this.stale>8){
            this.fallbacks++;
            info.fallback=true;
            return 0;
        }
        if(!this.latest)return 1;
        const rows=this.latest.rows;
        let j=0;
        for(let i=0;i<words.length;i+=3){
            while(j<rows.length&&rows[j]<words[i])j+=3;
            if(j===rows.length)break;
            if(rows[j]!==words[i]||rows[j+1]!==words[i+1])continue;
            words[i+2]=rows[j+2];
            if(rows[j+2])info.visible++;
            info.waiting--;
        }
        return 1;
    }
    encode(encoder){
        const {host,current:p,buffers}=this.jobs;
        const info=p?.requests;
        if(!info?.slot||!this.enabled||this.failure)return null;
        const slot=info.slot,bytes=info.parents*4;
        const gpu=host.gpu;
        try{
            const size=4*2**Math.ceil(Math.log2(info.parents));
            if(!this.storage||this.storage.size<bytes){
                this.storage?.destroy();
                this.storage=gpu.createBuffer({label:"refinement priorities",size,
                    usage:GPUBufferUsage.STORAGE|GPUBufferUsage.COPY_DST|GPUBufferUsage.COPY_SRC});
            }
            if(!slot.buffer||slot.buffer.size<bytes){
                slot.buffer?.destroy();
                slot.buffer=gpu.createBuffer({label:"refinement readback",size,
                    usage:GPUBufferUsage.MAP_READ|GPUBufferUsage.COPY_DST});
            }
            const group=gpu.createBindGroup({layout:this.pipeline.getBindGroupLayout(0),
                entries:[[1,buffers.views,p.views*32],[2,buffers.nodes,p.candidates*48],
                    [5,p.state,p.candidates*16],[96,this.storage,bytes]].map(
                        ([binding,buffer,size])=>({binding,resource:{buffer,size}}))});
            encoder.clearBuffer(this.storage,0,bytes);
            const pass=encoder.beginComputePass({label:"refinement requests"});
            pass.setPipeline(this.pipeline);
            pass.setBindGroup(0,group);
            pass.dispatchWorkgroups(Math.ceil(p.candidates/64));
            pass.end();
            encoder.copyBufferToBuffer(this.storage,0,slot.buffer,0,bytes);
            info.bytes=bytes;
            this.totalBytes+=bytes;
            this.submitted++;
            slot.busy=true;
            return {slot,bytes,frame:p.frame,epoch:this.epoch};
        }catch(error){
            this.failure=String(error.message||error);
            return null;
        }
    }
    async read({slot,bytes,frame,epoch}){
        const {buffer}=slot;
        let mapped=false;
        try{
            await buffer.mapAsync(GPUMapMode.READ,0,bytes);
            mapped=true;
            if(epoch!==this.epoch||frame<=(this.latest?.frame??0))return;
            const scores=new Uint32Array(buffer.getMappedRange(0,bytes));
            const rows=slot.labels.slice(0,scores.length*3);
            for(let i=0;i<scores.length;i++)rows[3*i+2]=scores[i];
            this.latest={frame,rows};
            this.completed++;
        }catch(error){
            if(epoch===this.epoch)this.failure=String(error.message||error);
        }finally{
            if(mapped&&slot.buffer===buffer)buffer.unmap();
            slot.busy=false;
        }
    }
    stats(){
        const info=this.jobs.current?.requests;
        return {enabled:this.enabled,active:this.enabled&&!!info?.bytes,
            parents:info?.parents??0,visible:info?.visible??0,waiting:info?.waiting??0,
            bytes:info?.bytes??0,totalBytes:this.totalBytes,frame:this.latest?.frame??null,
            inFlight:this.slots.filter(s=>s.busy).length,submitted:this.submitted,completed:this.completed,
            fallback:!!info?.fallback||!!this.failure,fallbacks:this.fallbacks,dropped:this.dropped,
            error:this.failure??null,workspaceBytes:this.slots.reduce(
                (n,s)=>n+(s.buffer?.size??0),this.storage?.size??0)};
    }
}
