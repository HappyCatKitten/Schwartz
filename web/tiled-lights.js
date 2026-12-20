// Same pipeline for the ranked and expanded paths. Only an enabled
// renderer uploads data. An undersized binding cannot expose a partial list.
class TiledLights{
    constructor(host){
        this.host=host;
        this.enabled=false;
        this.empty=host.gpu.createBuffer({label:"ranked lights",size:16,usage:GPUBufferUsage.STORAGE});
        this.current=this.empty;
        this.stats={active:false,reason:"disabled"};
    }
    bind(buffer){
        if(this.current===buffer)return;
        if(this.current!==this.empty)this.current.destroy();
        this.current=buffer;
        // RenderGraph also detects a new host cache and invalidates plans.
        this.host.bindings=Object.create(null);
    }
    fallback(reason){
        this.bind(this.empty);
        this.stats={active:false,reason};
    }
    upload(ptr,bytes){
        if(!bytes){
            if(this.stats.reason!=="disabled")this.fallback("disabled");
            return;
        }
        const h=this.host,{gpu}=h;
        const max=Math.min(gpu.limits.maxStorageBufferBindingSize,gpu.limits.maxBufferSize);
        if(bytes>max)return this.fallback("device binding limit");
        if(this.current===this.empty||this.current.size<bytes){
            try{
                const size=Math.min(Math.floor(max/16)*16,2**Math.ceil(Math.log2(bytes)));
                this.bind(gpu.createBuffer({label:"tiled lights",size,
                    usage:GPUBufferUsage.STORAGE|GPUBufferUsage.COPY_DST}));
            }catch{
                return this.fallback("allocation failed");
            }
        }
        const data=new Uint32Array(h.memory.buffer,ptr,bytes/4);
        gpu.queue.writeBuffer(this.current,0,data);
// @if render_graph
        h.renderGraph.upload("lightGrid",bytes);
// @end
        this.stats={active:true,reason:null,sources:data[1],assignments:data[4],peak:data[5],
            overflowTiles:data[6],indexWords:data[7],profiles:data[8],profileSamples:data[9],
            uploadBytes:bytes,capacityBytes:this.current.size};
    }
    dispose(){
        if(this.current!==this.empty)this.current.destroy();
        this.empty.destroy();
    }
}
