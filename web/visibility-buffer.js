// Optional WebGPU primary visibility pass. The selection, depth hierarchy,
// shadow, motion and residency decisions still belong to GpuGeometryJobs.
// Hardware draws only identities here. A single subsequent material resolve
// shares its attachments and depth buffer with the ordinary solid pass.
class VisibilityBuffer {
    constructor(host){
        this.host=host;
        const limits=host.gpu.limits;
        this.limit=Math.min(64*1024*1024,limits.maxStorageBufferBindingSize,limits.maxBufferSize);
        this.cache=new Map();
        this.revision=0;
        this.enabled=false;
// @if visibility_batching
        this.batching=new VisibilityBatching(this);
// @end
// @if micro_raster
        this.micro=new MicroTriangles(this);
// @end
        this.reset();
    }
    prepare(module,pipeline){
        pipeline("visibilityId",{
            vertex:{module,entryPoint:"visibilityId",buffers:[{arrayStride:16,stepMode:"instance",
                attributes:[{shaderLocation:0,format:"uint32x4",offset:0}]}]},
            fragment:{module,entryPoint:"visibilityStore",targets:[{format:"rg32uint"}]},
            depthStencil:{format:"depth24plus",depthWriteEnabled:true,depthCompare:"less"}
        });
        pipeline("visibilityMaterial",{
            vertex:{module,entryPoint:"fullScreen"},
            fragment:{module,entryPoint:"visibilityMaterial",
// @if layer_target
                targets:Array.from({length:4},()=>({format:"rgba8unorm"}))},
// @else
                targets:Array.from({length:3},()=>({format:"rgba8unorm"}))},
// @end
            depthStencil:{format:"depth24plus",depthWriteEnabled:false,depthCompare:"always"}
        });
// @if visibility_batching
        const packed=this.batching.prepare(module);
// @if micro_raster
        return Promise.all([packed,this.micro.prepare(module,pipeline)]);
// @else
        return packed;
// @end
// @else
// @if micro_raster
        return this.micro.prepare(module,pipeline);
// @end
// @end
    }
    reset(){
// @if visibility_batching
        this.batching.reset();
// @end
// @if micro_raster
        this.micro.reset();
// @end
        this.active=false;
        this.reason=this.enabled?"No GPU page list":null;
        this.copied=this.pages=this.upload=this.used=0;
    }
    invalidate(){
        delete this.host.bindings.visibilityId;
        delete this.host.bindings.visibilityMaterial;
    }
    setEnabled(enabled){
        if(this.enabled===enabled)return;
        this.enabled=enabled;
        this.reset();
        if(enabled)return;
        this.invalidate();
        this.cache.clear();
// @if visibility_batching
        this.batching.release();
// @end
// @if micro_raster
        this.micro.release();
// @end
        this.atlas?.destroy();
        this.rows?.destroy();
        this.ids?.destroy();
        this.atlas=this.rows=this.compacted=this.ids=this.view=this.map=this.logical=null;
    }
    identify(nodes,groups){
        // Rust groups only identical logical pages together. Snapshot one
        // key per group while the Wasm borrow still exists. Zero means sky.
        const n=groups.length/4;
        if(!this.logical||this.logical.length<n)this.logical=new Uint32Array(2**Math.ceil(Math.log2(n)));
        for(let i=0;i<n;i++)this.logical[i]=nodes[groups[4*i+2]*12+10]+1;
    }
    bind(bind,resolve){
        bind(8,{buffer:this.atlas});
        bind(9,{buffer:this.compacted});
        if(resolve){
            bind(10,{buffer:this.rows});
            bind(11,this.view);
        }
    }
    // Standard WebGPU doesn't require bindless buffers. Mirror only resident
    // alternatives admitted by the planner into a bounded storage buffer.
    // Reuse live byte ranges by physical handle, re-copying on *any* upload,
    // including replacement by a smaller mesh in the same GPU allocation.
    reserve(cmd,target,p){
        const h=this.host,jobs=h.geometryJobs,d=h.gpu,groups=jobs.groups;
        if(!target?.depth||target.width*target.height>16777216)return "Visibility target limit";
        if(cmd.length<p.batches*5)return "Incomplete solid list";
        let size=0,growth=0,previous=-1;
        for(let i=0;i<p.batches;i++){
            // Keep the exact depth-tie order of the normal indexed path.
            if(cmd[i*5]!==0xffffffff)return "Direct draws precede page list";
            const handle=groups[4*i],m=h.meshes[handle],indices=groups[4*i+1];
            if(!m?.vertexBytes||m.vertexBytes%48||m.indexBytes!==indices*4||
                !indices||indices%3||indices>3*65536||!this.logical?.[i])return "Unsupported page";
            if(previous===handle)continue;
            previous=handle;
            const bytes=m.vertexBytes+m.indexBytes;
            size+=bytes;
            if((this.cache.get(handle)?.capacity??0)<bytes)growth+=bytes;
        }
        if(size>this.limit)return "Page storage limit";
        if(!this.atlas||size>this.atlas.size){
            const next=d.createBuffer({label:"visibility pages",size:Math.min(this.limit,2**Math.ceil(Math.log2(size))),
                usage:GPUBufferUsage.STORAGE|GPUBufferUsage.COPY_DST});
            this.atlas?.destroy();
            this.atlas=next;
            this.end=0;
            this.cache.clear();
            this.invalidate();
        }else if(this.end+growth>this.atlas.size){
            // Holes and evicted handles never grow the allocation. Repack
            // this frame's working set only if fresh append space runs out.
            this.end=0;
            this.cache.clear();
        }
        if(!this.rows||this.rows.size<16*p.candidates){
            const size=16*2**Math.ceil(Math.log2(p.candidates));
            const next=d.createBuffer({label:"visibility rows",size,
                usage:GPUBufferUsage.STORAGE|GPUBufferUsage.VERTEX|GPUBufferUsage.COPY_DST});
            this.map=new Uint32Array(size/4);
            this.rows?.destroy();
            this.rows=next;
            this.invalidate();
        }
        if(!this.ids||this.ids.width!==target.width||this.ids.height!==target.height){
            const next=d.createTexture({label:"cluster triangle IDs",format:"rg32uint",
                size:[target.width,target.height],usage:GPUTextureUsage.RENDER_ATTACHMENT|
                    GPUTextureUsage.TEXTURE_BINDING|GPUTextureUsage.COPY_SRC});
            this.ids?.destroy();
            this.ids=next;
            this.view=next.createView();
            this.invalidate();
        }
        if(this.compacted!==jobs.buffers.compacted){
            this.compacted=jobs.buffers.compacted;
            this.invalidate();
        }
        this.used=size;
        return null;
    }
    populate(p){
        const h=this.host,groups=h.geometryJobs.groups,rows=this.map;
        let dirty=false,previous=-1;
        for(let i=0;i<p.batches;i++){
            const offset=i*4,handle=groups[offset],m=h.meshes[handle];
            const capacity=m.vertexBytes+m.indexBytes;
            let block=this.cache.get(handle);
            if(!block||block.capacity<capacity){
                block={offset:this.end,capacity};
                this.end+=capacity;
                this.cache.set(handle,block);
            }
            if(block.revision!==m.revision){
                h.encoder.copyBufferToBuffer(m.vertices,0,this.atlas,block.offset,m.vertexBytes);
                h.encoder.copyBufferToBuffer(m.indices,0,this.atlas,block.offset+m.vertexBytes,m.indexBytes);
                block.revision=m.revision;
                this.copied+=capacity;
            }
            if(previous!==handle)this.pages++;
            previous=handle;
            const vertex=block.offset/4,index=vertex+m.vertexBytes/4,logical=this.logical[i];
            const base=groups[offset+2],end=base+groups[offset+3];
            for(let j=base;j<end;j++){
                const k=4*j;
                if(rows[k]===vertex&&rows[k+1]===index&&rows[k+3]===logical)continue;
                rows[k]=vertex;
                rows[k+1]=index;
                rows[k+2]=j;
                rows[k+3]=logical;
                dirty=true;
            }
        }
        if(dirty){
            this.upload=16*p.candidates;
            h.gpu.queue.writeBuffer(this.rows,0,rows.buffer,0,this.upload);
        }
    }
    encode(cmd,target){
        const h=this.host,jobs=h.geometryJobs,p=jobs.current;
        let binding;
        try{
// @if visibility_batching
            const reused=this.batching.enabled&&this.batching.reuse(cmd,target,p);
            this.reason=reused?null:this.reserve(cmd,target,p);
// @else
            this.reason=this.reserve(cmd,target,p);
// @end
            if(this.reason)return;
            binding=h.group("visibilityId");
            h.group("visibilityMaterial");
// @if visibility_batching
            if(!reused){
                this.populate(p);
                this.batching.remember(p);
            }
// @else
            this.populate(p);
// @end
        }catch(error){
// @if visibility_batching
            this.batching.saved=null;
// @end
            this.cache.clear();
            this.end=0;
            this.map?.fill(0);
            this.reason=String(error.message||error);
            return;
        }
// @if micro_raster
        if(this.micro.enabled)this.micro.encode(cmd,target,p);
// @end
// @if visibility_batching
        if(this.batching.enabled)this.batching.encode(p);
// @end
        const descriptor={label:"visibility IDs",colorAttachments:[
            {view:this.view,loadOp:"clear",clearValue:[0,0,0,0],storeOp:"store"}],
            depthStencilAttachment:{view:target.depth,depthClearValue:1,depthLoadOp:"clear",depthStoreOp:"store"}};
// @if profiling
        h.profileTimer?.stamp(descriptor);
// @end
        const pass=h.encoder.beginRenderPass(descriptor);
        this.drawIds(pass,binding,p);
        pass.end();
        h.triangles+=p.triangleLimit;
        p.drawn=this.active=true;
    }
    drawIds(pass,binding,p){
// @if micro_raster
        if(this.micro.active)return this.micro.draw(pass);
// @end
        const h=this.host,jobs=h.geometryJobs;
        pass.setPipeline(h.pipelines.visibilityId);
        pass.setBindGroup(0,binding);
// @if visibility_batching
        if(this.batching.active)return this.batching.draw(pass);
// @end
        for(let i=0;i<p.batches;i++){
            const k=i*4;
            pass.setVertexBuffer(0,this.rows,jobs.groups[k+2]*16,jobs.groups[k+3]*16);
            // Indexed indirect's first four words are also valid nonindexed
            // arguments here. firstIndex, baseVertex and firstInstance are 0.
            pass.drawIndirect(jobs.buffers.commands,i*24);
        }
    }
    resolve(pass){
        const h=this.host;
        pass.setPipeline(h.pipelines.visibilityMaterial);
        pass.setBindGroup(0,h.group("visibilityMaterial"));
        pass.draw(3);
    }
    stats(){
        const p=this.active?this.host.geometryJobs.current:null;
        const width=this.ids?.width??0,height=this.ids?.height??0;
        const atlasBytes=this.atlas?.size??0,rowBytes=this.rows?.size??0,idBytes=8*width*height;
// @if visibility_batching
        const batching=this.batching.stats();
        return {enabled:this.enabled,active:!!p,frame:p?.frame??null,reason:this.reason,batching,
            indirectCalls:batching.active?1:p?.batches??0,resolveCalls:p?1:0,candidatePages:this.pages,
            pageBytes:this.used,copiedBytes:this.copied,uploadBytes:this.upload,
            width,height,idBytes,rowBytes,atlasBytes,workspaceBytes:idBytes+rowBytes+atlasBytes+batching.workspaceBytes};
// @else
        return {enabled:this.enabled,active:!!p,frame:p?.frame??null,reason:this.reason,
            indirectCalls:p?.batches??0,resolveCalls:p?1:0,candidatePages:this.pages,
            pageBytes:this.used,copiedBytes:this.copied,uploadBytes:this.upload,
            width,height,idBytes,rowBytes,atlasBytes,workspaceBytes:idBytes+rowBytes+atlasBytes};
// @end
    }
}
