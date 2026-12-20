// Optional SDK companion. A replacement canvas is required when changing graphics APIs.
// No dynamic imports, device polling, frame readbacks or automatic network retries.
const guardFault=(code,message)=>Object.assign(new Error(message),{code});
const backendOf=e=>e.backend??(e.device.gpu?"webgpu":"webgl2");

function guardLimits(engine) {
    const {gpu,gl,hdr,timer}=engine.device, features=engine.modules;
    const max=gpu?gpu.limits.maxTextureDimension2D:
        Math.min(gl.getParameter(gl.MAX_TEXTURE_SIZE),gl.getParameter(gl.MAX_RENDERBUFFER_SIZE));
    const attachments=gpu?gpu.limits.maxColorAttachments:
        Math.min(gl.getParameter(gl.MAX_DRAW_BUFFERS),gl.getParameter(gl.MAX_COLOR_ATTACHMENTS));
    const required=features.includes("surfaces")||features.includes("material_layers")?4:3;
    if(!Number.isInteger(max)||max<16||!Number.isInteger(attachments)||attachments<required)
        throw guardFault("limit","The renderer needs 16×16 targets and "+required+" simultaneous colour attachments.");
    let quality=3;
    if(features.includes("shadows")){
        const side=[1024,1536,2048,3072];
        while(quality>=0&&side[quality]>max)quality--;
        if(quality<0)throw guardFault("limit","Shadow maps need at least 1024×1024 textures.");
    }
    const notes=[];
    if(!gpu&&!hdr)notes.push("EXT_color_buffer_float unavailable. Using RGBA8 colour targets.");
    if(features.includes("profiling")&&!(gpu?gpu.features.has("timestamp-query"):timer))
        notes.push("GPU timestamps unavailable. Use CPU timing.");
    if(quality<3)notes.push("Texture dimensions limit shadow quality to "+quality+".");
    return {max:Math.min(4096,Math.floor(max/2)*2),quality,notes};
}

function guardPixels(value) {
    if(!Number.isSafeInteger(value)||value<256)throw new RangeError("maxPixels must fit at least 16×16.");
    return value;
}

function guardView(engine) {
    // GPU objects, temporal data and pending uploads never cross a generation.
    const {quality,debug,selected,grid,taa,fov,replay,resolution}=engine;
    return {quality,debug,selected,grid,taa,fov,replay,resolution,camera:engine.camera.slice()};
}

function guardWatch(engine,onFault) {
    const {gpu}=engine.device;
    if(gpu){
        const error=event=>{
            const cause=event.error;
            onFault(guardFault(cause?.constructor.name==="GPUOutOfMemoryError"?"memory":"device",
                               "WebGPU: "+(cause?.message||"device error")));
        };
        gpu.addEventListener("uncapturederror",error);
        gpu.lost.then(info=>onFault?.(guardFault("lost","WebGPU device lost ("+info.reason+"). "+info.message)));
        return ()=>{gpu.removeEventListener("uncapturederror",error);onFault=null;};
    }
    const lost=event=>{
        event.preventDefault();
        onFault(guardFault("lost","WebGL 2 context lost."));
    };
    engine.canvas.addEventListener("webglcontextlost",lost);
    return ()=>engine.canvas.removeEventListener("webglcontextlost",lost);
}

// Probe once per generation, never on the steady-state frame path.
async function guardFirstFrame(engine) {
    const {gl,gpu}=engine.device;
    engine.reset=true;
    if(gpu){
        gpu.pushErrorScope("validation");
        gpu.pushErrorScope("out-of-memory");
        let memory,invalid;
        try{
            engine.draw(0);
            await gpu.queue.onSubmittedWorkDone();
        }finally{
            [memory,invalid]=await Promise.all([gpu.popErrorScope(),gpu.popErrorScope()]);
        }
        if(memory)throw guardFault("memory",memory.message||"WebGPU allocation failed.");
        if(invalid)throw guardFault("device",invalid.message||"Invalid WebGPU targets.");
        if(engine.device.error)throw engine.device.error;
    }else{
        engine.draw(0);
        const error=gl.getError();
        if(gl.isContextLost())throw guardFault("lost","WebGL 2 context lost during startup.");
        if(error!==gl.NO_ERROR)throw guardFault(error===gl.OUT_OF_MEMORY?"memory":"device",
                                               "WebGL 2 startup error "+error+".");
    }
}

class RendererGuard {
    constructor(sdk,canvas,options){
        if(!sdk?.createEngine||!canvas?.cloneNode)throw new TypeError("Pass a Schwartz SDK and HTML canvas.");
        this.sdk=sdk;
        this.canvas=canvas;
        this.options=options;
        this.backend=options.backend??"auto";
        if(!["auto","webgpu","webgl2"].includes(this.backend))
            throw new RangeError("Choose auto, webgpu or webgl2.");
        if(this.backend==="webgpu"&&!sdk.modules.includes("webgpu"))
            throw new Error("This SDK does not include WebGPU. Build with webgpu or select webgl2.");
        this.maxPixels=guardPixels(options.maxPixels??4096**2);
        this.quality=3;
        this.generation=0;
        this.attempts=0;
        this.engine=null;
        this.active=null;
        this.closed=false;
        this.state=Object.freeze({status:"starting",generation:0});
        this.extent=[Math.max(1,canvas.width),Math.max(1,canvas.height)];
        this.resize();
    }
    _notify(status,reason,detail={}){
        this.state=Object.freeze({status,reason,generation:this.generation,attempts:this.attempts,...detail});
        try{this.options.onState?.(this.state);}catch(error){console.error(error);}
    }
    _release(){
        const slot=this.active;
        this.active=this.engine=null;
        if(!slot)return;
        slot.unwatch?.();
        slot.abort.abort();
        slot.engine?.dispose();
    }
    _check(slot){
        if(this.closed||this.active!==slot)throw guardFault("closed","Renderer session disposed.");
        if(slot.fault)throw slot.fault;
    }
    _fit(engine,limits) {
        const [width,height]=this.extent;
        // The Rust host rounds internal targets up to even dimensions with a minimum of 16.
        const side=Math.min(limits.max,Math.floor(this.maxPixels/16));
        const scale=Math.min(1,side/Math.max(width,height),Math.sqrt(this.maxPixels/(width*height)));
        const edge=n=>Math.max(16,Math.floor(n*scale/2)*2);
        const w=edge(width),h=edge(height);
        const canvas=engine.canvas;
        if(canvas.width!==w||canvas.height!==h){
            canvas.width=w;canvas.height=h;
            engine.reset=true;
        }
        engine.quality=Math.min(engine.quality,limits.quality,this.quality);
        // Backing pixels are already DPR-adjusted. Respect lower internal scales.
        engine.resolution=Math.min(1,engine.resolution??1);
    }
    resize(width,height) {
        if(this.closed)throw new Error("Renderer session disposed.");
        if(width===undefined&&height===undefined){
            const ratio=globalThis.devicePixelRatio||1;
            width=Math.round(this.canvas.clientWidth*ratio);
            height=Math.round(this.canvas.clientHeight*ratio);
        }
        if(!Number.isSafeInteger(width)||!Number.isSafeInteger(height)||width<0||height<0)
            throw new RangeError("Use nonnegative integer backing dimensions.");
        if(!width||!height)return false; // Hidden element. Keep the last complete frame.
        this.extent=[width,height];
        if(this.engine){
            this._fit(this.engine,this.active.limits);
            if(this.state.width!==this.canvas.width||this.state.height!==this.canvas.height)
                this.state=Object.freeze({...this.state,width:this.canvas.width,height:this.canvas.height});
        }
        return true;
    }
    async _replace(reason) {
        const old=this.engine;
        if(old){
            // Capture CPU state only. Use setup to remount levels, textures and optional passes.
            this.snapshot={view:guardView(old),state:this.options.capture?.(old)};
        }
        const {view,state}=this.snapshot??{};
        this._release();
        while(!this.closed){
            const slot={abort:new AbortController()};
            this.active=slot;
            const candidate=this.generation||this.attempts?this.canvas.cloneNode(false):this.canvas;
            const backend=this.nextBackend??this.backend;
            this._notify(this.generation?"recovering":"starting",reason,{backend});
            this._check(slot);
            let phase="create";
            try{
                const engine=await this.sdk.createEngine(candidate,this.options.preset??0,{backend});
                if(this.closed||this.active!==slot){engine.dispose();this._check(slot);}
                slot.engine=engine;
                slot.unwatch=guardWatch(engine,error=>{
                    if(this.active!==slot||this.closed)return;
                    slot.fault=error;
                    slot.abort.abort();
                    if(this.engine===engine)this._fault(error);
                });
                slot.limits=guardLimits(engine);
                this._fit(engine,slot.limits);
                phase="setup";
                await this.options.setup?.(engine,{state,signal:slot.abort.signal,reason});
                this._check(slot);
                if(view)Object.assign(engine,view);
                this._fit(engine,slot.limits);
                phase="frame";
                await guardFirstFrame(engine);
                this._check(slot);
                const previous=this.canvas;
                if(candidate!==previous)previous.replaceWith(candidate);
                this.canvas=candidate;
                this.engine=engine;
                this.snapshot=null;
                this.generation++;
                const omitted=this.backend==="auto"&&!this.sdk.modules.includes("webgpu");
                this._notify("ready",reason,{backend:backendOf(engine),width:candidate.width,height:candidate.height,
                    fallback:engine.fallbackReason??this.fallback??(omitted?"WebGPU omitted from this SDK.":null),
                    notes:Object.freeze(slot.limits.notes)});
                return this;
            }catch(cause){
                const error=slot.fault??cause;
                const actual=slot.engine?backendOf(slot.engine):backend;
                const failed=slot.engine;
                this._release();
                if(this.closed||phase==="setup"&&!slot.fault||!this._retry(error,actual,failed))throw error;
                reason=error.message;
            }
        }
        throw guardFault("closed","Renderer session disposed.");
    }
    _retry(error,actual,failed){
        // Bounded across automatic recoveries. A successful but unstable replacement
        // cannot trigger an endless allocation loop.
        if(this.attempts>=2)return false;
        if(error.code==="memory"){
            this._reduce(failed);
        }else if(this.backend==="auto"&&(actual==="webgpu"||
                  actual==="auto"&&/WebGL 2 is unavailable/.test(error.message))){
            this.nextBackend="webgl2";
            this.fallback=error.message;
        }else if(error.code!=="lost")return false;
        this.attempts++;
        return true;
    }
    _reduce(engine=this.engine){
        const canvas=engine?.canvas??this.canvas;
        this.maxPixels=Math.max(256,Math.floor(Math.min(this.maxPixels,canvas.width*canvas.height)/4));
        this.quality=Math.max(0,(engine?.quality??this.quality)-1);
    }
    _run(reason,error=null){
        if(this.closed)throw new Error("Renderer session disposed.");
        if(this.pending)return this.pending;
        const task=Promise.resolve().then(()=>{
            if(this.closed)throw guardFault("closed","Renderer session disposed.");
            if(error&&!this._retry(error,backendOf(this.engine)))throw error;
            return this._replace(reason);
        }).catch(failure=>{
            this._release();
            if(!this.closed)this._notify("failed",failure.message);
            throw failure;
        }).finally(()=>{if(this.pending===task)this.pending=null;});
        this.pending=task;
        this.completion=task;
        // Internal loss events have no caller to catch a rejection. ready() still rejects.
        task.catch(()=>{});
        return task;
    }
    _fault(error){
        if(this.closed)return;
        if(!this.pending){this._run(error.message,error);return;}
        // A ready observer may synchronously invalidate a just-published device.
        const slot=this.active;
        this.pending.then(()=>{
            if(this.active===slot&&!this.pending&&!this.closed)this._run(error.message,error);
        },()=>{});
    }
    ready(){return this.completion;}
    draw(dt){
        if(this.pending||!this.engine)return false;
        try{
            if(this.engine.device.error)throw this.engine.device.error;
            if(this.engine.device.gl?.isContextLost())throw guardFault("lost","WebGL 2 context lost.");
            this.engine.draw(dt);
            return true;
        }catch(error){
            if(["memory","limit","lost","device"].includes(error.code)||this.engine.device.error){
                this._fault(error);
                return false;
            }
            throw error;
        }
    }
    restart(){
        if(this.pending)return this.pending;
        this.attempts=0;this.nextBackend=null;this.fallback=null;
        return this._run("Warm restart");
    }
    pressure(){
        if(this.pending)return this.pending;
        this._reduce();
        return this._run("Memory pressure");
    }
    dispose(){
        if(this.closed)return;
        this.closed=true;
        this._release();
        this.snapshot=null;
        this._notify("disposed","Session closed");
    }
}

export function guardRenderer(sdk,canvas,options={}){
    return new RendererGuard(sdk,canvas,options)._run("Initial frame");
}
