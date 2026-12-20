// Catalog records contain bounds, error and costs. Vertex and index data
// remain in the page cache. A new catalog invalidates every prior result.
class GeometryTraversal extends GeometryReadback {
    invalidate(reuse=false){
        // A camera cut invalidates demand, but resident sibling pairs can
        // still give the first temporal sample a complete detailed cover.
        this.provisional=reuse?(this.latest??this.provisional):null;
        super.invalidate();
    }
    setEnabled(enabled,grouped=false){
        super.setEnabled(enabled);
        this.pending=null;
        this.grouped=enabled&&grouped;
        if(!this.grouped&&this.rootMask){
            this.rootMask.destroy();
            this.rootMask=null;
            this.jobs.bindings=[];
        }
        if(!enabled){
            for(const key of ["catalog","inputs","queue","emptyDepth"]){
                this[key]?.destroy();
                this[key]=null;
            }
        }
    }
    request(ptr,count,out,rows,revision){
        if(!this.enabled||this.failure||this.jobs.disposed)return 0;
        if(!ptr&&count){
            // Catalog overflow, stale budget or rejected cover. Keep
            // collecting fresh proposals while Rust plans this frame.
            const info=this.pending??={frame:this.jobs.host.frames+1};
            if(!info.fallback)this.fallbacks++;
            if(info.reused)this.invalidate();
            info.fallback=true;
            info.reused=false;
            return 0;
        }
        if(!ptr)return this.catalog?1:2;
        const {host}=this.jobs;
        if(!out){
            if(count<1||count>131072)return 0;
            this.invalidate();
            try{
                this.catalog?.destroy();
                this.catalog=host.gpu.createBuffer({label:"mesh hierarchies",size:count*48,
                    usage:GPUBufferUsage.STORAGE|GPUBufferUsage.COPY_DST});
                host.gpu.queue.writeBuffer(this.catalog,0,new Uint8Array(host.memory.buffer,ptr,count*48));
                return 1;
            }catch(error){
                this.failure=String(error.message||error);
                return 0;
            }
        }
        if(!this.catalog||count<1||count>8192||rows<count*2||rows>16384)return 0;
        const info=this.pending={views:count,rows,waiting:count,frame:host.frames+1,proposed:0,
            bytes:0,depth:false};
        const views=new Uint32Array(host.memory.buffer,ptr,count*8);
        // Moving occluders can change the result with a fixed camera.
        // Only reuse a completed frustum-only traversal of identical poses.
        if(!this.jobs.hierarchicalZ&&this.last+1===info.frame&&this.latest?.rows.revision===revision){
            info.reused=true;
            this.last=this.latest.reusedAt=info.frame;
            this.stale=0;
        }else{
            this.begin(info,views);
            if(info.slot)info.slot.revision=revision;
        }
        if(info.fallback)return 0;
        const answer=this.latest??this.provisional;
        if(!answer)return 1;
        const results=new Uint32Array(host.memory.buffer,out,rows*2);
        const {offsets,words}=answer.rows;
        for(let i=0;i<views.length;i+=8){
            const index=offsets.get(views[i+6]*4294967296+views[i+7]);
            if(index===undefined)continue;
            // A movement may shrink this object's page quota. Every prefix
            // of the priority-ordered list still has all ancestors present.
            const n=Math.min(words[index],views[i+2]),start=views[i+1]*2;
            results.set(words.subarray(index,index+4+2*n),start);
            // Stale poses may put a formerly visible sibling outside the
            // current camera. Recheck both children before scheduling I/O.
            results[start]=n|(this.latest?0:0x80000000)|(answer.rows.revision!==revision?0x40000000:0);
            info.proposed+=n;
            if(this.latest)info.waiting--;
        }
        return 1;
    }
    ensure(name,bytes,flags=0){
        if(this[name]&&this[name].size>=bytes)return;
        this[name]?.destroy();
        // Allocation can fail while a larger view replaces the mask. A
        // smaller recovery frame must never reuse the destroyed buffer.
        this[name]=null;
        this[name]=this.jobs.host.gpu.createBuffer({label:"hierarchy "+name,
            size:2**Math.ceil(Math.log2(bytes)),usage:GPUBufferUsage.STORAGE|flags});
    }
    encode(encoder){
        const {host,current:p,buffers}=this.jobs;
        const info=this.pending;
        this.pending=null;
        if(!p||!info||info.frame!==p.frame||!this.enabled||this.failure)return null;
        if(info.views!==p.views&&!info.fallback)return null;
        p.traversal=info;
        if(!info.slot||info.views!==p.views)return null;
        const {slot}=info;
        const bytes=info.rows*8;
        try{
            this.reserve(slot,bytes);
            this.ensure("queue",bytes);
            this.ensure("inputs",p.views*32,GPUBufferUsage.COPY_DST);
            const gpu=host.gpu;
            gpu.queue.writeBuffer(this.inputs,0,slot.labels,0,slot.count);
            // Do not suppress a refinement using a depth sample from its
            // own coarse approximation. A single tile denotes no pyramid.
            info.depth=!!p.earlyCalls&&!p.virtualSeeds;
            if(!info.depth)this.ensure("emptyDepth",340);
            const depth=info.depth?this.jobs.pyramid:this.emptyDepth;
            const group=gpu.createBindGroup({layout:this.pipeline.getBindGroupLayout(0),
                entries:[[0,host.globals],[1,buffers.views,p.views*32],[4,p.old,p.oldCount*16],
                    [6,host.instances,p.sourceBytes],[10,depth,info.depth?depth.size:340],
                    [109,this.catalog],[110,this.inputs,p.views*32],[111,this.queue,bytes],[112,this.storage,bytes]]
                    .map(([binding,buffer,size])=>({binding,resource:{buffer,size}}))});
            const pass=encoder.beginComputePass({label:"mesh hierarchy traversal"});
            pass.setPipeline(this.pipeline);
            pass.setBindGroup(0,group);
            pass.dispatchWorkgroups(Math.ceil(p.views/32));
            pass.end();
            return this.copy(encoder,info,bytes);
        }catch(error){
            this.failure=String(error.message||error);
            return null;
        }
    }
    decode(slot,words){
        this.provisional=null;
        const offsets=new Map();
        for(let i=0;i<slot.count;i+=8){
            const start=slot.labels[i+1]*2;
            if(words[start]>slot.labels[i+2])throw Error("Invalid hierarchy proposal count");
            offsets.set(slot.labels[i+6]*4294967296+slot.labels[i+7],start);
        }
        return {offsets,words:words.slice(),revision:slot.revision};
    }
    stats(){
        const info=this.jobs.current?.traversal;
        const base=this.status(info),catalogBytes=this.catalog?.size??0;
        const workspaceBytes=base.workspaceBytes+catalogBytes+(this.inputs?.size??0)+
            (this.queue?.size??0)+(this.emptyDepth?.size??0)+(this.rootMask?.size??0);
        return {...base,workspaceBytes,catalogBytes,views:info?.views??0,depth:info?.depth??false,
            grouped:!!this.grouped,parallelAssembly:!!this.jobs.current?.parallelAssembly,
            instanceDepth:!!this.jobs.current?.instanceDepth,rootMaskBytes:this.rootMask?.size??0,
            active:base.active||this.enabled&&!!info?.reused,reused:!!info?.reused,
            proposed:info?.proposed??0,uploadBytes:info?.bytes?info.views*32:0};
    }
}
