// CPU-only failure injection for the same graph code that runs in the browser.
// The unstripped feature blocks in this file's input include both optional
// geometry stages. Browser tests separately exercise specialised SDK builds.
import assert from "node:assert/strict";
import {chooseMode} from "./render_policy.mjs";
import {readFileSync} from "node:fs";
import {runInNewContext} from "node:vm";

const source=name=>readFileSync(new URL("../web/"+name+".js",import.meta.url),"utf8");
const {RenderPrefix,RenderGraph}=runInNewContext(source("render-graph")+
    "\n({RenderPrefix,RenderGraph})",{GPUBufferUsage:{STORAGE:128},GPUTextureUsage:{RENDER_ATTACHMENT:1,TEXTURE_BINDING:2,COPY_SRC:4,COPY_DST:8}});
let failures=0;
function reject(fn,message){ assert.throws(fn,message); failures++ }
function host(){
    const h={targets:[],textures:[],memory:{buffer:new ArrayBuffer(4096)},bindings:{},
        reflectionDepth:{},shadowFeedback:{},geometryJobs:{},visibility:{},passes:[]};
    const image=(width,height,format="rgba16float")=>({
        width,height,format,createView(){return {texture:this}},
        destroy(){assert(!this.dead,"Double release");this.dead=true}
    });
    h.gpu={createTexture:({size,format})=>image(...size,format)};
    const target=(id,w=64,height=32,slots=[id],format=1)=>{
        h.targets[id]={width:w,height,slots,format,colors:[]};
        for(const slot of slots)h.textures[slot]={tex:image(w,height)};
    };
    target(6,64,32,[6,7,8,39,9],3);
    target(22,32,16,[22,23,24,40,25],3);
    target(43,128,128);target(27,128,128);target(31,96,64,[31,32]);
    for(const slot of [4,5,20,21,17,18,47,48,54,56,57,59,60,62])target(slot);
    for(const slot of RenderGraph.temporary)target(slot);
    h.pass=(...args)=>{h.passes.push(args)};
    h.draws=()=>{};
    return h;
}

const h=host(),p=new RenderPrefix(h);
reject(()=>p.add("invalid",[6],[6]),/sample its attachment/);
reject(()=>p.add("invalid",[],[6,6]),/Conflicting write/);
reject(()=>p.add("invalid",[],[6],[9]),/Load without/);
reject(()=>p.add("invalid",["commands"],[],[],["commands"]),/Missing current/);
reject(()=>p.record(10,6,17),/Missing current/);
reject(()=>p.record(3,21,4),/Missing current/);
reject(()=>p.record(24,62,0),/Missing current/);
reject(()=>p.lighting(),/Missing primary/);
reject(()=>p.record(14,31,1,6),/Invalid atlas tile/);
reject(()=>p.record(2,27,3,7,0,0,32),/Invalid atlas tile/);
reject(()=>p.record(2,43,3,32,1,32,-2),/Invalid panel index/);
reject(()=>p.record(2,43,3,0,16,32,-2),/Invalid atlas tile/);
p.record(2,43,3,0,1,32,-2);
reject(()=>p.record(2,43,3,1,1,32,-2),/Duplicate atlas tile/);
p.record(2,4,3);
reject(()=>p.record(2,4,3),/Conflicting write/);
p.record(11,6,1);
reject(()=>p.record(11,6,1),/second G-buffer clear/);
p.record(24,62,0);
p.record(12,6,17);
reject(()=>p.lighting(),/Stale resource version/);

const q=new RenderPrefix(h);
reject(()=>q.record(23,60,16,60,0,2,-1),/Invalid radiosity pair/);
reject(()=>q.record(23,60,16,59,31,2,-1),/Invalid radiosity rows/);
reject(()=>q.record(23,60,0,59,0,2,-1),/Missing radiosity load/);
q.record(18,54,0);
q.record(23,60,16,59,0,32,-1);
q.record(23,60,0,59,0,32,1);
reject(()=>q.record(23,59,0,60,0,32,4),/Stale transport/);
assert.equal(q.nodes[2].deps.join(),"0,1");
assert.equal(q.versions.get(60),2);

const compile=ops=>RenderGraph.compile(ops,h.targets,0,new Set());
const present=[9,0,0,19],light=[3,11],resolve=[6,19],glass=[15,19,65],layer=[15,19,81];
reject(()=>compile([light,present]),/Missing transient/);
reject(()=>compile([light,resolve,layer,present]),/Glass depth load/);
reject(()=>compile([light,resolve,[8,14,0,14],present]),/sample its attachment/);
reject(()=>compile([light,resolve,[7,17,0,18],glass,[9,0,0,17]]),/Stale HDR/);
reject(()=>compile([light,resolve,[9,0,0,19,47]]),/stale exposure/);
reject(()=>compile([light,[19,55],[20,56,0,57],[4,10,0,57],resolve,present]),/stale probes/);
assert.equal(compile([light,[99,61],resolve,present]),null);
const plan=compile([light,resolve,resolve,glass,layer,present]);
assert.equal(plan.order.join(),"0,2,3,4,5");
const versions=RenderPrefix.inspect(plan.nodes);
assert.equal(versions.filter(n=>n.out===19).map(n=>n.outputs[0].version).join(),"1,2,3,4");
assert.equal(versions.at(-1).inputs[0].version,4);

const graph=new RenderGraph(h);
graph.set(true,[]);
new Float32Array(h.memory.buffer,320,49)[44]=1;
graph.begin(0,512,80);
reject(()=>graph.execute(),/Missing lighting pass/);
function frame(update){
    graph.upload(35,128);
    graph.upload(35,64);
    graph.begin(0,512,80);
    const trace=graph.prefix;
    const job=h.geometryJobs.current={views:2,candidates:32,batches:3,earlyCalls:1,instanceDepth:update};
    h.visibility={active:true,upload:512,copied:48};
    trace.select(job);
    if(update)trace.record(2,43,3,0,1,32,-2);
    trace.record(11,6,1);
    trace.record(10,6,17);
    trace.record(24,62,0);
    for(const cmd of [light,resolve,glass,layer,present])graph.record(...cmd);
    graph.execute();
    return graph.stats();
}
const a=frame(true),b=frame(false);
const rootStage=a.prefix.findIndex(n=>n.stage==="instanceDepth");
assert(rootStage>=0&&a.prefix.find(n=>n.stage==="occlusion").deps.includes(rootStage));
assert(a.prefix[rootStage].deps.some(i=>a.prefix[i].stage==="hierarchicalZ"));
assert(a.prefix[rootStage].deps.some(i=>a.prefix[i].stage==="classify"));
assert(!b.prefix.some(n=>n.stage==="instanceDepth"));
assert.equal(a.prefix[0].bytes,512+80+128+64);
assert.equal(a.prefix.find(n=>n.stage==="solid").inputs.find(u=>u.slot==="commands").version,2);
assert.equal(a.prefix.find(n=>n.stage==="lighting").inputs.find(u=>u.slot===9).version,4);
assert.equal(a.dependencies[0].prefixInputs.find(u=>u.slot===43).version,1);
assert.equal(b.dependencies[0].prefixInputs.find(u=>u.slot===43).version,0);
assert.equal(b.reused,1);
assert(a.prefix.every((n,i)=>n.deps.every(j=>i>j)));
a.dependencies[0].deps.push(123);
assert(!graph.stats().dependencies[0].deps.includes(123));
const alias=(id,source)=>{
    const textures=h.textures.slice();
    textures[id]=textures[source];
    RenderGraph.validate(graph.last,h.targets,textures);
};
reject(()=>alias(5,4),/Aliased persistent/);
reject(()=>alias(19,17),/Overwriting persistent/);
reject(()=>alias(11,19),/Overlapping graph/);
graph.dispose();
console.log(JSON.stringify({injectedFailures:failures,stages:a.prefix.map(n=>n.stage),cacheHits:b.reused}));

// Exercise the actual geometry and reflection buffer owners with a simulated
// device. Enable every optional branch, skipping corresponding @else clauses.
function full(script){
    const stack=[];
    let active=true;
    return source(script).split("\n").filter(line=>{
        if(line.startsWith("// @if "))stack.push(active);
        else if(line==="// @else")active=stack.at(-1)&&!active;
        else if(line==="// @end")active=stack.pop();
        else return active;
        return false;
    }).join("\n");
}
const usage={STORAGE:128,COPY_SRC:4};
const classes=runInNewContext(full("gpu-geometry")+"\n"+full("reflection-depth")+
    "\n({GpuGeometryJobs,ReflectionDepth})",{GPUBufferUsage:usage});
const test=host(),pool=new RenderGraph(test),live=new Set(),sizes=[];
const pipeline={getBindGroupLayout:()=>({})};
test.gpu.limits={maxBufferSize:2**24,maxStorageBufferBindingSize:2**24};
test.gpu.createBuffer=({label,size,usage})=>{
    const buffer={label,size,usage,destroy(){assert(live.delete(this),"Double buffer release")}};
    live.add(buffer);
    return buffer;
};
test.gpu.createBindGroup=({entries})=>{
    for(const entry of entries)if(entry.binding===10){
        const {buffer,size}=entry.resource;
        assert(live.has(buffer)&&size<=buffer.size);
        sizes.push(size);
    }
    return {};
};
test.group=()=>({});
test.renderGraph=pool;
const ref=test.reflectionDepth=new classes.ReflectionDepth(test);
Object.assign(ref,{fine:pipeline,coarse:pipeline,enabled:true,reason:null});
const geom=test.geometryJobs=Object.assign(Object.create(classes.GpuGeometryJobs.prototype),{
    host:test,bindings:[],buffers:{},tiles:pipeline,sectors:pipeline,filter:pipeline,
    bind:()=>({filter:{}}),traversal:{enabled:false}});
const checkBuffer=(shared,size)=>{
    const target=test.targets[6];
    target.depth={};
    geom.depthBindings({},target);
    assert.equal(geom.pyramid===ref.reserve().buffer,shared);
    assert.equal(sizes.at(-1),size);
    const m=pool.memory(0).buffers;
    assert.equal(m.shared,shared);
    assert.equal(m.savedBytes,shared?size:0);
    assert.equal([...live].reduce((n,b)=>n+b.size,0),m.allocatedBytes+4);
};
pool.set(true,[]);
pool.begin(0);
checkBuffer(true,1020);
assert.equal(live.size,2); // fallback and one shared workspace
geom.traversal.enabled=true;
checkBuffer(false,1020);
assert.equal(live.size,3);
geom.traversal.enabled=false;
checkBuffer(true,1020);
pool.set(true,["pyramid"]);
pool.begin(0);
checkBuffer(false,1020);
pool.set(true,[]);
pool.begin(0);
checkBuffer(true,1020);
const previous=geom.pyramid;
Object.assign(test.targets[6],{width:128,height:96});
test.textures[9]={tex:{width:128,height:96}};
checkBuffer(true,4420);
assert(!live.has(previous));
ref.release("diagnostic");
assert(!geom.pyramid&&!geom.sharedDepth,"Stale borrowed geometry bindings");
ref.reason=null;
pool.set(false,[]);
pool.begin(0);
checkBuffer(false,4420);
geom.releaseDepth();ref.dispose();pool.dispose();
assert.equal(live.size,0);


// Exhaustive combinations of ping-pong destination, explicit pins, duplicate
// writes, four glass copies, post effects and histories across cached frames.
const virtual=host(),runtime=new RenderGraph(virtual),history=[17,18,47,48,56,57];
const originals=history.map(i=>virtual.textures[i]);
new Float32Array(virtual.memory.buffer,320,49)[44]=1;
for(let mask=0;mask<128;mask++){
    runtime.set(true,mask&64?[11,45]:[]);
    runtime.begin(0,512,80);
    runtime.prefix.record(11,6,1);
    const ops=[light],ping=mask&1,hdr=17+ping;
    if(mask&2)ops.push([19,55,0,59],[20,56+ping,0,57-ping],[4,10,0,56+ping]);
    if(mask&4)ops.push([5,13]);
    if(mask&8)ops.push(resolve);
    ops.push(resolve);
    if(mask&16)ops.push(glass,layer,layer,layer);
    ops.push([7,hdr,0,35-hdr]);
    if(mask&32)ops.push([8,14,0,hdr,0],[8,15,0,14,1],[8,16,0,15,2]);
    ops.push([16,46,0,hdr],[17,47+ping,0,48-ping],[9,0,0,hdr,47+ping]);
    for(const cmd of ops)runtime.record(...cmd);
    runtime.execute();
    const s=runtime.stats(),m=s.memory;
    assert.equal(s.pruned,mask&8?1:0);
    assert.equal(m.measuredDeviceBytes,null);
    assert.equal(m.culled.length,s.pruned);
    assert.equal(m.passes[m.peakPass].liveBytes,m.peakLiveBytes);
    assert.equal(Math.max(...m.passes.map(p=>p.liveBytes)),m.peakLiveBytes);
    assert(m.peakLiveBytes<=m.allocatedBytes);
    assert(s.dependencies.every(n=>n.keep||n.program===6));
    for(const item of s.lifetimes)if(item.slot===11&&mask&64)assert.equal(item.physical,11);
    for(const [i,id] of history.entries()){
        assert.equal(virtual.textures[id],originals[i]);
        assert(!virtual.textures[id].tex.dead);
    }
}
runtime.dispose();
console.log(JSON.stringify({topologies:128,disposal:"clean",lateTraversal:"isolated"}));


// Preserve per-tile dependencies and independent clears while joining a pass.
const batching=host();
batching.renderGraph={batching:false};
batching.open={};
const trace=new RenderPrefix(batching);
trace.record(2,43,3,0,0,32,-2);
assert(!trace.join(2,43,3));
batching.renderGraph.batching=true;
for(let i=1;i<9;i++){
    assert(trace.join(2,43,3));
    trace.record(2,43,3,i,i,32,-2,true);
}
assert.equal(trace.merged,8);
assert.equal(trace.mergedAtlas,8);
assert.equal(trace.attachmentBytes,8*8*128*128);
assert.equal(trace.versions.get(43),9);
assert(!trace.join(2,27,3));
assert(!trace.join(2,43,0));
assert.throws(()=>trace.record(2,27,3,2,0,0,16,true),/Invalid joined/);
trace.record(11,6,1);
assert(!trace.join(11,6,1));
assert(trace.join(10,6,17));
trace.record(10,6,17,0,0,0,0,true);
assert.equal(trace.mergedAtlas,8);
assert.equal(trace.merged,9);
batching.open=null;
assert(!trace.join(12,6,17));
for(const changed of [0,1,7]){
    const resident=new RenderPrefix(batching);
    resident.uploads(new Map(),512,80);
    resident.select({views:16,candidates:32,batches:3,changed});
    const rows=resident.nodes.filter(n=>n.stage==="viewUpdate");
    assert.equal(rows.length,changed?1:0);
    assert.equal(rows[0]?.bytes??0,changed*32);
    assert(!resident.nodes.some(n=>n.stage==="tableUpload"));
}
console.log(JSON.stringify({panelPasses:[9,1],refitCases:3}));

const timed=(enabled,cpu,gpu)=>({enabled,cpu_ms:{count:64,p95:cpu},gpu_ms:{count:64,p95:gpu}});
assert(chooseMode([timed(false,4,8),timed(true,5,7)]).enabled);
assert(!chooseMode([timed(false,4,8),timed(true,5,8)]).enabled);
assert(!chooseMode([timed(false,4,8),timed(true,9,7)]).enabled);
assert(!chooseMode([timed(false,4,null),timed(true,3,7)]).complete);
assert(!chooseMode([]).enabled);

{
    const sample=(off,on)=>[timed(false,4,off),timed(true,4,on)];
    const noisy=chooseMode([
        ...sample(8.87,9.26),...sample(11.55,8.79).reverse(),
        ...sample(11.79,15.26),...sample(9.27,10.67).reverse()
    ]);
    assert(noisy.complete&&noisy.on.bottleneckP95<noisy.off.bottleneckP95);
    assert(!noisy.enabled&&noisy.paired.wins===1&&noisy.paired.pairs===4&&noisy.paired.medianDeltaMs>0);
    assert(!chooseMode([...sample(8,5),...sample(7,8)]).enabled);
    assert(!chooseMode([...sample(8,7).reverse(),...sample(7,6),...sample(7,8)]).enabled);
    assert(chooseMode([...sample(8,7).reverse(),...sample(8,6),...sample(7,8)]).enabled);
    const [a,b]=sample(9,8);
    assert(!chooseMode([a,b,a]).complete);
    assert(!chooseMode([a,a,b,b]).complete);
    assert(!chooseMode([{...a,run:1},{...b,run:2}]).complete);
    assert(!chooseMode([a,{...b,gpu_ms:{count:63,p95:8}}]).complete);
    assert(!chooseMode([a,{...b,cpu_ms:{count:-1,p95:4}}]).complete);
    assert(!chooseMode([a,b,null,a]).complete);
}
