// Frame-ordered, bounded delivery of visible shadow receivers. Completion
// handlers only update JS state. Wasm sees the newest result at the start
// of a future draw, never from a GPU callback or during a live frame call.
class ShadowFeedback {
    static bytes=16*16*2*4;
    constructor(host){
        this.host=host;
        this.enabled=false;
        this.pages=true;
        this.slots=[];
        this.submitted=this.received=this.dropped=this.rejected=this.errors=0;
    }
    setEnabled(enabled){
        if(this.enabled===enabled)return;
        this.enabled=enabled;
        this.reset();
    }
    setPages(enabled){
        if(this.pages===enabled)return;
        this.pages=enabled;
        this.reset();
    }
    reset(){
        this.ready=this.current=null;
        this.lastFrame=this.host.frames;
        this.storage?.destroy();
        this.storage=null;
        delete this.host.bindings.shadowReceivers;
        for(const slot of this.slots)slot.buffer.destroy();
        this.slots=[];
        if(!this.enabled||!this.pages)return;
        const size=ShadowFeedback.bytes,gpu=this.host.gpu;
        this.storage=gpu.createBuffer({label:"receiver histogram",size,
            usage:GPUBufferUsage.STORAGE|GPUBufferUsage.COPY_SRC|GPUBufferUsage.COPY_DST});
        for(let i=0;i<3;i++){
            const buffer=gpu.createBuffer({label:"receiver readback",size,
                usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
            this.slots.push({buffer,pending:null});
        }
    }
    encode(){
        if(!this.storage)return;
        const slot=this.slots.find(s=>!s.pending);
        if(!slot){this.dropped++;return;}
        const h=this.host,{width,height}=h.targets[6];
        const stride=Math.ceil(Math.max(width,height)/512);
        h.encoder.clearBuffer(this.storage);
        const pass=h.encoder.beginComputePass({label:"shadow receivers"});
        pass.setPipeline(h.pipelines.shadowReceivers);
        pass.setBindGroup(0,h.group("shadowReceivers"));
        pass.dispatchWorkgroups(Math.ceil(width/(8*stride)),Math.ceil(height/(8*stride)));
        pass.end();
        h.encoder.copyBufferToBuffer(this.storage,0,slot.buffer,0,ShadowFeedback.bytes);
        this.current=slot;
        this.submitted++;
    }
    submittedFrame(){
        const slot=this.current;
        if(!slot)return;
        this.current=null;
        slot.pending=this.read(slot,this.host.frames).finally(()=>{slot.pending=null});
    }
    async read(slot,frame){
        const buffer=slot.buffer;
        try{
            await buffer.mapAsync(GPUMapMode.READ);
            if(this.slots.includes(slot)){
                if(frame>this.lastFrame){
                    this.lastFrame=frame;
                    if(this.ready)this.dropped++;
                    this.ready={frame,data:new Uint32Array(buffer.getMappedRange()).slice()};
                }else this.dropped++;
            }
        }catch{
            if(this.slots.includes(slot))this.errors++;
        }finally{
            if(buffer.mapState==="mapped")buffer.unmap();
        }
    }
    apply(engine){
        const packet=this.ready;
        if(!packet)return;
        this.ready=null;
        const view=engine.buffer(packet.data.length);
        new Uint32Array(view.buffer,view.byteOffset,packet.data.length).set(packet.data);
        const age=this.host.frames+1-packet.frame;
        if(engine.api.receive_shadow_feedback(age))this.received++;
        else this.rejected++;
    }
    stats(){
        const {enabled,submitted,received,dropped,rejected,errors}=this;
        return {enabled,submitted,received,dropped,rejected,errors,
            pending:this.slots.filter(s=>s.pending).length,
            bytes:this.storage?ShadowFeedback.bytes*(1+this.slots.length):0};
    }
}
