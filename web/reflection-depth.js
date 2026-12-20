// The reflection hierarchy always represents the current, fully resolved
// opaque depth. The early-geometry occlusion pyramid has a different input
// and reduces in the opposite direction, so the two cannot be interchanged.
class ReflectionDepth {
    constructor(host){
        this.host=host;
        this.enabled=false;
        this.reason="disabled";
        this.frames=0;
        this.fallback=host.gpu.createBuffer({label:"linear reflection fallback",size:4,
            usage:GPUBufferUsage.STORAGE});
    }
    async prepare(module){
        const prepare=entryPoint=>this.host.library.request({
            label:entryPoint,layout:"auto",compute:{module,entryPoint}
        });
        [this.fine,this.coarse]=await Promise.all([prepare("reflectionFine"),prepare("reflectionCoarse")]);
    }
    setEnabled(enabled){
        if(enabled===this.enabled)return;
        this.enabled=enabled;
        this.release(enabled?"waiting for a frame":"disabled");
    }
    mode(quality,debug){
        if(!this.enabled)return;
        const reason=quality<2?"quality below High":debug?"diagnostic view":null;
        if(reason)this.release(reason);
        else this.reason=null;
    }
    release(reason){
        this.reason=reason;
        if(!this.table)return;
// @if render_graph
// @if gpu_geometry
        const jobs=this.host.geometryJobs;
        if(jobs?.pyramid===this.table.buffer)jobs.releaseDepth();
// @end
// @end
        this.table.buffer.destroy();
        this.table=null;
        delete this.host.bindings.resolve;
    }
    reserve(){
        if(this.reason)return;
        const h=this.host,depth=h.textures[9],{width,height}=depth.tex;
        if(this.table?.depth!==depth){
            this.release(null);
            const tilesX=Math.ceil(width/64),tilesY=Math.ceil(height/64);
            // Each 64x64 block stores (1024+256+64+16+4+1) float minima.
            const size=tilesX*tilesY*1365*4;
            const limits=h.gpu.limits;
            if(size>Math.min(limits.maxBufferSize,limits.maxStorageBufferBindingSize)){
                this.reason="exceeds device storage limit";
                return;
            }
            const buffer=h.gpu.createBuffer({label:"reflection minima",size,
                usage:GPUBufferUsage.STORAGE|GPUBufferUsage.COPY_SRC});
            const group=pipeline=>h.gpu.createBindGroup({layout:pipeline.getBindGroupLayout(0),entries:[
                {binding:4,resource:depth.view},{binding:102,resource:{buffer}}
            ]});
            this.table={depth,buffer,size,tilesX,tilesY,width,height,fine:group(this.fine),coarse:group(this.coarse)};
            delete h.bindings.resolve;
        }
        return this.table;
    }
    encode(){
        const t=this.reserve();
        if(!t)return;
        const pass=this.host.encoder.beginComputePass({label:"reflection depth"});
        pass.setPipeline(this.fine);
        pass.setBindGroup(0,t.fine);
        pass.dispatchWorkgroups(t.tilesX*4,t.tilesY*4);
        pass.setPipeline(this.coarse);
        pass.setBindGroup(0,t.coarse);
        pass.dispatchWorkgroups(t.tilesX,t.tilesY);
        pass.end();
        this.frames++;
    }
    bind(bind){
        bind(102,{buffer:this.table?.buffer??this.fallback});
    }
    stats(){
        const t=this.table;
        return {supported:true,enabled:this.enabled,active:!!t,reason:this.reason,
            width:t?.width??0,height:t?.height??0,levels:t?6:0,frames:this.frames,
            workspaceBytes:t?.size??0,allocatedBytes:(t?.size??0)+4};
    }
    dispose(){
        this.release("disposed");
        this.fallback.destroy();
    }
}
