// The first render pass and the presentation pass delimit a frame. All
// operations use the frame's command encoder. Queue ordering allows reuse of
// the query set and resolve buffer while earlier readbacks are still mapped.
class WebGpuTimers {
    constructor(host,requested){
        this.host=host;
        const gpu=host.gpu;
        this.supported=gpu.features.has("timestamp-query");
        this.requested=requested;
        this.enabled=false;
        this.closed=false;
        this.slots=[];
        this.pending=0;
        this.disjointEvents=0;
        this.latest=0;
        if(!requested||!this.supported)return;
        try{
            this.querySet=gpu.createQuerySet({label:"Frame timestamps",type:"timestamp",count:2});
            this.result=gpu.createBuffer({label:"Frame timestamp resolve",size:16,
                usage:GPUBufferUsage.QUERY_RESOLVE|GPUBufferUsage.COPY_SRC});
            for(let i=0;i<8;i++){
                const buffer=gpu.createBuffer({label:"Frame timestamp readback "+i,size:16,
                    usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
                this.slots.push({buffer,busy:false});
            }
            this.enabled=true;
            host.profileTimer=this;
        }catch{
            // A timer allocation failure should leave CPU profiling usable.
            this.dispose();
        }
    }
    begin(){
        if(!this.supported)return "unsupported";
        if(!this.requested)return "disabled";
        if(this.closed)return "invalid";
        this.current=this.slots.find(slot=>!slot.busy);
        this.started=this.ended=this.resolved=false;
        return this.current?"pending":"busy";
    }
    stamp(pass){
        if(!this.current||this.ended)return;
        const last=pass.label==="present";
        if(this.started&&!last)return;
        const writes={querySet:this.querySet};
        if(!this.started)writes.beginningOfPassWriteIndex=0;
        if(last)writes.endOfPassWriteIndex=1;
        pass.timestampWrites=writes;
        this.started=true;
        this.ended=last;
    }
    resolve(encoder){
        if(!this.current||!this.ended||this.resolved)return;
        encoder.resolveQuerySet(this.querySet,0,2,this.result,0);
        encoder.copyBufferToBuffer(this.result,0,this.current.buffer,0,16);
        this.resolved=true;
    }
    end(row){
        const slot=this.current;
        this.current=null;
        if(!slot||!row)return;
        if(!this.resolved){row.gpu_state="invalid";return;}
        slot.busy=true;
        this.pending++;
        this.read(slot,row);
    }
    async read(slot,row){
        const buffer=slot.buffer;
        let mapped=false;
        try{
            await buffer.mapAsync(GPUMapMode.READ,0,16);
            mapped=true;
            if(this.closed)return;
            const [start,finish]=new BigUint64Array(buffer.getMappedRange(0,16));
            // Absolute GPU clocks need all 64 bits. Convert only the difference.
            if(finish<start){
                row.gpu_state="disjoint";
                this.disjointEvents++;
            }else if(!finish||finish-start>BigInt(Number.MAX_SAFE_INTEGER)){
                row.gpu_state="invalid";
            }else if(finish===start){
                // A duration below timestamp resolution has no measured value.
                row.gpu_state="quantized";
            }else{
                row.gpu_ms=Number(finish-start)/1000000;
                row.gpu_state="ready";
                if(row.frame>this.latest){
                    this.latest=row.frame;
                    this.host.gpuMs=row.gpu_ms;
                }
            }
        }catch{
            // A pending map can reject after device loss or buffer destruction.
            if(!this.closed)row.gpu_state="invalid";
        }finally{
            if(mapped&&!this.closed)buffer.unmap();
            slot.busy=false;
            this.pending--;
        }
    }
    status(){
        return {supported:this.supported,enabled:this.enabled,pending:this.pending,
            disjointEvents:this.disjointEvents};
    }
    dispose(){
        if(this.closed)return;
        this.closed=true;
        if(this.host.profileTimer===this)this.host.profileTimer=null;
        this.current=null;
        for(const slot of this.slots)slot.buffer.destroy();
        this.querySet?.destroy();
        this.result?.destroy();
    }
}
