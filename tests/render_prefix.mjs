// Try illegal reuse against the live layouts without modifying the device.
function hazards(h,check){
    const graph=h.renderGraph,Prefix=graph.prefix.constructor;
    let caught=0;
    const reject=(why,fn)=>{
        try{fn()}catch(error){
            check(error.message.includes(why),why+": "+error.message);
            caught++;
            return;
        }
        throw Error("Graph accepted "+why);
    };
    const alias=(id,source)=>{
        const textures=h.textures.slice();
        textures[id]=textures[source];
        graph.constructor.validate(graph.last,h.targets,textures);
    };
    reject("Aliased persistent",()=>alias(5,4));
    const early=graph.last.intervals.find(r=>r.slot===11);
    const overlapping={...graph.last,intervals:graph.last.intervals.map(r=>r!==early?r:{...r,physical:19})};
    const textures=h.textures.slice();
    textures[11]=textures[19];
    reject("Overlapping graph",()=>graph.constructor.validate(overlapping,h.targets,textures));
    reject("Mismatched graph",()=>alias(11,19));
    reject("Overwriting persistent",()=>alias(19,35-graph.last.history));
    reject("Incompatible graph",()=>alias(19,9));
    if(graph.last.inactive.length)reject("Aliased inactive",()=>alias(graph.last.inactive[0],4));
    const p=new Prefix(h);
    reject("sample its attachment",()=>p.add("feedback",[6],[6]));
    reject("Missing current",()=>p.record(10,6,17));
    reject("Missing current",()=>p.record(3,21,4));
    reject("Missing current",()=>p.record(24,62,0));
    reject("Missing primary",()=>p.lighting());
    const size=h.targets[43].width/4;
    reject("Invalid panel",()=>p.record(2,43,3,32,1,size,-2));
    reject("Invalid atlas",()=>p.record(2,43,3,0,16,size,-2));
    p.record(2,43,3,0,1,size,-2);
    reject("Duplicate atlas",()=>p.record(2,43,3,1,1,size,-2));
    const target=slot=>({width:4,height:4,slots:[slot]});
    const q=new Prefix({targets:{54:target(54),59:target(59),60:target(60)}});
    reject("Invalid radiosity pair",()=>q.record(23,60,16,60,0,3,-1));
    reject("Invalid radiosity rows",()=>q.record(23,60,16,59,2,3,-1));
    reject("Missing radiosity load",()=>q.record(23,60,0,59,0,3,-1));
    reject("Invalid transport replay",()=>q.record(23,60,0,59,0,4,2));
    q.record(18,54,0);
    q.record(23,60,16,59,0,3,-1);
    q.record(23,60,0,59,0,4,1);
    check(q.nodes[2].deps.join()==="0,1","Replay lost direct light or transport links");
    return caught;
}

// Run via tests/render_graph.mjs --prefix. Each pair compares raw GPU
// readback of presentation, motion, histories and all inspectable targets.
export async function verifyPrefix({trial,reference,both,compare,check,timings,healthy}){
    const engines=[reference,trial],lamps=new Map(),anchors=new Map();
    trial.setRenderGraphBatching(true);
    const data=new Uint8Array(await(await fetch("/outcrop.scmesh")).arrayBuffer());
    for(const e of engines){
        e.actors=[];
        e.setProbe(true);
        e.setShadowPages(true);
        e.setHorizonAO({});
        e.setGpuGeometry(true,true);
        e.setVisibilityBuffer(true);
        e.setGeometryBudget({pages:1});
        await e.mountGeometry(1,data);
        const actor=(kind,x,y,z,size)=>{
            const a=e.createActor(kind,[x,100+y,z]);
            a.splice(9,10,...size,.68,.5,.31,.52,.09,0,-1);
            e.addActor(a);
            return a;
        };
        const anchor=actor(0,0,0,-2,[16,9,.2]);
        anchors.set(e,anchor);
        anchor[2]|=8;
        actor(0,0,-2,0,[15,.1,9]);
        actor(18,-1,-1.5,1,[1,1,1]);
        actor(101,0,0,0,[1.6,1.6,1.6]);
        const lights=[];
        for(let i=0;i<9;i++){
            const light=actor(15,(i%3-1)*2,Math.floor(i/3)-1,3+i*.06,[1,.25,.02]);
            light[2]=512;light[17]=3;light[27]=14;
            lights.push(light);
        }
        lamps.set(e,lights);
        e.setRectLights(true);
        e.updateActors();
    }
    const p=GPUCommandEncoder.prototype,start=p.beginRenderPass;
    let labels=[];
    p.beginRenderPass=function(d){labels.push(d.label);return start.call(this,d)};
    const result={};
    try{
        const s=await compare("shadow tiles, probes and primary geometry");
        result.stages=s.prefix.map(n=>n.stage);
        result.scratch=s.memory.buffers;
        check(result.scratch.shared&&result.scratch.savedBytes>0,
            "Expected storage reuse between early depth and reflections "+JSON.stringify(result.scratch));
        result.labels=labels;
        result.merged=s.merged;
        result.attachmentBytes=s.attachmentBytes;
        check(s.active&&s.merged>=8&&labels.filter(k=>k==="panelDepth").length===10,
            "Expected 9 separate and 1 fused panel pass");
        check(labels.filter(k=>k==="probeFace").length===7,"Expected 6 separate and 1 fused probe pass");
        check(s.prefix.filter(n=>n.stage==="panel").length===9,"Lost panel draws");
        for(const n of ["uploads","tableUpload","classify","indirect","earlyDepth","hierarchicalZ"])
            check(result.stages.includes(n),"Missing "+n);
        for(const n of s.prefix){
            check(n.inputs.every(t=>Number.isInteger(t.version)&&t.version>=0),"Missing input version");
            check(n.outputs.every(t=>Number.isInteger(t.version)&&t.version>0),"Missing output version");
        }
        for(const n of ["occlusion","visibility","solid","horizon","lighting"])
            check(result.stages.includes(n),"Missing "+n+" from "+result.stages.join());
        check(s.prefix.every((n,i)=>n.deps.every(j=>j<i)),"Noncausal dependency");
        const imports=program=>s.dependencies.find(n=>n.program===program).prefixDeps.map(i=>result.stages[i]);
        check(imports(3).includes("panel")&&imports(3).includes("horizon")&&
            imports(6).includes("mirrorLighting"),"Lost current prefix inputs");
        result.rejected=hazards(trial.device,check);
        labels=[];
        const warm=await compare("warm panel atlas");
        const lit=warm.dependencies.find(n=>n.program===3);
        check(lit.prefixInputs.some(t=>t.slot===43&&t.version===0),"Expected cached panel input");
        check(!warm.prefix.some(n=>n.stage==="panel"),"New panel updates on a warm atlas");
        both(e=>{
            e.setVisibilityBuffer(false);e.camera[0]+=.09;
            lamps.get(e)[2][3]+=.3;anchors.get(e)[3]+=.2;e.updateActors();
        });
        const partial=await compare("visible pages without ID resolve");
        check(partial.prefix.filter(n=>n.stage==="probe").length===2,"Partial probe update lost");
        trial.setRenderGraph(true,["pyramid"]);
        const pinned=await compare("pinned early depth");
        result.pinned=pinned.memory.buffers;
        check(!result.pinned.shared&&result.pinned.pyramidBytes>0&&result.pinned.reflectionBytes>0,
            "Overwrote pinned geometry workspace");
        trial.setRenderGraph(true);
        const resumed=await compare("release early depth pin");
        check(resumed.memory.buffers.shared,"Failed to pool unpinned storage");
        both(e=>{e.setHorizonAO({full:true});e.setRenderScale(67)});
        await compare("resized full AO");
        both(e=>{
            e.setShadowPages(false);e.setProbe(false);e.setHorizonAO(null);e.setGpuGeometry(false);
            anchors.get(e)[2]&=~8;anchors.get(e)[3]=0;e.updateActors();
        });
        await compare("disabled effects");
    }finally{p.beginRenderPass=start}
    if(timings){
        // Hold texture reuse, topology, shader compilation, camera and motion
        // fixed. Disable only render-pass joining on the reference.
        reference.setRenderGraph(true);
        reference.setRenderGraphBatching(false);
        try{
            both(e=>{e.canvas.width=960;e.canvas.height=540;e.setRenderScale(100)});
            const frame=async i=>{
                for(const e of i&1?[trial,reference]:engines){
                    for(const lamp of lamps.get(e))lamp[4]+=(i&1) ? .02 : -.02;
                    e.updateActors();e.draw(0);
                    await e.device.gpu.queue.onSubmittedWorkDone();
                }
            };
            for(let i=0;i<16;i++)await frame(i);
            both(e=>e.startProfile({capacity:64}));
            for(let i=0;i<64;i++)await frame(i);
            healthy();
            result.timings=engines.map(e=>{
                const {cpu_ms,gpu_ms}=e.stopProfile().metrics;
                const {merged,attachmentBytes}=e.renderGraphStats();
                return {merged,attachmentBytes,cpu_ms,gpu_ms};
            });
            check(result.timings[0].merged===0&&result.timings[1].merged>=8,"Timing fixture lost panel motion");
        }finally{reference.setRenderGraphBatching(false)}
    }
    return result;
}
