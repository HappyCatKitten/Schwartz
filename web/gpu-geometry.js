// Optional WebGPU primary geometry pass. The compute passes and all indirect
// draws share the normal frame encoder. Diagnostic read() stays independent
// of the optional asynchronous refinement hints.
class GpuGeometryJobs {
    constructor(host){
        this.host=host;
        this.enabled=true;
        this.hierarchicalZ=false;
        this.current=this.pending=null;
        this.buffers=Object.create(null);
        this.bindings=[];
        this.groups=new Uint32Array(0);
        this.bytes=this.rejected=0;
        this.reason=null;
        this.disposed=false;
        this.diagnostic=null;
// @if geometry_residency
        this.retained=null;
        this.retain=false;
        this.hits=this.misses=0;
// @end
// @if geometry_feedback
        this.feedback=new GeometryFeedback(this);
// @end
// @if geometry_traversal
        this.traversal=new GeometryTraversal(this);
// @end
    }
    async prepare(module){
        const pipeline=entryPoint=>this.host.library.request({
            label:entryPoint,layout:"auto",compute:{module,entryPoint}
        });
        [this.classify,this.assemble,this.tiles,this.sectors,this.filter]=await Promise.all([
            pipeline("classifyPages"),pipeline("assemblePages"),
            pipeline("depthTiles"),pipeline("depthSectors"),pipeline("occludePages")
        ]);
// @if geometry_feedback
        this.feedback.pipeline=await pipeline("requestPages");
// @end
// @if geometry_traversal
        [this.traversal.pipeline,this.assembleGroups,this.occludeInstances,this.occludeGroups]=await Promise.all([
            pipeline("traversePages"),pipeline("assembleGroups"),pipeline("occludeInstances"),pipeline("occludeGroups")
        ]);
// @end
    }
// @if geometry_feedback
    invalidatePlans(reuse=false){
        this.feedback.invalidate();
// @if geometry_traversal
        this.traversal.invalidate(reuse);
// @end
    }
// @end
    setEnabled(enabled,hierarchicalZ=false){
// @if geometry_residency
        if(!enabled)this.retained=null;
// @end
// @if geometry_feedback
        if(enabled!==this.enabled||hierarchicalZ!==this.hierarchicalZ)this.invalidatePlans();
// @end
        this.hierarchicalZ=enabled&&hierarchicalZ;
        if(!this.hierarchicalZ&&this.pyramid)this.releaseDepth();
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
// @if geometry_residency
        this.retained=null;
// @end
        if(nv<1||nv>8192||nn<1||nn>8192||nb<1||nb>nn)
            return this.reject("Geometry job limit");
        const h=this.host, d=h.gpu;
        try{
            const memory=h.memory.buffer;
            const sourceBytes=(new Uint32Array(memory,views,8)[4]+nv)*80;
            if(sourceBytes>d.limits.maxStorageBufferBindingSize)
                return this.reject("Instance storage limit");
            const groups=new Uint32Array(memory,batches,nb*4);
            let expected=0,deformed=false;
            for(let j=0;j<groups.length;j+=4){
                const mesh=h.meshes[groups[j]],count=groups[j+3];
                if(groups[j+2]!==expected||count<1||count>32||!mesh?.vertices||
                    !mesh.indices||mesh.indices.size<groups[j+1]*4)
                    return this.reject("Missing or incomplete resident geometry");
                if(mesh.deformed)deformed=true;
                expected+=count;
            }
            if(expected!==nn)return this.reject("Inconsistent page count");
            if(this.groups.length<groups.length)
                this.groups=new Uint32Array(4*2**Math.ceil(Math.log2(nb)));
            this.groups.set(groups);
// @if visibility_buffer
            if(h.visibility.enabled)h.visibility.identify(new Uint32Array(memory,nodes,nn*12),groups);
// @end
            const upload=(name,p,count,stride)=>{
                const buffer=this.reserve(name,count,stride,GPUBufferUsage.COPY_DST);
                d.queue.writeBuffer(buffer,0,new Uint8Array(memory,p,count*stride));
            };
            upload("views",views,nv,32);
            upload("nodes",nodes,nn,48);
            upload("batches",batches,nb,16);
            this.schedule(nv,nn,nb,triangles,sourceBytes,deformed);
// @if geometry_residency
            if(this.retain){
                this.retained=this.pending;
// @if visibility_buffer
                this.retained.logical=h.visibility.enabled?h.visibility.logical:null;
// @end
                this.misses++;
                return 2;
            }
// @end
            return 1;
        }catch(error){
            return this.reject(String(error.message||error));
        }
    }
    schedule(nv,nn,nb,triangles,sourceBytes,deformed){
        const prior=this.current;
        const slot=prior?.slot===0?1:0;
        const state=this.reserve("state"+slot,nn,16,GPUBufferUsage.COPY_SRC);
        this.reserve("compacted",nn,80,GPUBufferUsage.VERTEX);
        this.reserve("commands",nb,24,GPUBufferUsage.INDIRECT|GPUBufferUsage.COPY_SRC);
        const old=prior?.state??this.reserve("empty",1,16);
        this.pending={deformed,views:nv,candidates:nn,batches:nb,triangleLimit:triangles>>>0,
            sourceBytes,slot,state,old,oldCount:prior?.candidates??1,drawn:false};
        this.reason=null;
    }
// @if geometry_residency
    setResidency(enabled){
        if(enabled!==this.retain)this.retained=null;
        this.retain=enabled;
    }
    // Rust compared the full terminal list and placement keys. A missing
    // host table rejects this hint and forces full staging before drawing.
    reuse(ptr,first,count){
        const p=this.retained,h=this.host;
        this.retained=null;
        if(!p||p!==this.current||!p.drawn||this.pending||!this.enabled||!this.retain||
            this.disposed||!Number.isInteger(first)||!Number.isInteger(count)||first<0||count<0||
            first+count>p.views||(!count&&first!==0))return 0;
// @if visibility_buffer
        if(p.logical!==(h.visibility.enabled?h.visibility.logical:null))return 0;
// @end
        try{
            let source=p.sourceBytes;
            if(count){
                const memory=h.memory.buffer;
                if(!first){
                    source=(new Uint32Array(memory,ptr,8)[4]+p.views)*80;
                    if(source>h.gpu.limits.maxStorageBufferBindingSize)return 0;
                }
                h.gpu.queue.writeBuffer(this.buffers.views,first*32,new Uint8Array(memory,ptr,count*32));
            }
            this.schedule(p.views,p.candidates,p.batches,p.triangleLimit,source,p.deformed);
            this.retained=this.pending;
            this.pending.changed=count;
// @if visibility_buffer
            this.pending.logical=p.logical;
// @end
            this.hits++;
            return 1;
        }catch{return 0}
    }
// @end
    bind(p){
        const h=this.host,b=this.buffers;
        const {slot,state,old,oldCount,views,candidates,batches,sourceBytes}=p;
        const cached=this.bindings[slot];
        let assembly=this.assemble;
// @if geometry_traversal
        if(p.parallelAssembly)assembly=this.assembleGroups;
// @end
        if(cached&&cached.assembly===assembly&&cached.old===old&&cached.oldCount===oldCount&&cached.views===views&&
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
            assembly,assemble:group(assembly,[...shared,[3,b.batches,batches*16],
                [7,b.compacted,candidates*80],[8,b.commands,batches*24]])
        };
    }
    encode(){
        const p=this.current=this.pending;
        this.pending=null;
        if(!p)return;
        const h=this.host;
        p.frame=h.frames+1;
// @if geometry_traversal
        // Sparse cuts keep the scalar kernel. A group owns a shared page
        // batch only when there are at least four placements on average.
        p.parallelAssembly=this.traversal.grouped&&p.candidates>=4*p.batches;
// @end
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
        pass.setPipeline(bindings.assembly);
        pass.setBindGroup(0,bindings.assemble);
        pass.dispatchWorkgroups(p.parallelAssembly?p.batches:Math.ceil(p.batches/64));
        pass.end();
    }
    releaseDepth(){
// @if render_graph
// @if hierarchical_reflections
        if(!this.sharedDepth)this.pyramid?.destroy();
        this.sharedDepth=false;
        this.pyramidBytes=0;
// @else
        this.pyramid?.destroy();
// @end
// @else
        this.pyramid?.destroy();
// @end
        this.pyramid=this.pyramidGroups=null;
        for(const slot of this.bindings)if(slot)slot.filter=slot.tree=null;
    }
    depthBindings(p,target){
        const h=this.host,d=h.gpu,b=this.buffers;
        const x=Math.ceil(target.width/32),y=Math.ceil(target.height/32);
        const cols=Math.ceil(x/8),rows=Math.ceil(y/8);
        const size=(x*y+cols*rows)*85*4;
        if(size>d.limits.maxStorageBufferBindingSize||size>d.limits.maxBufferSize)return null;
// @if render_graph
// @if hierarchical_reflections
        const lane=h.renderGraph.depthBuffer(size);
        if(lane!==this.pyramid&&(lane||this.sharedDepth)){
            this.releaseDepth();
            this.pyramid=lane;
            this.sharedDepth=!!lane;
        }
        this.pyramidBytes=size;
// @end
// @end
        if(!this.pyramid||this.pyramid.size<size){
            this.releaseDepth();
            this.pyramid=d.createBuffer({label:"geometry max depth",size,usage:GPUBufferUsage.STORAGE});
        }
        const group=(pipeline,entries)=>d.createBindGroup({
            layout:pipeline.getBindGroupLayout(0),
            entries:entries.map(([binding,resource])=>({binding,resource}))
        });
        const depth=target.depth;
        // The shader uses arrayLength for bounds checks. Always bind the
        // exact pyramid span even when borrowing a larger physical buffer.
        const data={buffer:this.pyramid,size};
        let maps=this.pyramidGroups;
        if(!maps||maps.depth!==depth){
            for(const slot of this.bindings)if(slot)slot.filter=slot.tree=null;
            const bindings=[[9,depth],[10,data]];
            maps=this.pyramidGroups={depth,x,y,cols,rows,tiles:group(this.tiles,bindings),
                sectors:group(this.sectors,bindings)};
        }
        // The regular cache also checks all page counts, instance buffers
        // and globals. Its lifetime ends whenever a page buffer is replaced.
        const current=this.bind(p);
        if(current.filter&&!this.traversal?.grouped)
            return {maps,filter:current.filter,early:h.group("earlyGeometry")};
        const inputs=[[0,{buffer:h.globals}],
            [2,{buffer:b.nodes,size:p.candidates*48}],[3,{buffer:b.batches,size:p.batches*16}],
            [5,{buffer:p.state,size:p.candidates*16}],[7,{buffer:b.compacted,size:p.candidates*80}],
            [8,{buffer:b.commands,size:p.batches*24}],[10,data]];
// @if geometry_traversal
        if(this.traversal.grouped&&p.candidates>=2*p.views){
            this.traversal.ensure("rootMask",p.views*4);
            const buffer=this.traversal.rootMask;
            if(current.tree?.buffer!==buffer){
                const mask=[113,{buffer,size:p.views*4}];
                current.tree={buffer,filter:group(this.occludeGroups,[...inputs,mask]),
                    roots:group(this.occludeInstances,[[0,{buffer:h.globals}],[1,{buffer:b.views,size:p.views*32}],
                        [2,{buffer:b.nodes,size:p.candidates*48}],[5,{buffer:p.state,size:p.candidates*16}],
                        [6,{buffer:h.instances,size:p.sourceBytes}],[10,data],mask])};
            }
            return {maps,...current.tree,early:h.group("earlyGeometry")};
        }
// @end
        current.filter??=group(this.filter,inputs);
        return {maps,filter:current.filter,early:h.group("earlyGeometry")};
    }
    // Draw only a bounded subset of this frame's actual opaque geometry.
    // The full-resolution G-buffer depth is scratch until the main clear.
    // No approximated boxes, historical depth, or previous poses can hide a page.
    occlude(cmd,target){
        const p=this.current,h=this.host;
        if(!p||p.drawn||!this.hierarchicalZ)return;
        if(!target?.depth){p.depthSkip="No primary depth";return;}
        if(p.deformed){p.depthSkip="Unbounded vertex displacement";return;}
        const budget=Math.min(32768,Math.max(12,Math.floor(p.triangleLimit/4)));
        const jobs=this.seedJobs??=new Int32Array(64);
        let count=0,cost=0;
        for(let i=0;i<cmd.length&&count<jobs.length;i+=5){
            if(cmd[i]===0xffffffff)continue;
            const triangles=cmd[i+2]*cmd[i+3]/3;
            if(triangles>0&&cost+triangles<=budget){
                jobs[count++]=i;
                cost+=triangles;
            }
        }
        // Small, separately batched virtual solids can seed an all-streamed
        // scene. Replay the GPU-selected mask only, never an unselected LOD.
        let pages=0;
        for(let i=0;p.batches>1&&i<p.batches&&count<jobs.length&&pages<8;i++){
            const offset=i*4;
            const triangles=this.groups[offset+1]*this.groups[offset+3]/3;
            if(triangles<=1024&&cost+triangles<=budget){
                jobs[count++]=~i;
                cost+=triangles;
                pages++;
            }
        }
        if(!count){p.depthSkip="No affordable occluders";return;}
        let bindings;
        try{
            bindings=this.depthBindings(p,target);
        }catch(error){
            p.depthSkip=String(error.message||error);
            return;
        }
        if(!bindings){p.depthSkip="Depth storage limit";return;}
        const {early,maps,filter}=bindings;
        const pass=h.encoder.beginRenderPass({label:"geometry early depth",colorAttachments:[],
            depthStencilAttachment:{view:target.depth,depthClearValue:1,depthLoadOp:"clear",depthStoreOp:"store"}});
        pass.setPipeline(h.pipelines.earlyGeometry);
        pass.setBindGroup(0,early);
        pass.setVertexBuffer(1,h.instances);
        for(let j=0;j<count;j++){
            const i=jobs[j];
            if(i<0){this.indirect(pass,~i);continue;}
            const mesh=h.meshes[cmd[i]];
            pass.setVertexBuffer(0,mesh.vertices);
            pass.setIndexBuffer(mesh.indices,"uint32");
            pass.drawIndexed(cmd[i+3],cmd[i+2],cmd[i+4],0,cmd[i+1]);
        }
        pass.end();
        const compute=h.encoder.beginComputePass({label:"geometry hierarchical Z"});
        compute.setPipeline(this.tiles);
        compute.setBindGroup(0,maps.tiles);
        compute.dispatchWorkgroups(maps.x,maps.y);
        compute.setPipeline(this.sectors);
        compute.setBindGroup(0,maps.sectors);
        compute.dispatchWorkgroups(maps.cols,maps.rows);
// @if geometry_traversal
        if(bindings.roots){
            compute.setPipeline(this.occludeInstances);
            compute.setBindGroup(0,bindings.roots);
            compute.dispatchWorkgroups(Math.ceil(p.candidates/64));
            compute.setPipeline(this.occludeGroups);
            p.instanceDepth=true;
        }else
// @end
        compute.setPipeline(this.filter);
        compute.setBindGroup(0,filter);
        compute.dispatchWorkgroups(p.batches);
        compute.end();
        p.earlyCalls=count;
        p.earlyTriangleLimit=cost;
// @if geometry_traversal
        p.virtualSeeds=pages;
// @end
    }
    indirect(pass,i,last=null){
        const offset=i*4,mesh=this.host.meshes[this.groups[offset]];
        if(mesh!==last){
            pass.setVertexBuffer(0,mesh.vertices);
            pass.setIndexBuffer(mesh.indices,"uint32");
        }
        pass.setVertexBuffer(1,this.buffers.compacted,this.groups[offset+2]*80,this.groups[offset+3]*80);
        pass.drawIndexedIndirect(this.buffers.commands,i*24);
        return mesh;
    }
    draw(){
        const p=this.current;
        if(!p)throw new Error("Missing geometry dispatch for indirect draw.");
        // One marker per physical draw keeps the engine counters accurate.
        // Submit them together and restore the ordinary transform stream.
        if(p.drawn)return;
        p.drawn=true;
        const h=this.host,pass=h.open;
        let last=null;
        for(let i=0;i<p.batches;i++)last=this.indirect(pass,i,last);
        pass.setVertexBuffer(1,h.instances);
        h.triangles+=p.triangleLimit;
    }
    stats(){
        const p=this.current;
        // A shared workspace is owned by the reflection hierarchy.
        let workspaceBytes=this.bytes+(this.sharedDepth?0:this.pyramid?.size??0);
// @if geometry_feedback
        const feedback=this.feedback.stats();
        workspaceBytes+=feedback.workspaceBytes;
// @end
// @if geometry_traversal
        const traversal=this.traversal.stats();
        workspaceBytes+=traversal.workspaceBytes;
// @end
        return {enabled:this.enabled,active:!!p,frame:p?.frame??null,views:p?.views??0,
// @if geometry_traversal
            traversal,
// @end
// @if geometry_feedback
            feedback,
// @end
            candidates:p?.candidates??0,indirectCalls:p?.batches??0,triangleLimit:p?.triangleLimit??0,
// @if geometry_residency
            residency:{enabled:this.retain,reused:p?.changed!==undefined,hits:this.hits,misses:this.misses,
                changedViews:p?.changed??p?.views??0},
            uploadBytes:p?.changed!==undefined?p.changed*32:p?p.views*32+p.candidates*48+p.batches*16:0,
// @else
            uploadBytes:p?p.views*32+p.candidates*48+p.batches*16:0,
// @end
            hierarchicalZ:this.hierarchicalZ,depthActive:!!p?.earlyCalls,depthSkip:p?.depthSkip??null,
            earlyCalls:p?.earlyCalls??0,earlyTriangleLimit:p?.earlyTriangleLimit??0,
            depthBytes:this.sharedDepth?this.pyramidBytes:this.pyramid?.size??0,workspaceBytes,
            rejected:this.rejected,reason:this.reason};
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
// @if geometry_traversal
            const blocked=new Set();
            let skippedDepthTests=0;
// @end
            let pages=0,triangles=0,nonempty=0,culled=0,splits=0,occluded=0,occludedTriangles=0;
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
                    const visible=!!(flags&1),split=!!(flags&2),hidden=!!(flags>>>31);
                    if(hidden){occluded++;occludedTriangles+=indices/3;}
                    nodes.push({slot:key>>>18,page:key&0x3ffff,object:data[k+1],generation:data[k+2],
                        visible,split,terminal:!!(flags&4),prior:!!(flags&8),
                        depth:(flags>>>4)&63,parent:((flags>>>10)&0x3fff)-1,occluded:hidden,selected:!!((mask>>>j)&1)});
// @if geometry_traversal
                    if(flags&0x40000000){
                        blocked.add((key>>>18)*4294967296+data[k+1]);
                        skippedDepthTests++;
                    }
// @end
                    if(!visible)culled++;
                    if(split)splits++;
                }
            }
// @if geometry_traversal
            summary.traversal.blockedInstances=blocked.size;
            summary.traversal.skippedDepthTests=skippedDepthTests;
// @end
            return {...summary,pages,triangles,nonempty,culled,splits,occluded,occludedTriangles,commands,nodes};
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
// @if geometry_feedback
        this.feedback.setEnabled(false);
// @end
// @if geometry_traversal
        this.traversal.setEnabled(false);
// @end
        for(const buffer of Object.values(this.buffers))buffer.destroy();
        this.buffers=Object.create(null);
        this.groups=new Uint32Array(0);
        this.bindings=[];
        this.classify=this.assemble=this.tiles=this.sectors=this.filter=null;
// @if geometry_traversal
        this.assembleGroups=this.occludeInstances=this.occludeGroups=null;
// @end
        this.bytes=0;
    }
}
