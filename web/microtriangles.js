// Optional WebGPU software coverage for projected microtriangles. All work
// lists and decisions stay inside the frame encoder. The synchronous host
// sees only admission bounds. read() explicitly inspects a finished cut.
class MicroTriangles {
    constructor(visibility){
        this.visibility=visibility;
        this.host=visibility.host;
        this.enabled=false;
        this.buffers={};
        this.workspace=0;
        this.limit=96*1024*1024;
        this.template=new Uint32Array(20);
        for(const i of [1,5,9])this.template[i]=1;
        this.reset();
    }
    async prepare(module,pipeline){
        const d=this.host.gpu;
        if(d.limits.maxStorageBuffersPerShaderStage<8)return;
        const vertex={module,entryPoint:"retainedTriangle"};
        const fragment={module,entryPoint:"visibilityStore",targets:[{format:"rg32uint"}]};
        const depthStencil={format:"depth24plus",depthWriteEnabled:true,depthCompare:"less"};
        pipeline("microDepth",{vertex,depthStencil});
        pipeline("microHardware",{vertex,depthStencil,fragment});
        pipeline("microPixels",{depthStencil,fragment,primitive:{topology:"point-list"},
            vertex:{module,entryPoint:"exportMicroPixel",buffers:[{arrayStride:16,
                attributes:[{shaderLocation:0,format:"uint32x4",offset:0}]}]}});
        const compute=entryPoint=>d.createComputePipelineAsync({
            label:entryPoint,layout:"auto",compute:{module,entryPoint}});
        [this.plan,this.raster,this.choose,this.prefix,this.scatter]=await Promise.all(
            ["plan","raster","resolve","prefix","scatter"].map(name=>compute(name+"MicroTriangles")));
    }
    reset(){
        this.active=false;
        this.frame=null;
        this.earlyCalls=this.earlyTriangles=this.triangleLimit=0;
        this.reason=this.enabled?"No visibility pass":null;
    }
    release(){
        this.reset();
        this.cache=null;
        for(const buffer of Object.values(this.buffers))buffer.destroy();
        this.buffers={};
        this.workspace=0;
    }
    setEnabled(enabled){
        if(this.enabled===enabled)return;
        this.enabled=enabled;
        if(enabled)this.reset();
        else this.release();
    }
    reserve(cmd,target,p){
        const h=this.host,d=h.gpu,b=this.buffers;
        const n=p.triangleLimit,pixels=target.width*target.height;
        if(!this.plan)return "Storage bindings unavailable";
        if(!n||n>2097152)return "Triangle limit";
        if(p.deformed)return "Vertex animation";
        if(cmd.length/5-p.batches>4096)return "Direct draw limit";
        for(let i=p.batches*5;i<cmd.length;i+=5){
            if(cmd[i]===0xffffffff)return "Unexpected virtual draw";
            this.earlyTriangles+=cmd[i+2]*cmd[i+3]/3;
        }
        if(this.earlyTriangles>2097152)return "Direct triangle limit";
        // With a 64-lane group, at most one partially filled span is
        // needed per reserved row. The Rust cut bounds all selected pages.
        const chunks=Math.ceil(n/64)+p.candidates;
        if(chunks>d.limits.maxComputeWorkgroupsPerDimension)return "Dispatch limit";
        const round=n=>2**Math.ceil(Math.log2(n));
        const required={work:16,args:80,spans:16*round(chunks),fragments:8*round(n),
            depths:8*Math.ceil(pixels/16384)*16384,indices:4*round(n),pixels:16*round(Math.min(n,pixels))};
        const names=Object.keys(required);
        const limit=Math.min(d.limits.maxBufferSize,d.limits.maxStorageBufferBindingSize);
        if(names.some(k=>required[k]>limit)||names.reduce((a,k)=>a+required[k],0)>this.limit)
            return "Compute workspace limit";
        const shrink=names.reduce((a,k)=>a+Math.max(required[k],b[k]?.size??0),0)>this.limit;
        for(const k of names){
            const size=required[k];
            if(b[k]&&b[k].size>=size&&(!shrink||b[k].size===size))continue;
            let usage=GPUBufferUsage.STORAGE;
            if(k==="args")usage|=GPUBufferUsage.COPY_DST|GPUBufferUsage.COPY_SRC|GPUBufferUsage.INDIRECT;
            if(k==="depths")usage|=GPUBufferUsage.COPY_DST;
            if(k==="work")usage|=GPUBufferUsage.INDIRECT;
            if(k==="pixels")usage|=GPUBufferUsage.VERTEX|GPUBufferUsage.COPY_SRC;
            const next=d.createBuffer({label:"micro "+k,size,usage});
            this.workspace+=size-(b[k]?.size??0);
            b[k]?.destroy();
            b[k]=next;
            this.cache=null;
        }
        return null;
    }
    bindings(target,p){
        const h=this.host,v=this.visibility,b=this.buffers,j=h.geometryJobs.buffers;
        const inputs=[h.globals,v.atlas,v.compacted,v.rows,j.batches,j.commands,target.depth,p.batches];
        if(this.cache&&inputs.every((x,i)=>x===this.cache.inputs[i]))return this.cache;
        const resources={0:h.globals,8:v.atlas,9:v.compacted,10:v.rows,12:j.batches,13:j.commands,
            14:b.work,15:b.spans,16:b.args,17:b.fragments,18:b.depths,19:b.indices,21:b.pixels,22:b.indices};
        const group=(pipeline,...slots)=>h.gpu.createBindGroup({
            layout:pipeline.getBindGroupLayout(0),entries:slots.map(binding=>({binding,
                resource:binding===20?target.depth:{buffer:resources[binding],size:binding===12?p.batches*16:undefined}}))
        });
        return this.cache={inputs,
            plan:group(this.plan,12,13,14,15,16),
            raster:group(this.raster,0,8,9,10,15,16,17,18,19),
            choose:group(this.choose,10,15,16,17,18,20,21),
            prefix:group(this.prefix,15,16),
            scatter:group(this.scatter,15,19),
            early:h.group("earlyGeometry"),
            depth:group(h.pipelines.microDepth,0,8,9,10,22),
            hardware:group(h.pipelines.microHardware,0,8,9,10,22),
            pixels:group(h.pipelines.microPixels,0)};
    }
    encode(cmd,target,p){
        const h=this.host,encoder=h.encoder,b=this.buffers;
        let groups;
        try{
            this.reason=this.reserve(cmd,target,p);
            if(this.reason)return;
            groups=this.bindings(target,p);
        }catch(error){
            this.reason=String(error.message||error);
            return;
        }
        this.template[19]=Number(this.earlyTriangles>0);
        h.gpu.queue.writeBuffer(b.args,0,this.template);
        encoder.clearBuffer(b.depths,0,target.width*target.height*8);
        const dispatch=(pass,key,indirect=true)=>{
            pass.setPipeline(this[key]);
            pass.setBindGroup(0,groups[key]);
            if(indirect)pass.dispatchWorkgroupsIndirect(b.work,0);
            else pass.dispatchWorkgroups(1);
        };
        const compute=encoder.beginComputePass({label:"micro coverage"});
        dispatch(compute,"plan",false);
        dispatch(compute,"raster");
        compute.end();

        // Depth membership alone is sufficient for the near-tie guard.
        // Include ordinary meshes that will draw after the material resolve.
        const depth=encoder.beginRenderPass({label:"micro overlap depth",colorAttachments:[],
            depthStencilAttachment:{view:target.depth,depthClearValue:1,depthLoadOp:"clear",depthStoreOp:"store"}});
        depth.setPipeline(h.pipelines.microDepth);
        depth.setBindGroup(0,groups.depth);
        depth.drawIndirect(b.args,0);
        if(cmd.length>p.batches*5){
            depth.setPipeline(h.pipelines.earlyGeometry);
            depth.setBindGroup(0,groups.early);
            depth.setVertexBuffer(1,h.instances);
            let last=null;
            for(let i=p.batches*5;i<cmd.length;i+=5){
                const mesh=h.meshes[cmd[i]];
                if(last!==mesh){
                    depth.setVertexBuffer(0,mesh.vertices);
                    depth.setIndexBuffer(mesh.indices,"uint32");
                    last=mesh;
                }
                depth.drawIndexed(cmd[i+3],cmd[i+2],cmd[i+4],0,cmd[i+1]);
            }
        }
        depth.end();
        const resolve=encoder.beginComputePass({label:"micro depth and stable order"});
        dispatch(resolve,"choose");
        dispatch(resolve,"prefix",false);
        dispatch(resolve,"scatter");
        resolve.end();
        this.active=true;
        this.frame=p.frame;
        this.triangleLimit=p.triangleLimit;
        this.earlyCalls=1+cmd.length/5-p.batches;
    }
    draw(pass){
        const h=this.host,b=this.buffers;
        pass.setPipeline(h.pipelines.microHardware);
        pass.setBindGroup(0,this.cache.hardware);
        pass.drawIndirect(b.args,16);
        pass.setPipeline(h.pipelines.microPixels);
        pass.setBindGroup(0,this.cache.pixels);
        pass.setVertexBuffer(0,b.pixels);
        pass.drawIndirect(b.args,32);
    }
    stats(){
        const active=this.active&&!!this.host.geometryJobs.current;
        return {enabled:this.enabled,active,frame:active?this.frame:null,reason:this.reason,
            workspaceBytes:this.workspace,triangleLimit:this.triangleLimit,
            indirectCalls:active?2:0,depthCalls:active?this.earlyCalls:0,
            directDepthTriangles:active?this.earlyTriangles:0};
    }
    async read(){
        const summary=this.stats();
        if(!summary.active)return null;
        if(this.diagnostic)throw new Error("A microtriangle readback is already pending.");
        const h=this.host,d=h.gpu,size=this.template.byteLength;
        const copy=this.diagnostic=d.createBuffer({label:"micro diagnostics",size,
            usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
        try{
            const encoder=d.createCommandEncoder();
            encoder.copyBufferToBuffer(this.buffers.args,0,copy,0,size);
            d.queue.submit([encoder.finish()]);
            await copy.mapAsync(GPUMapMode.READ);
            if(h.disposed)return null;
            const data=new Uint32Array(copy.getMappedRange());
            const early=data[0]/3,hardware=data[4]/3,pixels=data[8],triangles=data[12],samples=data[14];
            return {...summary,triangles,spans:data[13],hardware,pixels,samples,
                uncovered:triangles-early-samples,depthFallback:hardware-early,
                hidden:samples-pixels-(hardware-early),clipped:data[15],large:data[16],
                uncertain:data[17],multiSample:data[18]};
        }catch(error){
            if(h.disposed)return null;
            throw error;
        }finally{
            copy.destroy();
            this.diagnostic=null;
        }
    }
}
