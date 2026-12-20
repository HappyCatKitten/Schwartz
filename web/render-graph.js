// The WebGPU tail graph starts at main lighting. Earlier geometry, light
// captures, and persistent shadow/card updates remain in command order.
// Explicit allowlist: an unknown target or a future history stays dedicated.
class RenderGraph {
    static temporary=new Set([10,11,13,14,15,16,19,45,46,55,58]);

    // Describe the *submitted* passes. Inputs of conditional shader branches
    // are live only when the producer ran and the consuming branch is active.
    // Unknown pass types must keep every target and all submitted commands.
    static compile(commands,targets,debug,pins){
        const temporary=RenderGraph.temporary;
        if(commands[0]?.[0]!==3||commands[0][1]!==11||commands.at(-1)?.[0]!==9)return null;
        const produced=new Set(commands.map(c=>c[1]));
        const optional=slots=>slots.filter(s=>produced.has(s));
        const retained=new Set(pins);
        if(debug)retained.add(11);
        const nodes=[];
        let history=0;
        for(let i=0;i<commands.length;i++){
            const [program,out,,x]=commands[i];
            let reads=[],load=false;
            switch(program){
                case 3:if(out!==11)return null;break; // lighting, also drives shadow feedback
                case 4:reads=[11];break; // diffuse return
                case 5:break; // atmosphere
                case 6: // resolve
                    reads=[11,...optional(debug===0?[10,13,58]:debug===3||debug===4?[10]:[])];
                    break;
                case 7: // Only the destination is available *before* this pass.
                    if(history||!(out===17||out===18)||x!==35-out)return null;
                    history=out;
                    reads=[19,x];
                    break;
                case 8:case 16:reads=[x];break; // bloom or exposure meter
                case 9: // Presentation. All three bloom inputs can be live together.
                    reads=[x,...optional(debug?[]:[14,15,16])];
                    break;
                case 13:load=true;break; // particle blend loads the current HDR attachment
                case 15: // The encoder copies 19 to 45 immediately before drawing glass.
                    if(out!==19||!targets[45])return null;
                    nodes.push({i:-1,out:45,reads:[19],load:false});
                    reads=[45];load=true;break;
                case 17:reads=[46,x];break; // persistent adapted exposure
                case 19:reads=[11];break; // raw probes
                case 20:reads=[55,x];break; // persistent probe history
                case 21:break; // world gloss
                case 22:reads=optional([58]);break; // card inspection
                default:return null;
            }
            if(reads.includes(out))throw new Error("Render graph would sample its attachment "+out);
            nodes.push({i,out,reads,load});
        }

        // Walk dependencies from presentation and all persistent writes.
        // A load is a dependency on the previous version of that attachment,
        // never a texture sample of the same view that is being rendered.
        const needed=new Set();
        for(let j=nodes.length-1;j>=0;j--){
            const n=nodes[j];
            if(temporary.has(n.out)&&n.out!==11&&!needed.has(n.out)&&!retained.has(n.out))continue;
            n.keep=true;
            if(n.load)needed.add(n.out);else needed.delete(n.out);
            for(const input of n.reads)needed.add(input);
        }
        const order=[],ranges=new Map();
        let writeAt=-1;
        const touch=(slot,time,write)=>{
            if(!temporary.has(slot))return;
            const prev=ranges.get(slot);
            if(prev){prev.last=time;return}
            if(!write||!targets[slot])throw new Error("Missing transient producer for "+slot);
            ranges.set(slot,{slot,first:time,last:time});
        };
        for(let j=0;j<nodes.length;j++){
            const n=nodes[j];
            if(!n.keep)continue;
            if(n.i>=0)order.push(n.i);
            if(history&&n.out===history)writeAt=j;
            for(const slot of n.reads){
                if(history&&slot===history&&writeAt<0)throw new Error("History read before overwrite");
                touch(slot,j,false);
            }
            if(n.load)touch(n.out,j,false);
            touch(n.out,j,true);
        }

        // Inclusive intervals. A consumer and its output overlap even at
        // their shared endpoint. Give each debug pin a dedicated allocation.
        const lanes=[],inactive=[];
        if(history&&!retained.has(history)){
            if(!targets[history]||writeAt<0)return null;
            lanes.push({slot:history,until:writeAt,last:-1,slots:[]});
        }
        for(const slot of temporary){
            if(!targets[slot])continue;
            if(retained.has(slot)){
                ranges.set(slot,{slot,first:-1,last:nodes.length});
            }else if(!ranges.has(slot))inactive.push(slot);
        }
        const intervals=[...ranges.values()].sort((a,b)=>a.first-b.first||a.slot-b.slot);
        for(const r of intervals){
            if(r.slot===19)r.last=nodes.length; // Final HDR always remains inspectable.
            const t=targets[r.slot];
            let lane=lanes.find(p=>p.last<r.first&&r.last<p.until&&
                targets[p.slot].width===t.width&&targets[p.slot].height===t.height);
            if(!lane){
                lane={slot:r.slot,until:Infinity,slots:[]};
                lanes.push(lane);
            }
            lane.last=r.last;
            lane.slots.push(r.slot);
            r.physical=lane.slot;
        }
        return {order,intervals,lanes,inactive,history,passes:commands.length};
    }

    constructor(host){
        this.host=host;
        this.enabled=false;
        this.pins=new Set();
        this.plans=new Map();
        this.pool=new Set();
        this.epoch=0;
        this.frames=this.compiled=this.reused=this.copied=0;
    }
    get pruned(){return this.last?this.last.passes-this.last.order.length:0}
    set(enabled,pins){
        const next=new Set(pins);
        if(enabled===this.enabled&&next.size===this.pins.size&&pins.every(p=>this.pins.has(p)))return;
        this.host.bindings=Object.create(null);
        this.enabled=enabled;
        this.pins=next;
        this.plans.clear();
        this.last=null;
        if(!enabled)this.provision(null);
    }
    // Logical descriptors outlive the Rust target() calls, which only run
    // on configuration changes. Physical allocation waits for the pass list.
    target(id,width,height,format){
        if(id===17||id===18)this.plans.clear();
        if(format!==1||!RenderGraph.temporary.has(id))return false;
        this.plans.clear();
        const h=this.host,old=h.targets[id];
        old?.glassDepth?.destroy();
        const target=h.targets[id]={width,height,format,colors:[],slots:[id]};
        if(!this.enabled){
            h.bindings=Object.create(null);
            if(old){
                this.pool.delete(h.textures[id]);
                h.textures[id].tex.destroy();
            }
            this.install(id,this.create(target));
        }
        return true;
    }
    create({width,height}){
        const tex=this.host.gpu.createTexture({label:"graph "+width+"x"+height,
            size:[width,height],format:"rgba16float",usage:GPUTextureUsage.RENDER_ATTACHMENT|
                GPUTextureUsage.TEXTURE_BINDING|GPUTextureUsage.COPY_SRC|GPUTextureUsage.COPY_DST});
        const item={tex,view:tex.createView()};
        this.pool.add(item);
        this.epoch++;
        return item;
    }
    install(slot,item){
        const h=this.host;
        h.textures[slot]=item;
        h.targets[slot].colors[0]=item.view;
    }
    provision(plan){
        // A topology can reuse its exact views and pipeline bindings until
        // either the independent resource pool or the host bindings change.
        if(plan&&plan.epoch===this.epoch){
            if(plan!==this.last)for(const [id,item] of plan.images)this.install(id,item);
            return;
        }
        const h=this.host,free=new Set(this.pool);
        const take=(slot,descriptor)=>{
            const fits=item=>item.tex.width===descriptor.width&&item.tex.height===descriptor.height;
            let item=h.textures[slot];
            if(!free.has(item)||!fits(item)){
                item=undefined;
                for(const other of free)if(fits(other)){item=other;break}
            }
            if(!item)return this.create(descriptor);
            free.delete(item);
            return item;
        };
        if(plan){
            for(const lane of plan.lanes){
                if(!lane.slots.length)continue;
                const item=lane.slot===plan.history?h.textures[lane.slot]:take(lane.slot,h.targets[lane.slot]);
                for(const slot of lane.slots)this.install(slot,item);
            }
            if(plan.inactive.length){
                // Unused shader bindings still require a valid texture.
                const empty=take(plan.inactive[0],{width:1,height:1});
                for(const slot of plan.inactive)this.install(slot,empty);
            }
        }else{
            for(const slot of RenderGraph.temporary){
                if(h.targets[slot])this.install(slot,take(slot,h.targets[slot]));
            }
        }
        for(const item of free){
            item.tex.destroy();
            this.pool.delete(item);
            this.epoch++;
        }
        if(plan){
            plan.epoch=this.epoch;
            plan.images=[];
            for(const id of RenderGraph.temporary)if(h.targets[id])plan.images.push([id,h.textures[id]]);
            plan.bindings=null;
        }
    }

    begin(uniforms){
        // Fixed Frame prefix, shared by every optional shader combination.
        if(this.enabled)this.debug=new Float32Array(this.host.memory.buffer,uniforms+512,1)[0];
        this.commands=null;
        this.copied=0;
    }
    record(id,out,flags,x,y,z,w){
        if(!this.enabled||this.executing)return false;
        if(!this.commands){
            if(id!==3||out!==11)return false;
            this.commands=[];
        }
        this.commands.push([id,out,flags,x,y,z,w]);
        return true;
    }
    draws(ptr,count){
        // The opaque lists are executed immediately. A later draw slice
        // (currently glass) is borrowed from Wasm only during this import.
        const owned=new Uint32Array(this.host.memory.buffer,ptr,count*5).slice();
        this.commands.at(-1).push(owned);
        this.copied+=owned.byteLength;
    }
    execute(){
        const commands=this.commands;
        if(!commands)return;
        this.commands=null;
        const h=this.host;
        // Reuse compiled topology across particle count and animation changes.
        // The target hook and pin changes invalidate dimension-dependent plans.
        let key=this.debug+"";
        for(const [id,out,,input] of commands){
            key+="|"+id+","+out;
            if(id===7||id===8||id===9||id===16||id===17||id===20)key+=","+input;
        }
        let plan=this.plans.get(key);
        if(plan){this.reused++}
        else{
            plan=RenderGraph.compile(commands,h.targets,this.debug,this.pins);
            this.compiled++;
            if(plan){
                if(this.plans.size>=8)this.plans.delete(this.plans.keys().next().value);
                this.plans.set(key,plan);
            }
        }
        this.provision(plan);
        this.last=plan;
        this.frames++;
        // Keep tail groups local to each physical layout, including the
        // alternating history destinations. Respect the host's invalidation
        // of global buffers, external textures, material layers and shadows.
        if(this.base!==h.bindings){
            this.base=h.bindings;
            for(const entry of this.plans.values())entry.bindings=null;
        }
        // Optional passes can retire storage buffers while leaving all
        // frame textures and the host's main binding cache in place.
// @if hierarchical_reflections
        if(plan?.bindings&&plan.depth!==h.reflectionDepth.table)delete plan.bindings.resolve;
// @end
// @if shadow_feedback
        if(plan?.bindings&&plan.feedback!==h.shadowFeedback.storage)delete plan.bindings.shadowReceivers;
// @end
        h.bindings=plan?(plan.bindings??=Object.create(null)):Object.create(null);
        this.executing=true;
        const replay=i=>{
            const c=commands[i];
            h.pass(c[0],c[1],c[2],c[3],c[4],c[5],c[6]);
            for(let j=7;j<c.length;j++)h.draws(c[j],c[j].length/5);
        };
        try{
            if(plan)for(const i of plan.order)replay(i);
            else for(let i=0;i<commands.length;i++)replay(i);
        }finally{
// @if hierarchical_reflections
            if(plan)plan.depth=h.reflectionDepth.table;
// @end
// @if shadow_feedback
            if(plan)plan.feedback=h.shadowFeedback.storage;
// @end
            h.bindings=this.base;
            this.executing=false;
        }
    }
    stats(){
        const h=this.host,seen=new Set(),plan=this.last;
        let logicalBytes=0,allocatedBytes=0,logicalTargets=0;
        const add=(tex,w,y)=>{
            const bpp=tex.format==="rgba16float"?8:4;
            logicalBytes+=w*y*bpp;
            logicalTargets++;
            if(!seen.has(tex)){
                allocatedBytes+=tex.width*tex.height*bpp;
                seen.add(tex);
            }
        };
        // Count render-target resources only. Depth24plus uses a nominal
        // four bytes per texel. Driver padding and heap residency are opaque.
        for(const target of h.targets)if(target){
            for(const slot of target.slots){
                const tex=h.textures[slot]?.tex;
                if(tex)add(tex,target.width,target.height);
            }
            if(target.glassDepth)add(target.glassDepth,target.width,target.height);
        }
        return {supported:true,enabled:this.enabled,active:!!plan,
            reason:!this.enabled?"disabled":plan?null:this.frames?"standalone targets":"waiting for a frame",
            frames:this.frames,compiled:this.compiled,reused:this.reused,copiedBytes:this.copied,
            logicalTargets,physicalTargets:seen.size,logicalBytes,allocatedBytes,
            savedBytes:logicalBytes-allocatedBytes,
            passes:plan?.passes??0,pruned:this.pruned,
            pinned:[...this.pins],inactive:plan?.inactive.slice()??[],
            lifetimes:plan?.intervals.map(i=>({...i}))??[]};
    }
    dispose(){
        for(const item of this.pool)item.tex.destroy();
        for(const slot of RenderGraph.temporary)this.host.textures[slot]=null;
        this.pool.clear();
        this.plans.clear();
        this.last=this.base=null;
    }
}
