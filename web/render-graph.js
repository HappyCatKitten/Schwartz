// The WebGPU tail graph starts at main lighting. Earlier geometry, light
// captures, and persistent shadow/card updates remain in command order.
// Explicit allowlist: an unknown target or a future history stays dedicated.
class RenderGraph {
    static temporary=new Set([10,11,13,14,15,16,19,45,46,55,58]);

    // Build a producer graph in submission order. A slot can have multiple
    // versions (for example one per glass layer). A pin roots only the last
    // version. A load, unlike a sampled read, consumes the previous version
    // of the same attachment. Unknown effects retain the standalone path.
    static compile(commands,targets,debug,pins,identity=false,submerged=false){
        const temporary=RenderGraph.temporary;
        if(commands[0]?.[0]!==3||commands[0][1]!==11||commands.at(-1)?.[0]!==9)return null;
        const produced=new Set(commands.map(c=>c[1]));
        const optional=slots=>slots.filter(s=>produced.has(s));
        const retained=new Set(pins);
        if(debug)retained.add(11);
        const roots=new Set([0,11,19,...retained]); // presentation, feedback, HDR and captures
        const nodes=[],latest=new Map();
        const compatible=(a,b)=>targets[a]&&targets[b]&&targets[a].format===targets[b].format&&
            targets[a].width===targets[b].width&&targets[a].height===targets[b].height;
        const pair=(a,b,base)=>(a===base||a===base+1)&&b===base*2+1-a&&compatible(a,b);
        const append=(i,out,reads,load=false)=>{
            if(reads.includes(out))throw new Error("Render graph would sample its attachment "+out);
            if(out&&!targets[out])throw new Error("Missing render target "+out);
            const deps=[];
            for(const input of load?[...reads,out]:reads){
                const prior=latest.get(input);
                if(prior!==undefined)deps.push(prior);
                else if(temporary.has(input))throw new Error("Missing transient producer for "+input);
                else if(produced.has(input))throw new Error("Read before producer for "+input);
                else if(!targets[input])throw new Error("Missing imported target "+input);
                // Other reads import a completed atlas or previous history.
            }
            latest.set(out,nodes.length);
            const program=i<0?null:commands[i][0];
            // Glass owns its copy and auxiliary depth. Particles and glass
            // also submit geometry with their own triangle/draw accounting.
            const keep=program===13||program===15;
            nodes.push({i,program,out,reads,load,deps,keep});
        };
        // A read-only identity may share its source for the rest of the
        // frame. Any later blend, explicit capture or incompatible size
        // requires a separate target and the ordinary shader.
        const immutable=!pins.has(11)&&!pins.has(19)&&compatible(11,19)&&
            commands.filter(c=>c[1]===19).length===1;
        let history=0,probes=0,exposure=0,forward=false;
        for(let i=0;i<commands.length;i++){
            const [program,out,flags=0,x=0,y=0,z=0,w=0]=commands[i];
            if(z||w||program!==13&&program!==15&&flags)return null;
            let reads=[],load=false;
            switch(program){
                case 3:if(i||out!==11)return null;break;
                case 4: // screen-space indirect, optionally filtered card probes
                    if(out!==10||(x&&x!==56&&x!==57))return null;
                    if(probes&&probes!==x)throw new Error("Indirect reads stale probes");
                    reads=x?[11,x]:[11];break;
                case 5:if(out!==13)return null;break;
                case 6:{ // compose.wgsl and screen_light.wgsl early returns
                    if(out!==19||x||!(y===0||y===1&&debug===4))return null;
                    const copy=identity||y===1||(debug!==0&&debug!==3&&debug!==4);
                    reads=[11,...optional(copy?[]:debug?[10]:submerged?[10,13]:[10,13,58])];
                    forward=copy&&immutable;
                    break;
                }
                case 7: // Only the destination is available *before* this pass.
                    if(history||!pair(out,x,17))return null;
                    history=out;
                    roots.add(out);
                    reads=[19,x];break;
                case 8:
                    reads=[x];
                    if(x===out)throw new Error("Render graph would sample its attachment "+out);
                    if(y!==out-14||out<14||out>16||x!==(y?out-1:history||19))return null;
                    break;
                case 9:
                    if(i!==commands.length-1||out||x!==(history||19))return null;
                    if(y!==exposure)throw new Error("Presentation reads stale exposure");
                    reads=[x,...optional(debug?[]:[14,15,16])];
                    if(y)reads.push(y);
                    break;
                case 13:
                    if(out!==19||flags!==8)return null;
                    load=true;break;
                case 15: // implicit copy before loading, blending and updating depth
                    if(out!==19||!(flags===65||flags===81)||!compatible(19,45))return null;
                    if((flags&16)&&!latest.has(45))throw new Error("Glass depth load before first layer");
                    append(-1,45,[19]);
                    reads=[45];load=true;break;
                case 16:
                    if(out!==46||x!==(history||19))return null;
                    reads=[x];break;
                case 17:
                    if(exposure||!pair(out,x,47))return null;
                    exposure=out;
                    roots.add(out);
                    reads=[46,x];break;
                case 19:case 21: // direct cards and optional completed radiosity atlas
                    if(out!==(program===19?55:58)||(x&&x!==59&&x!==60))return null;
                    reads=program===19?[11,54]:[54];
                    if(x)reads.push(x);
                    break;
                case 20:
                    if(probes||!pair(out,x,56))return null;
                    probes=out;
                    roots.add(out); // next frame needs this write even in a diagnostic
                    reads=[55,x];break;
                case 22:
                    if(out!==19||debug!==9||!(x===56||x===57))return null;
                    if(y===1){
                        if(x!==probes)throw new Error("Card view reads stale probes");
                        reads=[x];
                    }else if(y===2)reads=[58];
                    else if(y===3||y===4)reads=[54];
                    else return null;
                    break;
                default:return null;
            }
            append(i,out,reads,load);
        }
        // Every edge points to an earlier node, so one reverse walk reaches
        // the complete dependency closure without changing command order.
        for(const slot of roots)if(latest.has(slot))nodes[latest.get(slot)].keep=true;
        for(let j=nodes.length-1;j>=0;j--){
            const n=nodes[j];
            if(n.keep)for(const parent of n.deps)nodes[parent].keep=true;
        }
        const order=[],ranges=new Map();
        let writeAt=-1;
        const touch=(slot,time)=>{
            if(forward&&slot===19)slot=11;
            if(!temporary.has(slot))return;
            const prev=ranges.get(slot);
            if(prev)prev.last=time;
            else ranges.set(slot,{slot,first:time,last:time});
        };
        for(let j=0;j<nodes.length;j++){
            const n=nodes[j];
            if(!n.keep)continue;
            if(n.i>=0&&!(forward&&n.out===19))order.push(n.i);
            if(history&&n.out===history)writeAt=j;
            for(const slot of n.reads)touch(slot,j);
            touch(n.out,j);
        }

        // Inclusive intervals. A consumer and its output overlap even at
        // their shared endpoint. Give each debug pin a dedicated allocation.
        const lanes=[],inactive=[];
        if(history&&!retained.has(history)){
            if(!targets[history]||writeAt<0)return null;
            lanes.push({slot:history,until:writeAt,last:-1,slots:[]});
        }
        for(const slot of temporary){
            if(!targets[slot]||forward&&slot===19)continue;
            if(retained.has(slot)){
                ranges.set(slot,{slot,first:-1,last:nodes.length});
            }else if(!ranges.has(slot))inactive.push(slot);
        }
        const intervals=[...ranges.values()].sort((a,b)=>a.first-b.first||a.slot-b.slot);
        for(const r of intervals){
            if(r.slot===19||forward&&r.slot===11)r.last=nodes.length; // Final HDR always remains inspectable.
            const t=targets[r.slot];
            let lane=lanes.find(p=>p.last<r.first&&r.last<p.until&&
                targets[p.slot].width===t.width&&targets[p.slot].height===t.height);
            if(!lane){
                lane={slot:r.slot,until:Infinity,slots:[]};
                lanes.push(lane);
            }
            lane.last=r.last;
            lane.slots.push(r.slot);
            if(forward&&r.slot===11)lane.slots.push(19);
            r.physical=lane.slot;
        }
        return {order,intervals,lanes,inactive,history,forward,nodes,passes:commands.length};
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
        if(id===17||id===18||id===47||id===48||id===56||id===57)this.plans.clear();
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
        if(this.enabled){
            const f=new Float32Array(this.host.memory.buffer,uniforms+320,49);
            this.debug=f[48];
            this.identity=false;
            this.submerged=false;
// @if screen_effects
// @if reflections
            // No reflectedLight invocation can occur from underwater.
            this.submerged=f[22]>=0.5&&f[1]<=f[20];
// @end
// @else
            // The simple resolve still spatially filters some frames. Only
            // use the explicit identity exits in compose.wgsl.
            this.identity=this.debug>0.5||f[44]<0.5;
// @if taa
            if(f[34]>0)this.identity=true;
// @end
// @end
        }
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
        let key=this.debug+(this.identity?"i":this.submerged?"u":"");
        for(const [id,out,flags,x,y,z,w] of commands){
            key+="|"+id+","+out+","+flags;
            if(id!==13)key+=","+x+","+y;
            if(z||w)key+="!";
        }
        let plan=this.plans.get(key);
        if(plan){this.reused++}
        else{
            plan=RenderGraph.compile(commands,h.targets,this.debug,this.pins,this.identity,this.submerged);
            this.compiled++;
            if(plan){
                if(this.plans.size>=8)this.plans.delete(this.plans.keys().next().value);
                this.plans.set(key,plan);
            }
        }
// @if hierarchical_reflections
        // The hierarchy is a private resolve input. Do not retire it if
        // an unknown consumer forced standalone replay.
        if(plan&&this.submerged&&!h.reflectionDepth.reason)h.reflectionDepth.release("below water");
// @end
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
            forwarded:plan?.forward?[{source:11,target:19}]:[],
            dependencies:plan?.nodes.map(n=>({...n,reads:n.reads.slice(),deps:n.deps.slice()}))??[],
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
