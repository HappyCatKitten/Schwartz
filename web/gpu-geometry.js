// Optional WebGPU primary geometry pass. Both dispatches and all indirect
// draws share the normal frame encoder. The only readback is read(), called
// explicitly by an inspector or test after the frame has been submitted.
class GpuGeometryJobs {
    constructor(host){
        this.host=host;
        this.enabled=true;
        this.current=this.pending=null;
        this.buffers=Object.create(null);
        this.bindings=[];
        this.groups=new Uint32Array(0);
        this.bytes=this.rejected=0;
        this.reason=null;
        this.disposed=false;
        this.diagnostic=null;
    }
    async prepare(module){
        const pipeline=entryPoint=>this.host.gpu.createComputePipelineAsync({
            label:entryPoint,layout:"auto",compute:{module,entryPoint}
        });
        [this.classify,this.assemble]=await Promise.all([
            pipeline("classifyPages"),pipeline("assemblePages")
        ]);
    }
    setEnabled(enabled){
        if(!enabled)this.current=this.pending=null;
        this.enabled=enabled;
        this.reason=null;
    }
    reserve(name,count,stride,flags=0){
        let buffer=this.buffers[name];
        if(!buffer||buffer.size<count*stride){
            const size=stride*2**Math.ceil(Math.log2(count));
            const usage=GPUBufferUsage.STORAGE|flags;
            const next=this.host.gpu.createBuffer({label:"geometry "+name,size,usage});
            this.bytes+=size-(buffer?.size??0);
            buffer?.destroy();
            this.bindings=[];
            buffer=this.buffers[name]=next;
        }
        return buffer;
    }
    reject(reason){
        this.reason=reason;
        this.rejected++;
        return 0;
    }
    // Called while Rust is still gathering the main draw list. A zero return
    // instructs Rust to submit a complete ordinary indexed list instead.
    stage(views,nv,nodes,nn,batches,nb,triangles){
        this.pending=null;
        if(!this.enabled||this.disposed)return 0;
        if(!nv&&!nn&&!nb){this.reason=null;return 1;}
        if(nv<1||nv>8192||nn<1||nn>8192||nb<1||nb>nn)
            return this.reject("Geometry job limit");
        const h=this.host, d=h.gpu;
        try{
            const memory=h.memory.buffer;
            const sourceBytes=(new Uint32Array(memory,views,8)[4]+nv)*80;
            if(sourceBytes>d.limits.maxStorageBufferBindingSize)
                return this.reject("Instance storage limit");
            const groups=new Uint32Array(memory,batches,nb*4);
            let expected=0;
            for(let j=0;j<groups.length;j+=4){
                const mesh=h.meshes[groups[j]],count=groups[j+3];
                if(groups[j+2]!==expected||count<1||count>32||!mesh?.vertices||
                    !mesh.indices||mesh.indices.size<groups[j+1]*4)
                    return this.reject("Missing or incomplete resident geometry");
                expected+=count;
            }
            if(expected!==nn)return this.reject("Inconsistent page count");
            if(this.groups.length<groups.length)
                this.groups=new Uint32Array(4*2**Math.ceil(Math.log2(nb)));
            this.groups.set(groups);
            const upload=(name,p,count,stride)=>{
                const buffer=this.reserve(name,count,stride,GPUBufferUsage.COPY_DST);
                d.queue.writeBuffer(buffer,0,new Uint8Array(memory,p,count*stride));
            };
            upload("views",views,nv,32);
            upload("nodes",nodes,nn,48);
            upload("batches",batches,nb,16);
            const prior=this.current;
            const slot=prior?.slot===0?1:0;
            const state=this.reserve("state"+slot,nn,16,GPUBufferUsage.COPY_SRC);
            this.reserve("compacted",nn,80,GPUBufferUsage.VERTEX);
            this.reserve("commands",nb,24,GPUBufferUsage.INDIRECT|GPUBufferUsage.COPY_SRC);
            const old=prior?.state??this.reserve("empty",1,16);
            this.pending={views:nv,candidates:nn,batches:nb,triangleLimit:triangles>>>0,
                sourceBytes,slot,state,old,oldCount:prior?.candidates??1,drawn:false};
            this.reason=null;
            return 1;
        }catch(error){
            return this.reject(String(error.message||error));
        }
    }
    bind(p){
        const h=this.host,b=this.buffers;
        const {slot,state,old,oldCount,views,candidates,batches,sourceBytes}=p;
        const cached=this.bindings[slot];
        if(cached&&cached.old===old&&cached.oldCount===oldCount&&cached.views===views&&
            cached.candidates===candidates&&cached.batches===batches&&cached.sourceBytes===sourceBytes&&
            cached.instances===h.instances&&cached.globals===h.globals)return cached;
        const group=(pipeline,items)=>h.gpu.createBindGroup({
            layout:pipeline.getBindGroupLayout(0),
            entries:items.map(([binding,buffer,size])=>({binding,resource:{buffer,size}}))
        });
        const shared=[[1,b.views,views*32],[2,b.nodes,candidates*48],
            [5,state,candidates*16],[6,h.instances,sourceBytes]];
        return this.bindings[slot]={
            old,oldCount,views,candidates,batches,sourceBytes,instances:h.instances,globals:h.globals,
            classify:group(this.classify,[[0,h.globals],...shared,[4,old,oldCount*16]]),
            assemble:group(this.assemble,[...shared,[3,b.batches,batches*16],
                [7,b.compacted,candidates*80],[8,b.commands,batches*24]])
        };
    }
    encode(){
        const p=this.current=this.pending;
        this.pending=null;
        if(!p)return;
        const h=this.host;
        p.frame=h.frames+1;
        const bindings=this.bind(p);
        const descriptor={label:"virtual geometry"};
// @if profiling
        h.profileTimer?.stamp(descriptor);
// @end
        const pass=h.encoder.beginComputePass(descriptor);
        pass.setPipeline(this.classify);
        pass.setBindGroup(0,bindings.classify);
        pass.dispatchWorkgroups(Math.ceil(p.candidates/64));
        // A separate dispatch gives every invocation a complete immutable
        // classification, including parents in other workgroups.
        pass.setPipeline(this.assemble);
        pass.setBindGroup(0,bindings.assemble);
        pass.dispatchWorkgroups(Math.ceil(p.batches/64));
        pass.end();
    }
    draw(){
        const p=this.current;
        if(!p)throw new Error("Missing geometry dispatch for indirect draw.");
        // One marker per physical draw keeps the engine counters accurate.
        // Submit them together and restore the ordinary transform stream.
        if(p.drawn)return;
        p.drawn=true;
        const h=this.host,pass=h.open,b=this.buffers;
        let last=null;
        for(let i=0;i<p.batches;i++){
            const offset=i*4,mesh=h.meshes[this.groups[offset]];
            if(mesh!==last){
                pass.setVertexBuffer(0,mesh.vertices);
                pass.setIndexBuffer(mesh.indices,"uint32");
                last=mesh;
            }
            pass.setVertexBuffer(1,b.compacted,this.groups[offset+2]*80,this.groups[offset+3]*80);
            pass.drawIndexedIndirect(b.commands,i*24);
        }
        pass.setVertexBuffer(1,h.instances);
        h.triangles+=p.triangleLimit;
    }
    stats(){
        const p=this.current;
        return {enabled:this.enabled,active:!!p,frame:p?.frame??null,views:p?.views??0,
            candidates:p?.candidates??0,indirectCalls:p?.batches??0,triangleLimit:p?.triangleLimit??0,
            uploadBytes:p?p.views*32+p.candidates*48+p.batches*16:0,
            workspaceBytes:this.bytes,rejected:this.rejected,reason:this.reason};
    }
    async read(){
        const p=this.current;
        if(this.disposed||!p?.drawn)return null;
        if(this.diagnostic)throw new Error("A geometry readback is already pending.");
        const {gpu}=this.host;
        const summary=this.stats(),groups=this.groups.slice(0,p.batches*4);
        const argsBytes=p.batches*24;
        const size=argsBytes+p.candidates*16;
        const copy=this.diagnostic=gpu.createBuffer({label:"geometry diagnostics",size,
            usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
        try{
            const encoder=gpu.createCommandEncoder();
            encoder.copyBufferToBuffer(this.buffers.commands,0,copy,0,argsBytes);
            encoder.copyBufferToBuffer(p.state,0,copy,argsBytes,size-argsBytes);
            gpu.queue.submit([encoder.finish()]);
            await copy.mapAsync(GPUMapMode.READ);
            if(this.disposed)return null;
            const data=new Uint32Array(copy.getMappedRange());
            const commands=[],nodes=[];
            let pages=0,triangles=0,nonempty=0,culled=0,splits=0;
            for(let i=0;i<p.batches;i++){
                const base=i*6;
                const count=data[base+1],indices=data[base],mask=data[base+5];
                const first=groups[i*4+2],capacity=groups[i*4+3];
                commands.push({handle:groups[i*4],first,capacity,indices,count,mask,
                    firstIndex:data[base+2],baseVertex:data[base+3]|0,firstInstance:data[base+4]});
                pages+=count;
                triangles+=count*indices/3;
                if(count)nonempty++;
                for(let j=0;j<capacity;j++){
                    const k=p.batches*6+(first+j)*4;
                    const key=data[k],flags=data[k+3];
                    const visible=!!(flags&1),split=!!(flags&2);
                    nodes.push({slot:key>>>18,page:key&0x3ffff,object:data[k+1],generation:data[k+2],
                        visible,split,terminal:!!(flags&4),prior:!!(flags&8),
                        depth:(flags>>>4)&63,parent:(flags>>>10)-1,selected:!!((mask>>>j)&1)});
                    if(!visible)culled++;
                    if(split)splits++;
                }
            }
            return {...summary,pages,triangles,nonempty,culled,splits,commands,nodes};
        }catch(error){
            if(this.disposed)return null;
            throw error;
        }finally{
            copy.destroy();
            this.diagnostic=null;
        }
    }
    dispose(){
        if(this.disposed)return;
        this.disposed=true;
        this.setEnabled(false);
        this.diagnostic?.destroy();
        for(const buffer of Object.values(this.buffers))buffer.destroy();
        this.buffers=Object.create(null);
        this.groups=new Uint32Array(0);
        this.bindings=[];
        this.classify=this.assemble=null;
        this.bytes=0;
    }
}
