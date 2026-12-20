// Convert the current GPU-selected page list to fixed-size hardware instances.
// Original commands and rows remain valid for diagnostics and material lookup.
class VisibilityBatching {
    constructor(visibility){
        this.visibility=visibility;
        this.host=visibility.host;
        this.enabled=false;
        this.minimum=128;
        this.limit=8*1024*1024;
        this.reset();
    }
    async prepare(module){
        [this.plan,this.emit]=await Promise.all(["packVisibility","emitVisibility"].map(entryPoint=>
            this.host.gpu.createComputePipelineAsync({label:entryPoint,layout:"auto",compute:{module,entryPoint}})));
    }
    reset(){
        this.active=this.reused=false;
        this.reason=this.enabled?"No visibility pass":null;
    }
    release(){
        this.reset();
        this.rows?.destroy();
        this.args?.destroy();
        this.rows=this.args=this.cache=this.saved=null;
    }
    setEnabled(enabled){
        if(this.enabled===enabled)return;
        this.enabled=enabled;
        if(enabled)this.reset();
        else this.release();
    }
    // A cut can change without invalidating the candidate layout. Reuse
    // addresses only when *every* group and logical page matches, the
    // command order is unchanged, and no mesh has been uploaded since.
    reuse(cmd,target,p){
        const v=this.visibility,j=this.host.geometryJobs,n=p.batches,s=this.saved;
        if(!s||s.n!==n||s.revision!==v.revision||s.bytes>v.limit||cmd.length<5*n||
            !target?.depth||target.width!==v.ids.width||target.height!==v.ids.height||
            v.compacted!==j.buffers.compacted)return false;
        const words=s.words,groups=j.groups;
        for(let i=0;i<n;i++){
            const k=i*4;
            if(cmd[i*5]!==0xffffffff||words[k]!==groups[k]||words[k+1]!==groups[k+1]||
                words[k+2]!==groups[k+2]||words[k+3]!==groups[k+3]||words[4*n+i]!==v.logical[i])
                return false;
        }
        v.pages=s.pages;
        v.used=s.bytes;
        this.reused=true;
        return true;
    }
    remember(p){
        const n=p.batches;
        if(!this.enabled||n<this.minimum){this.saved=null;return;}
        const v=this.visibility,groups=this.host.geometryJobs.groups;
        const words=this.saved?.words.length>=n*5?this.saved.words:new Uint32Array(2**Math.ceil(Math.log2(n*5)));
        words.set(groups.subarray(0,n*4));
        words.set(v.logical.subarray(0,n),n*4);
        this.saved={n,words,pages:v.pages,bytes:v.used,revision:v.revision};
    }
    reserve(p){
        const d=this.host.gpu;
// @if micro_raster
        if(this.visibility.micro.active)return "Microtriangle coverage";
// @end
        if(p.batches<this.minimum)return "Small page list";
        // Every selected row has at most one partially filled span. Rust's
        // triangle limit includes every possible GPU coarsening of the cut.
        const count=Math.ceil(p.triangleLimit/64)+p.candidates;
        const bytes=16*2**Math.ceil(Math.log2(count));
        if(bytes>Math.min(this.limit,d.limits.maxStorageBufferBindingSize,d.limits.maxBufferSize))
            return "Visibility span limit";
        if(!this.rows||this.rows.size<bytes){
            const next=d.createBuffer({label:"visibility spans",size:bytes,
                usage:GPUBufferUsage.STORAGE|GPUBufferUsage.VERTEX|GPUBufferUsage.COPY_SRC});
            this.rows?.destroy();
            this.rows=next;
            this.cache=null;
        }
        // Four indirect arguments, one total per 128-command block and
        // a per-command offset. At most 8,192 candidates reach this point.
        const needed=16+64*4+4*p.batches;
        if(!this.args||this.args.size<needed){
            const next=d.createBuffer({label:"visibility draw",size:2**Math.ceil(Math.log2(needed)),
                usage:GPUBufferUsage.STORAGE|GPUBufferUsage.INDIRECT|GPUBufferUsage.COPY_SRC});
            this.args?.destroy();
            this.args=next;
            this.cache=null;
        }
        return null;
    }
    bind(p){
        const b=this.host.geometryJobs.buffers,rows=this.visibility.rows,c=this.cache;
        if(c&&c.rows===rows&&c.commands===b.commands&&c.batches===b.batches&&c.n===p.batches)
            return c;
        const buffers={10:rows,23:b.batches,24:b.commands,25:this.rows,26:this.args};
        const group=(pipeline,...slots)=>this.host.gpu.createBindGroup({
            layout:pipeline.getBindGroupLayout(0),entries:slots.map(binding=>({binding,
                resource:{buffer:buffers[binding],size:binding===23?16*p.batches:undefined}}))});
        return this.cache={rows,commands:b.commands,batches:b.batches,n:p.batches,
            plan:group(this.plan,23,24,26),
            emit:group(this.emit,10,23,24,25,26)};
    }
    encode(p){
        let binding;
        try{
            this.reason=this.reserve(p);
            if(this.reason)return;
            binding=this.bind(p);
        }catch(error){
            this.reason=String(error.message||error);
            return;
        }
        const descriptor={label:"pack visibility"};
// @if profiling
        this.host.profileTimer?.stamp(descriptor);
// @end
        const pass=this.host.encoder.beginComputePass(descriptor);
        pass.setPipeline(this.plan);
        pass.setBindGroup(0,binding.plan);
        pass.dispatchWorkgroups(Math.ceil(p.batches/128));
        pass.setPipeline(this.emit);
        pass.setBindGroup(0,binding.emit);
        pass.dispatchWorkgroups(p.batches);
        pass.end();
        this.active=true;
    }
    draw(pass){
        pass.setVertexBuffer(0,this.rows);
        pass.drawIndirect(this.args,0);
    }
    stats(){
        return {enabled:this.enabled,active:this.active,reason:this.reason,
            layoutReused:this.reused,layoutBytes:this.saved?.words.byteLength??0,
            workspaceBytes:(this.rows?.size??0)+(this.args?.size??0)};
    }
}
