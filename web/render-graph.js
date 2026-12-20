// Immediate GPU commands and the delayed screen passes share one ordered graph.
// A slot is a texture number or a named buffer. Version zero is an import.
// Passes can load an attachment but cannot also sample it in the same pass.
class RenderPrefix {
    constructor(host){
        this.host=host;
        this.nodes=[];
        this.latest=new Map();
        this.versions=new Map();
        this.tiles=new Set();
        this.supported=true;
        this.last=0;
        this.merged=this.mergedAtlas=this.attachmentBytes=0;
    }
    join(id,out,flags){
        if(!this.host.renderGraph?.batching||!this.supported||!this.host.open||this.last!==out)return false;
        if(out===6)return (id===10||id===12)&&flags===17;
        if(out===27||out===43)return id===2&&flags===3;
        return out===31&&id===14&&flags===1;
    }
    add(stage,reads,writes,loads=[],fresh=[],discard=[],expected=null){
        const index=this.nodes.length,deps=[];
        for(const slot of reads)if(writes.includes(slot))throw Error("Render graph would sample its attachment "+slot);
        for(const slot of loads)if(!writes.includes(slot))throw Error("Load without a write to "+slot);
        for(let i=0;i<writes.length;i++){
            const slot=writes[i];
            if(writes.indexOf(slot)!==i||this.latest.has(slot)&&!loads.includes(slot)&&!discard.includes(slot))
                throw Error("Conflicting write to "+slot);
        }
        for(const slot of fresh)if(!this.latest.has(slot))throw Error("Missing current producer for "+slot);
        for(const slot of [...reads,...loads]){
            const prior=this.latest.get(slot);
            if(expected?.has(slot)&&expected.get(slot)!==(this.versions.get(slot)??0))
                throw Error("Stale resource version for "+slot);
            if(prior!==undefined&&!deps.includes(prior))deps.push(prior);
        }
        const node={stage,reads,writes,loads,deps};
        this.nodes.push(node);
        for(const slot of writes){
            this.latest.set(slot,index);
            this.versions.set(slot,(this.versions.get(slot)??0)+1);
        }
        return node;
    }
    // Materialise detailed version records only when diagnostics are requested.
    // Always return copies so changes to a report cannot modify the next plan.
    static inspect(nodes){
        const versions=new Map();
        return nodes.map(n=>{
            const reads=n.reads.slice(),writes=n.writes?.slice()??[n.out];
            const loads=n.loads?.slice()??(n.load?[n.out]:[]);
            const input=slot=>({slot,version:versions.get(slot)??0});
            const inputs=[...reads,...loads].map(input);
            const outputs=writes.map(slot=>{
                const version=(versions.get(slot)??0)+1;
                versions.set(slot,version);
                return {slot,version};
            });
            return {...n,reads,writes,loads,deps:n.deps.slice(),inputs,outputs};
        });
    }
    // Queue writes for material arrays and tiles happen before the command buffer.
    // Aggregate by logical destination, including several uploads to one atlas.
    uploads(pending,bytes,instances){
        const writes=["frame","instances",...pending.keys()];
        const n=this.add("uploads",[],writes);
        n.bytes=bytes+instances;
        for(const count of pending.values())n.bytes+=count;
        pending.clear();
    }
    textures(ids){
        return ids.filter(id=>this.host.textures?.[id]);
    }
    mesh(depth=false){
        return ["frame","instances","meshes",...this.textures(depth?[3,35,38]:
            [0,1,3,28,29,33,34,35,36,37,38,42]),...(!depth&&this.host.surfaces?.land?["landscape"]:[])];
    }
    lights(){
        return [4,5,20,27,31,43].filter(id=>this.host.targets[id]).concat(this.textures([2,26,41,44]),
// @if tiled_lights
            this.host.lightGrid?.stats.active?["lightGrid"]:[],
// @end
            this.host.surfaces?.land?["landscape"]:[]);
    }
    tile(out,index,columns,rows,size){
        const t=this.host.targets[out],key=out*64+index;
        if(!Number.isInteger(index)||index<0||index>=columns*rows||!Number.isInteger(size)||
            size<1||t.width!==size*columns||t.height!==size*rows)
            throw Error("Invalid atlas tile for "+out);
        // Rewriting one dynamic offset would change both draws in the submission.
        if(this.tiles.has(key))throw Error("Duplicate atlas tile for "+out);
        this.tiles.add(key);
    }
// @if gpu_geometry
    select(job){
        if(!job)return;
        const table=["views","nodes","batches"];
        const needs=["frame","instances"];
// @if geometry_residency
        if(job.changed!==undefined){
            if(job.changed)this.add("viewUpdate",[],["views"],["views"]).bytes=job.changed*32;
        }else
// @end
        {
            const upload=this.add("tableUpload",[],table);
            upload.bytes=job.views*32+job.candidates*48+job.batches*16;
            needs.push(...table);
        }
        this.add("classify",["frame","views","nodes","instances","priorState"],["selection"],[],needs);
        this.add("indirect",["views","nodes","batches","instances","selection"],
            ["commands","compacted"],[],["selection"]);
    }
    geometry(){
        const h=this.host,job=h.geometryJobs?.current;
        if(!job)return;
        const draws=["commands","compacted"];
        if(job.earlyCalls){
            this.add("earlyDepth",[...this.mesh(true),...draws],[9],[],draws);
            this.add("hierarchicalZ",[9],["pyramid"],[],[9]);
            const changed=["commands","selection","compacted"];
            const tests=["frame","pyramid","nodes","batches"];
// @if geometry_traversal
            if(job.instanceDepth){
                this.add("instanceDepth",["frame","pyramid","nodes","views","instances","selection"],
                    ["rootMask"],[],["pyramid","selection"]);
                tests.push("rootMask");
            }
// @end
            this.add("occlusion",tests,changed,changed,["pyramid",...changed]);
        }
// @if visibility_buffer
        if(h.visibility?.active){
            const v=h.visibility;
            if(v.upload||v.copied)this.add("visibilityUpload",["meshes"],["pageTable"]).bytes=(v.upload||0)+(v.copied||0);
            this.add("visibility",[...this.mesh(true),...draws,"pageTable"],["ids",9],[],draws,[9]);
        }
// @end
    }
// @end
    record(id,out,flags,x,y,z,w,joined=false){
        if(!this.supported)return;
        if(joined&&!this.join(id,out,flags))throw Error("Invalid joined pass");
        this.last=out;
        const h=this.host,t=h.targets[out];
        const unknown=()=>{this.supported=false};
        if(!t)return unknown();
        let kind,reads=["frame"],loads=[],fresh=[],discard=[];
        const writes=t.slots.slice();
        switch(id){
            case 1:
                if(out!==22||flags!==5)return unknown();
                kind="mirror";reads=this.mesh();break;
            case 2:{
                if(flags!==3)return unknown();
                reads=this.mesh(true);
                if(out===27){
                    this.tile(out,x-2,8,8,w);
                    kind="page";loads=writes;
                }else if(out===43){
                    if(!Number.isInteger(x)||x<0||x>=32||w!==-2)throw Error("Invalid panel index");
                    this.tile(out,y,4,4,z);
                    kind="panel";loads=writes;
                }else if(out===4||out===5||out===20)kind="shadow";
                else return unknown();
                if(loads.length){
                    const slot=kind+":"+(out===27?x-2:y);
                    this.add(kind+"Upload",[],[slot]).bytes=16;
                    reads.push(slot);
                    fresh=[slot];
                }
                break;
            }
            case 3:
                if(out!==21||flags!==4)return unknown();
                kind="mirrorLighting";
                fresh=h.targets[22]?.slots??[22,23,24,25];
                reads.push(...fresh,...this.lights());
                break;
            case 10:case 11:case 12:
                if(out!==6||flags!==1&&flags!==17)return unknown();
                kind=id===10?"terrain":id===11?"solid":"plants";
                reads=this.mesh();
                if(flags===17)loads=fresh=writes;
                else{
                    if(this.primary)throw Error("Unexpected second G-buffer clear");
                    this.primary=true;
// @if gpu_geometry
                    if(id===11){
                        this.geometry();
                        if(h.geometryJobs?.current){
                            fresh=["commands","compacted"];
                            reads.push(...fresh);
                            discard=[9];
                        }
// @if visibility_buffer
                        if(h.visibility?.active){
                            reads.push("ids","pageTable");
                            loads=[9];
                            fresh.push("ids",9);
                        }
// @end
                    }
// @end
                }
                break;
            case 14:
                if(out!==31||flags!==1)return unknown();
                this.tile(out,x,3,2,t.width/3);
                kind="probe";reads.push("instances","meshes","probeIndices");loads=writes;break;
            case 18:
                if(out!==54||flags)return unknown();
                kind="cardLight";reads.push(49,50,51,52,53);loads=writes;
                if(h.cardBoxes)reads.push("card occluders");
                break;
            case 23:{
                if(out!==59&&out!==60)return unknown();
                const input=h.targets[x];
                if(x!==119-out||!input||t.width!==input.width||t.height!==input.height)
                    throw Error("Invalid radiosity pair");
                if(!Number.isInteger(y)||!Number.isInteger(z)||y<0||z<1||y+z>t.height)
                    throw Error("Invalid radiosity rows");
                if(!Number.isInteger(w))throw Error("Invalid radiosity step");
                if(w>0){
                    if(flags||y!==0||z!==t.height||x!==59+(w-1)%2)
                        throw Error("Invalid transport replay");
                    if(this.replay&&w!==this.replay+1)throw Error("Stale transport replay");
                    this.replay=w;
                    kind="replay";reads.push(54,x,"links");discard=[out];
                }else{
                    if(flags!==16)throw Error("Missing radiosity load");
                    kind=w<0?"recordLinks":"bounce";
                    reads.push(49,50,51,52,54,x);loads=[out];
                    if(h.cardBoxes)reads.push("card occluders");
                    if(h.cardGuides)reads.push("emitter guides");
                    if(w<0)writes.push("links");
                }
                break;
            }
            case 24:
                if(out!==62||flags)return unknown();
                kind="horizon";reads.push(7,9);fresh=[7,9];
                this.horizon=new Map(fresh.map(slot=>[slot,this.versions.get(slot)]));
                break;
            default:return unknown();
        }
        const node=this.add(kind,reads,writes,loads,fresh,discard);
        if(joined){
            node.joined=true;
            this.merged++;
            if(out!==6)this.mergedAtlas++;
            // One store and reload at four nominal bytes per pixel.
            this.attachmentBytes+=8*t.width*t.height*t.slots.length;
        }
    }
    lighting(){
        if(!this.supported)return;
        if(!this.primary)throw Error("Missing primary geometry");
        const g=this.host.targets[6].slots;
        this.add("lighting",["frame",...g,...this.lights(),...(this.latest.has(62)?[62]:[])],[11],[],g,[],this.horizon);
    }
    // Cross-boundary access lists use this frame's versions even on a tail-plan cache hit.
    inputs(n){
        const h=this.host;
        let slots=[];
        switch(n.program){
            case 3:slots=this.nodes[this.latest.get(11)].reads.slice();break;
            case 4:case 20:slots=["frame",7,9];break;
            case 19:case 21:
                slots=["frame",7,9,49,50,51,52];
                if(h.cardBoxes)slots.push("card occluders");
                if(h.cardGuides&&n.program===19)slots.push("emitter guides");
                break;
            case 5:slots=["frame",9,4,5,20];break;
            case 6:slots=["frame",6,7,9,21,31,37,39,41,44,62];
// @if contact_shadows
// @if screen_materials
                slots.push(8);
// @end
// @end
                break;
            case 7:slots=["frame",8];break;
            case 9:slots=["frame",8,9];break;
            case 13:slots=["frame",9];break;
            case 22:slots=["frame",9,49,50,51,52];break;
            case 15:slots=["frame","instances","meshes",9,4,5,20,27,31,41,44];break;
            case 17:slots=["frame"];break;
        }
// @if tiled_lights
        if(h.lightGrid?.stats.active){
            if(n.program===15)slots.push("lightGrid");
// @if weather
            if(n.program===13)slots.push("lightGrid");
// @end
        }
// @end
        for(const slot of n.reads)if(slot===54||slot===59||slot===60)slots.push(slot);
        const deps=new Set(),inputs=[];
        for(const slot of slots){
            const producer=this.latest.get(slot);
            if(producer!==undefined)deps.add(producer);
            else if(typeof slot==="number"&&!h.textures?.[slot])continue;
            inputs.push({slot,version:this.versions.get(slot)??0});
        }
        return {prefixDeps:[...deps],prefixInputs:inputs};
    }
}


// The tail is compiled only after main lighting and delayed commands are known.
// Explicit allowlist: an unknown target or a future history stays dedicated.
class RenderGraph {
    static temporary=new Set([10,11,13,14,15,16,19,45,46,55,58]);

    // Validate the actual images after allocation, independently of the
    // logical interval planner. Persistent targets are never scratch except
    // for the temporal destination strictly before its overwrite.
    static validate(plan,targets,textures){
        const dedicated=new Map(),busy=new Map();
        const reserve=(target,slot,image)=>{
            if(!image||dedicated.has(image))throw Error("Aliased persistent target "+slot);
            if(image.width!==target.width||image.height!==target.height)
                throw Error("Incompatible persistent image "+slot);
            dedicated.set(image,slot);
        };
        for(const target of targets)if(target){
            for(const slot of target.slots)if(!RenderGraph.temporary.has(slot))
                reserve(target,slot,textures[slot]?.tex);
            if(target.glassDepth)reserve(target,"glass depth",target.glassDepth);
        }
        const history=plan.history,until=history?plan.nodes.findIndex(n=>n.out===history):-1;
        for(const r of plan.intervals){
            const id=r.slot,descriptor=targets[id],image=textures[id]?.tex;
            if(!image||image.width!==descriptor.width||image.height!==descriptor.height||
                image.format!=="rgba16float")throw Error("Incompatible graph image "+id);
            const owner=dedicated.get(image);
            if(owner!==undefined&&(owner!==history||r.physical!==owner||r.last>=until||r.first<0))
                throw Error("Overwriting persistent target "+owner);
            if(busy.get(image)>=r.first)throw Error("Overlapping graph images at "+id);
            if(image!==textures[r.physical]?.tex)throw Error("Mismatched graph allocation "+id);
            busy.set(image,r.last);
        }
        for(const id of plan.inactive){
            const image=textures[id]?.tex;
            if(!image||dedicated.has(image)||busy.has(image))throw Error("Aliased inactive target "+id);
        }
        if(plan.forward&&textures[11].tex!==textures[19].tex)throw Error("Invalid forwarded HDR");
    }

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
            if(history&&out===19)throw Error("Stale HDR after temporal resolve");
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
        return {order,intervals,lanes,inactive,history,forward,nodes,passes:commands.length,
// @if hierarchical_reflections
            resolve:order.some(i=>commands[i][0]===6),
// @end
        };
    }

    constructor(host){
        this.host=host;
        this.enabled=false;
        this.batching=false;
        this.pins=new Set();
        this.plans=new Map();
        this.pool=new Set();
        this.epoch=0;
        this.pending=new Map();
        this.frames=this.compiled=this.reused=this.copied=0;
    }
    get pruned(){return this.last?this.last.passes-this.last.order.length:0}
    set(enabled,pins){
        const next=new Set(pins);
        if(enabled===this.enabled&&next.size===this.pins.size&&pins.every(p=>this.pins.has(p)))return;
        this.host.bindings=Object.create(null);
        this.enabled=enabled;
        if(!enabled)this.pending.clear();
        this.pins=next;
        this.plans.clear();
        this.last=null;
        this.prefix=null;
// @if gpu_geometry
// @if hierarchical_reflections
        if((!enabled||next.has("pyramid"))&&this.host.geometryJobs.sharedDepth)this.host.geometryJobs.releaseDepth();
// @end
// @end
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

    upload(slot,bytes){
        if(this.enabled&&bytes)this.pending.set(slot,(this.pending.get(slot)??0)+bytes);
    }
    begin(uniforms,bytes=0,instances=0){
        this.prefix=this.enabled?new RenderPrefix(this.host):null;
        this.joined=false;
        this.prefix?.uploads(this.pending,bytes,instances);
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
        this.joined=false;
        if(!this.enabled||this.executing)return false;
        if(!this.commands){
            if(id!==3||out!==11){
                this.joined=this.prefix.join(id,out,flags);
                return false;
            }
            this.prefix.lighting();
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
        if(!commands){
            if(this.prefix?.supported)throw Error("Missing lighting pass");
            return;
        }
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
        let plan=this.prefix.supported?this.plans.get(key):null;
        if(plan){this.reused++}
        else if(this.prefix.supported){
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
        if(plan&&!h.reflectionDepth.reason){
            if(this.submerged)h.reflectionDepth.release("below water");
            else if(!plan.resolve)h.reflectionDepth.release("no reflection consumer");
        }
// @end
        this.provision(plan);
        if(plan&&(!plan.bindings||plan.validated!==h.bindings)){
            RenderGraph.validate(plan,h.targets,h.textures);
            plan.validated=h.bindings;
        }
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
// @if gpu_geometry
// @if hierarchical_reflections
    // Early occlusion writes maxima and consumes them immediately. Reflections
    // write new minima from final opaque depth later in the same submission.
    // Only the allocation is shared. A late traversal may still need maxima.
    depthBuffer(size){
        const h=this.host,ref=h.reflectionDepth;
        if(!this.enabled||!this.prefix?.supported||this.pins.has("pyramid")||
            this.debug||this.submerged||!ref.enabled||ref.reason)return null;
// @if geometry_traversal
        if(h.geometryJobs.traversal.enabled)return null;
// @end
        const buffer=ref.reserve()?.buffer;
        return buffer&&buffer.size>=size&&(buffer.usage&GPUBufferUsage.STORAGE)?buffer:null;
    }
// @end
// @end
    // Count actual descriptors separately from logically live storage. This
    // derives the per-pass curve on inspection, outside the draw path. No
    // browser API reports driver residency of these individual allocations.
    memory(targetBytes){
        const h=this.host,plan=this.last,early=h.geometryJobs,table=h.reflectionDepth?.table;
        const pyramid=early?.pyramid,reflection=table?.buffer;
        const shared=!!pyramid&&pyramid===reflection;
        const pyramidBytes=shared?early.pyramidBytes:pyramid?.size??0;
        const reflectionBytes=reflection?.size??0;
        const logicalBytes=pyramidBytes+reflectionBytes;
        const allocatedBytes=reflectionBytes+(shared?0:pyramidBytes);
        const buffers={pyramidBytes,reflectionBytes,logicalBytes,allocatedBytes,
            shared,savedBytes:logicalBytes-allocatedBytes};
        const passes=[],culled=[];
        const report={targetBytes,buffers,allocatedBytes:targetBytes+allocatedBytes,
            measuredDeviceBytes:null,peakLiveBytes:0,peakPass:null,passes,culled};
        if(!plan)return report;
        const size=t=>t.width*t.height*(t.format==="rgba16float"?8:4);
        const retained=new Set();
        let base=0;
        for(const target of h.targets)if(target){
            for(const slot of target.slots){
                const tex=h.textures[slot]?.tex;
                if(tex&&!RenderGraph.temporary.has(slot)&&!retained.has(tex)){
                    retained.add(tex);
                    base+=size(tex);
                }
            }
        }
        const glass=h.targets[19]?.glassDepth;
        const first=plan.nodes.findIndex(n=>n.keep&&n.program===15);
        const last=plan.nodes.findLastIndex(n=>n.keep&&n.program===15);
        const late=early?.traversal?.enabled||this.pins.has("pyramid");
        const prefix=this.prefix.nodes;
        const depth=prefix.findIndex(n=>n.stage==="hierarchicalZ");
        const done=prefix.findIndex(n=>n.stage==="occlusion");
        const emit=(stage,index,at)=>{
            const live=new Set();
            let textures=base,scratch=0;
            for(const r of plan.intervals)if(at>=r.first&&at<=r.last){
                const tex=h.textures[r.slot].tex;
                if(!retained.has(tex)&&!live.has(tex)){
                    live.add(tex);
                    textures+=size(tex);
                }
            }
            if(glass&&first>=0&&at>=first&&at<=last)textures+=size(glass);
            if(depth>=0&&index>=depth&&(late||index<=done))scratch+=pyramid?.size??0;
            if(at>=0&&plan.nodes[at].program===6)scratch+=reflectionBytes;
            const liveBytes=textures+scratch;
            if(liveBytes>report.allocatedBytes)throw Error("Graph lifetime overlaps a shared workspace");
            if(liveBytes>report.peakLiveBytes){
                report.peakLiveBytes=liveBytes;
                report.peakPass=passes.length;
            }
            passes.push({stage,textures,scratch,liveBytes});
        };
        // The last prefix entry describes the first delayed command.
        for(let i=0;i<prefix.length-1;i++)emit(prefix[i].stage,i,-1);
        for(let i=0;i<plan.nodes.length;i++){
            const n=plan.nodes[i];
            if(!n.keep||plan.forward&&n.out===19){
                culled.push({command:n.i,program:n.program,out:n.out,reason:n.keep?"forwarded":"no consumer"});
                continue;
            }
            emit(n.program===3?"lighting":n.program===null?"copy":("program "+n.program),prefix.length+i,i);
        }
        return report;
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
            savedBytes:logicalBytes-allocatedBytes,memory:this.memory(allocatedBytes),
            passes:plan?.passes??0,pruned:this.pruned,
            batching:this.batching,merged:this.prefix?.merged??0,mergedAtlas:this.prefix?.mergedAtlas??0,
            attachmentBytes:this.prefix?.attachmentBytes??0,
            prefix:RenderPrefix.inspect(this.prefix?.nodes??[]),
            pinned:[...this.pins],inactive:plan?.inactive.slice()??[],
            forwarded:plan?.forward?[{source:11,target:19}]:[],
            dependencies:RenderPrefix.inspect(plan?.nodes??[]).map(n=>({...n,...this.prefix.inputs(n)})),
            lifetimes:plan?.intervals.map(i=>({...i}))??[]};
    }
    dispose(){
        for(const item of this.pool)item.tex.destroy();
        for(const slot of RenderGraph.temporary)this.host.textures[slot]=null;
        this.pool.clear();
        this.pending.clear();
        this.plans.clear();
        this.prefix=this.last=this.base=null;
    }
}
