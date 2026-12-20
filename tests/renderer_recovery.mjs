// CPU-only failure injection. Actual WebGPU + WebGL 2 checks run separately in
// benchmarks/Surface/recovery.mjs. No drivers, browser, network or downloads here.
import assert from "node:assert/strict";
import {test} from "node:test";
import {execFileSync} from "node:child_process";
import {setImmediate as tick} from "node:timers/promises";
import {fileURLToPath} from "node:url";
import {guardRenderer} from "../web/recovery.mjs";

class Canvas extends EventTarget {
    constructor(width=640,height=360) {
        super();
        this.width=this.clientWidth=width;
        this.height=this.clientHeight=height;
        this.connected=true;
    }
    cloneNode(){return new Canvas(this.width,this.height);}
    replaceWith(canvas){
        assert(this.connected);
        this.connected=false;
        this.replacement=canvas;
    }
    lose(){
        const event=new Event("webglcontextlost",{cancelable:true});
        this.dispatchEvent(event);
        return event.defaultPrevented;
    }
}

class GPU extends EventTarget {
    constructor({side=4096,attachments=8,optional=false,invalid,memory}={}){
        super();
        this.limits={maxTextureDimension2D:side,maxColorAttachments:attachments};
        this.features=new Set(optional?["timestamp-query"]:[]);
        this.lost=new Promise(resolve=>{this.finish=resolve;});
        this.queue={onSubmittedWorkDone:async()=>{}};
        this.errors={validation:invalid,"out-of-memory":memory};
        this.stack=[];
    }
    destroy(){this.finish({reason:"destroyed",message:"test"});}
    pushErrorScope(type){this.stack.push(type);}
    async popErrorScope(){return this.errors[this.stack.pop()]??null;}
}
function context({side=4096,attachments=4,optional=false,error=0}={}){
    const gl={MAX_TEXTURE_SIZE:1,MAX_RENDERBUFFER_SIZE:2,MAX_DRAW_BUFFERS:3,MAX_COLOR_ATTACHMENTS:4,
        NO_ERROR:0,OUT_OF_MEMORY:1285,getError:()=>error,isContextLost:()=>false,
        getParameter:key=>key<3?side:attachments};
    return {gl,hdr:optional,timer:optional};
}

function runtime(overrides=[],modules=["renderer","webgpu","material_layers","profiling","shadows"]){
    const engines=[],calls=[];
    const sdk={modules,async createEngine(canvas,preset,{backend}){
        const index=calls.push({canvas,preset,backend})-1;
        const config=overrides[index]??{};
        if(config.reject)throw config.reject;
        const gpu=backend!=="webgl2"&&modules.includes("webgpu")&&!config.fallback;
        const engine={
            modules,canvas,device:gpu?{gpu:new GPU(config)}:context(config),
            backend:gpu?"webgpu":"webgl2",fallbackReason:config.fallback??null,
            camera:[0,1,2,3,4,5],quality:2,resolution:1,debug:0,taa:true,
            frames:0,disposed:false,
            draw(){
                if(this.disposed)throw Error("Stale draw");
                if(!this.frames)assert(this.reset,"First draw used temporal history");
                this.frames++;
                this.reset=false;
                if(config.drawError)throw config.drawError;
            },
            dispose(){
                assert(!this.disposed,"Engine released twice");
                this.disposed=true;
                this.camera.fill(-1);
                this.device.gpu?.destroy();
            }
        };
        engines.push(engine);
        return engine;
    }};
    return {sdk,calls,engines};
}

test("fresh engine and remount on each generation, no stale camera or device listeners",async()=>{
    const {sdk,calls,engines}=runtime();
    const seen=[],signals=[];
    const s=await guardRenderer(sdk,new Canvas(),{
        backend:"webgpu",preset:4,
        capture:e=>({score:e.score}),
        setup(e,{state,signal}){
            e.score=state?.score??0;
            signals.push(signal);
        },
        onState:state=>seen.push(state.status)
    });
    assert.equal(s.state.status,"ready");
    assert(s.state.notes.some(note=>note.includes("timestamps")));
    s.engine.score=75;
    s.engine.camera[2]=30;
    s.engine.fov=65;
    const first=s.engine;
    const p=s.restart();
    assert.equal(s.restart(),p);
    assert.equal(s.draw(.1),false);
    await p;
    assert.equal(s.generation,2);
    assert.equal(s.engine.score,75);
    assert.equal(s.engine.fov,65);
    assert.equal(s.engine.camera[2],30);
    assert(first.disposed&&signals[0].aborted&&!signals[1].aborted);
    assert.equal(first.canvas.replacement,s.canvas);
    assert.equal(s.draw(.1),true);
    s.engine.device.gpu.destroy();
    await tick();await s.ready();
    assert.equal(s.generation,3);
    assert.deepEqual(calls.map(c=>[c.preset,c.backend]),Array(3).fill([4,"webgpu"]));
    assert.deepEqual(seen,["starting","ready","recovering","ready","recovering","ready"]);
    assert.equal(s.engine.score,75);
    assert(engines.every(e=>e.device.gpu.stack.length===0));
    s.dispose();s.dispose();
    assert(signals.every(signal=>signal.aborted));
    assert(engines.every(e=>e.disposed));
    assert.equal(s.draw(0),false);
    assert.throws(()=>s.restart(),/disposed/);
});

test("auto falls back after WebGPU loss, consumes two retries, then permits explicit restart",async()=>{
    const {sdk,calls}=runtime();
    const s=await guardRenderer(sdk,new Canvas());
    s.engine.device.gpu.destroy();
    await tick();await s.ready();
    assert.equal(s.state.backend,"webgl2");
    assert.match(s.state.fallback,/lost/);
    const old=s.canvas;
    assert(old.lose());
    await s.ready();
    assert.equal(s.state.attempts,2);
    assert(!old.lose(),"Previous listener still active");
    assert(s.canvas.lose());
    await assert.rejects(s.ready(),/context lost/);
    assert.equal(s.state.status,"failed");
    assert.equal(s.engine,null);
    assert.equal(calls.length,3);
    await s.restart();
    assert.equal(s.state.backend,"webgpu");
    assert.equal(s.state.attempts,0);
    assert.equal(s.state.fallback,null);
    s.dispose();
});

test("allocation pressure scales dimensions and quality, no retry of game errors",async()=>{
    const {sdk,engines}=runtime([{memory:{message:"pressure"}}]);
    const s=await guardRenderer(sdk,new Canvas(),{backend:"webgpu"});
    assert(engines[0].disposed);
    assert.deepEqual([s.canvas.width,s.canvas.height,s.engine.quality],[320,180,1]);
    await s.pressure();
    assert.deepEqual([s.canvas.width,s.canvas.height,s.engine.quality],[160,90,0]);
    assert(s.resize(641,359));
    assert(s.canvas.width*s.canvas.height<=160*90);
    s.engine.draw=()=>{throw new Error("game error")};
    assert.throws(()=>s.draw(0),/game error/);
    s.engine.draw=()=>{throw Object.assign(Error("runtime allocation"),{code:"memory"});};
    assert(!s.draw(0));
    await s.ready();
    assert(s.canvas.width*s.canvas.height<=160*90/4);
    s.dispose();
    const gl=await guardRenderer(runtime([{error:1285}]).sdk,new Canvas(),{backend:"webgl2"});
    assert.equal(gl.canvas.width,320);
    gl.dispose();
    const bad=runtime();
    await assert.rejects(guardRenderer(bad.sdk,new Canvas(),{
        setup(){throw Error("broken level");}
    }),/broken level/);
    assert.equal(bad.calls.length,1);
    assert(bad.engines[0].disposed);
});

test("zero and odd sizes, dimension and attachment limits, bounded shadow and temporal targets",async()=>{
    const {sdk}=runtime([{side:1537}]);
    const s=await guardRenderer(sdk,new Canvas(5001,2401));
    assert.equal(s.engine.quality,1);
    assert(s.state.notes.some(note=>note.includes("shadow")));
    assert(s.canvas.width>=1534&&s.canvas.width<=1536);
    assert.equal(s.resize(0,0),false);
    assert.equal(s.resize(641,361),true);
    assert(s.engine.reset);
    assert.deepEqual([s.canvas.width,s.canvas.height],[640,360]);
    assert.throws(()=>s.resize(1,-1),RangeError);
    s.dispose();
    for(const dims of [[8192,17],[2,10000],[25,25],[1920,1080],[16,8]]){
        const guard=await guardRenderer(runtime().sdk,new Canvas(...dims),{maxPixels:1027});
        assert(guard.canvas.width>=16&&guard.canvas.height>=16);
        assert(guard.canvas.width%2===0&&guard.canvas.height%2===0);
        assert(guard.canvas.width*guard.canvas.height<=1027);
        guard.dispose();
    }
    await assert.rejects(guardRenderer(runtime([{side:1000}]).sdk,new Canvas(),{
        backend:"webgpu"
    }),/Shadow maps/);
    await assert.rejects(guardRenderer(runtime([{attachments:3}]).sdk,new Canvas(),{
        backend:"webgl2"
    }),/4 simultaneous/);
    const forced=await guardRenderer(runtime([{attachments:3}]).sdk,new Canvas());
    assert.match(forced.state.fallback,/attachments/);
    assert.equal(forced.state.backend,"webgl2");
    forced.dispose();
});

test("optional feature absence is visible, strict WebGPU never silently switches backend",async()=>{
    const noGpu=runtime([],["renderer"]);
    assert.throws(()=>guardRenderer(noGpu.sdk,new Canvas(),{backend:"webgpu"}),/does not include/);
    assert.throws(()=>guardRenderer(noGpu.sdk,new Canvas(),{maxPixels:0}),RangeError);
    const direct=await guardRenderer(noGpu.sdk,new Canvas());
    assert.match(direct.state.fallback,/omitted/);
    direct.dispose();
    const denied=runtime([{reject:Error("No adapter")}]);
    await assert.rejects(guardRenderer(denied.sdk,new Canvas(),{backend:"webgpu"}),/No adapter/);
    assert.equal(denied.calls.length,1);
    const gl=await guardRenderer(runtime([{fallback:"No suitable WebGPU adapter."}]).sdk,new Canvas());
    assert.match(gl.state.fallback,/adapter/);
    assert(gl.state.notes.some(note=>note.includes("RGBA8")));
    assert(gl.state.notes.some(note=>note.includes("timestamps")));
    gl.dispose();
    const invalid=runtime([{invalid:{message:"invalid bind group"}}]);
    const fallback=await guardRenderer(invalid.sdk,new Canvas());
    assert.equal(fallback.state.backend,"webgl2");
    assert.match(fallback.state.fallback,/bind group/);
    fallback.dispose();
});

test("dispose aborts outstanding remount and cannot publish a partially configured frame",async()=>{
    const {sdk,engines}=runtime();
    let remount;
    const waiting=new Promise(resolve=>{remount=resolve;});
    const s=await guardRenderer(sdk,new Canvas(),{setup(e,{reason,signal}){
        if(reason==="Initial frame")return;
        remount();
        return new Promise(resolve=>signal.addEventListener("abort",resolve,{once:true}));
    }});
    const p=s.restart();
    await waiting;
    s.dispose();
    await assert.rejects(p,/disposed/);
    assert.equal(s.state.status,"disposed");
    assert.equal(s.generation,1);
    assert(engines.every(e=>e.disposed));
    assert.equal(engines[1].frames,0);
});

// Compile the same host branch as build.py, without instantiating a GPU.
function deviceClass(file,className,globals={}){
    const source=execFileSync(process.env.PYTHON??"python3",["-c",
        "from build import specialize\nfrom pathlib import Path\nimport sys\n"+
        "print(specialize(Path(sys.argv[1]),{'layer_target','profiling','transmission'}))",
        "web/"+file],{encoding:"utf8",cwd:fileURLToPath(new URL("../",import.meta.url))});
    return new Function(...Object.keys(globals),source+"\nreturn "+className+";")(...Object.values(globals));
}
const noop=()=>{};

test("WebGL rollback releases provisional objects and retains the complete old target",()=>{
    const WebDevice=deviceClass("device.js","WebDevice");
    const device=Object.create(WebDevice.prototype);
    let status=1,textures=0,frames=0,error=0,failTexture=false,failFrame=false;
    const gl={
        MAX_TEXTURE_SIZE:1,getParameter:()=>1024,
        FRAMEBUFFER_COMPLETE:1,OUT_OF_MEMORY:1285,
        checkFramebufferStatus:()=>status,getError:()=>error,
        createTexture(){if(failTexture)return null;textures++;return {};},
        createFramebuffer(){if(failFrame)return null;frames++;return {};},
        deleteTexture(x){assert(!x.released);x.released=true;textures--;},
        deleteFramebuffer(x){assert(!x.released);x.released=true;frames--;},
        bindFramebuffer:noop,bindTexture:noop,texStorage2D:noop,texParameteri:noop,
        framebufferTexture2D:noop,drawBuffers:noop
    };
    Object.assign(device,{targets:[],textures:[],gl});
    device.target(6,64,64,3);
    const old=device.targets[6],storage=device.textures.slice();
    assert.equal(old.slots.length,5);
    function intact(){
        assert.equal(device.targets[6],old);
        assert.equal(frames,1);
        assert.equal(textures,5);
        for(const slot of old.slots){
            assert.equal(device.textures[slot],storage[slot]);
            assert(!storage[slot].released);
        }
    }
    assert.throws(()=>device.target(6,2048,64,3),{code:"limit"});
    intact();
    failFrame=true;
    assert.throws(()=>device.target(6,128,64,3),{code:"memory"});
    intact();
    failFrame=false;failTexture=true;
    assert.throws(()=>device.target(6,128,64,3),{code:"memory"});
    intact();
    failTexture=false;status=0;
    assert.throws(()=>device.target(6,128,64,3),{code:"limit"});
    intact();
    error=gl.OUT_OF_MEMORY;
    assert.throws(()=>device.target(6,128,64,3),{code:"memory"});
    intact();
    error=0;status=1;
    device.target(6,128,64,3);
    assert.equal(device.targets[6].width,128);
    assert(old.fbo.released&&old.slots.every(slot=>storage[slot].released));
    assert.deepEqual([frames,textures],[1,5]);
});

test("WebGPU target failure leaves no new textures or stale bindings",()=>{
    const WebGpuDevice=deviceClass("webgpu.js","WebGpuDevice",{GPUTextureUsage:{}});
    const device=Object.create(WebGpuDevice.prototype);
    const live=new Set();
    let remaining=Infinity;
    const gpu={limits:{maxTextureDimension2D:1024},createTexture(){
        const tex={
            createView(){
                if(--remaining===0)throw Error("view failed");
                return {tex};
            },
            destroy(){assert(live.delete(tex));}
        };
        live.add(tex);
        return tex;
    }};
    Object.assign(device,{targets:[],textures:[],gpu});
    device.target(6,64,64,3);
    const old=device.targets[6],bindings=device.bindings,storage=device.textures.slice();
    assert.equal(old.slots.length,5);
    assert.throws(()=>device.target(6,2048,64,3),{code:"limit"});
    for(const n of [1,3,5]){
        remaining=n;
        assert.throws(()=>device.target(6,128,64,3),/view failed/);
        assert.equal(live.size,5);
        assert.equal(device.targets[6],old);
        assert.equal(device.bindings,bindings);
        for(const slot of old.slots){
            assert.equal(device.textures[slot],storage[slot]);
            assert(live.has(storage[slot].tex));
        }
    }
    remaining=Infinity;
    device.target(6,128,64,3);
    assert.equal(device.targets[6].width,128);
    assert.notEqual(device.bindings,bindings);
    assert.equal(live.size,5);
    assert(old.slots.every(slot=>!live.has(storage[slot].tex)));
});

test("a denied optional timestamp feature retries once on a fresh adapter, without weakening hardware policy",async()=>{
    for(const mode of ["missing","denied","cancelled","software"]){
        const calls=[];
        let adapters=0;
        const gpu={async requestAdapter(){
            const order=++adapters;
            return {
                info:{isFallbackAdapter:order>1&&mode==="software"},
                features:new Set(mode==="missing"?[]:["timestamp-query"]),
                async requestDevice({requiredFeatures=[]}){
                    calls.push(requiredFeatures);
                    throw Error(order===1?"initial":"retry");
                }
            };
        }};
        const WebGpuDevice=deviceClass("webgpu.js","WebGpuDevice",{globalThis:{navigator:{gpu}}});
        const cancelled=()=>mode==="cancelled"&&calls.length>0;
        await assert.rejects(WebGpuDevice.create({},cancelled),mode==="denied"?/retry/:/initial/);
        assert.equal(adapters,["denied","software"].includes(mode)?2:1);
        assert.deepEqual(calls,mode==="missing"?[[]]:mode==="denied"?[["timestamp-query"],[]]:[["timestamp-query"]]);
    }
});
