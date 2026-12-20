const $=id=>document.getElementById(id);
const viewer=$("viewer"),field=$("field"),photo=$("photo"),canvas=$("screen");
const cameraHint=innerWidth<600?"Drag to move the camera. Tap a method to compare.":"Drag to move · Scroll to zoom · 1 / 2 to compare the same view";
const files=JSON.parse($("bundle").textContent);
$("bundle").remove();
const options=new URL(location.href).searchParams;
const home=[0,2.45,4.8,0,0,54];
let pose=home.slice(),time=0,last=0,mode=options.get("method")==="cards"?"cards":"mesh";
let engine,assets,applied,live=false,busy=false,dirty=false,frame=0,drag,tween;
let playing=!matchMedia("(prefers-reduced-motion: reduce)").matches&&!options.has("still");
const clamp=(x,a,b)=>Math.max(a,Math.min(x,b));
function controls(){
    for(const id of ["cards","mesh"])$(id).setAttribute("aria-pressed",String(mode===id));
    $("motion").disabled=$("home").disabled=!live;
    $("play").toggleAttribute("hidden",playing);
    $("pause").toggleAttribute("hidden",!playing);
    $("motion").title=(playing?"Pause":"Play")+" camera (Space)";
    $("motion").setAttribute("aria-label",(playing?"Pause":"Play")+" camera");
    $("resume").hidden=live||!engine||engine.backend!=="webgl2";
    $("tools").hidden=!live&&$("full").hidden;
    $("motion").hidden=$("home").hidden=!live;
    field.classList.toggle("live",live);
    field.tabIndex=live?0:-1;
}
function showCapture(){
    photo.src=files[mode==="mesh"?"after":"before"];
    canvas.hidden=true;photo.hidden=false;
}
function compareOnly(){
    live=false;playing=false;
    viewer.dataset.mode="capture";
    $("status").textContent="WebGPU captures";
    $("hint").textContent="Live triangle reflections require WebGPU. Compare two fixed captures of the same view.";
    showCapture();controls();
}
function request(){
    if(!live||busy||frame||document.hidden)return;
    frame=requestAnimationFrame(draw);
}
function freeze(){
    playing=false;tween=null;dirty=true;request();
    controls();
}
function activate(){
    live=true;
    applied=null;
    last=0;
    viewer.dataset.mode="live";
    $("status").textContent=engine.backend==="webgpu"?"Live · WebGPU":"Live · WebGL 2";
    $("hint").textContent=engine.backend==="webgpu"?cameraHint:"Live surface cards. Select Triangles to compare fixed WebGPU captures.";
    controls();request();
}
function choose(next){
    if(mode===next&&live)return;
    mode=next;
    if(live){
        // Pin the pose when comparing. The next frame is rendered at the
        // exact same camera coordinates, even if the tour was in progress.
        freeze();
        if(next==="mesh"&&engine.backend!=="webgpu"){compareOnly();return;}
        dirty=true;
        request();
    }else showCapture();
    controls();
}
async function load(key){
    const text=atob(files[key]);
    const src=new Uint8Array(text.length);
    for(let i=0;i<text.length;i++)src[i]=text.charCodeAt(i);
    const stream=new Blob([src]).stream().pipeThrough(new DecompressionStream("gzip"));
    return new Uint8Array(await new Response(stream).arrayBuffer());
}
async function boot(){
    showCapture();controls();
    if(options.has("captures")){compareOnly();return;}
    try{
        const [code,level,full,hall,geometry]=await Promise.all(
            ["sdk","eclipse.scw","eclipse.bin","hall.bin","mechanism.bin"].map(load));
        const url=URL.createObjectURL(new Blob([code],{type:"text/javascript"}));
        try{
            const sdk=await import(url);
            canvas.width=innerWidth<800?960:innerWidth>1440?1920:1280;
            canvas.height=canvas.width*9/16;
            const requested=options.get("backend");
            const backend=["webgpu","webgl2"].includes(requested)?requested:"auto";
            engine=await sdk.createEngine(canvas,0,{backend});
        }finally{URL.revokeObjectURL(url)}
        assets={full,hall,mesh:new Float32Array(geometry.buffer)};
        engine.loadLevel(level);
        engine.quality=2;
        engine.taa=false;
        engine.setRadiance(false);
        engine.setRenderScale?.(100);
        if(engine.backend!=="webgpu"&&mode==="mesh"){compareOnly();return;}
        activate();
    }catch(error){fail(error)}
}
function fail(error){
    console.warn("Eclipse playback",error.message);
    engine?.dispose();engine=null;
    compareOnly();
}
async function draw(now){
    frame=0;
    if(!live||busy)return;
    busy=true;dirty=false;
    try{
        if(mode!==applied){
            engine.setSurfaceCache(mode==="mesh"?assets.hall:assets.full);
            engine.setTraceGeometry(mode==="mesh"?assets.mesh:null);
            engine.configureSurfaceCache({diffuse:0,specular:1});
            engine.reset=true;
            applied=mode;
        }
        if(playing&&tween){
            const x=clamp((now-tween.t0)/800,0,1),k=x*x*(3-2*x);
            pose=home.map((v,i)=>tween.start[i]+(v-tween.start[i])*k);
            if(x===1)tween=null;
        }else if(playing){
            if(last)time+=Math.min(.075,(now-last)/1000);
            const theta=time*Math.PI/14;
            pose=[.49*Math.sin(theta),2.45+.145*Math.sin(2*theta),
                4.8-.22*(1-Math.cos(theta)),0,0,54-6.4*(1-Math.cos(theta))];
        }
        last=now;
        // Keep the mirror centred in the circular frame while the observer
        // moves. The orrery still has real parallax relative to the frame.
        const [x,y,z]=pose;
        pose[3]=Math.atan2(-.76*x,z);
        pose[4]=Math.atan2(.76*(2.45-y),Math.hypot(z,x));
        const active=playing||!!drag;
        const width=innerWidth<800?(active?960:1728):(active?1536:2304);
        if(canvas.width!==width){
            canvas.width=width;
            canvas.height=width*9/16;
            engine.reset=true;
        }
        engine.camera=pose.slice();
        engine.draw(0);
        const device=engine.device;
        if(device.gpu)await device.gpu.queue.onSubmittedWorkDone();
        if(device.error)throw device.error;
        if(live){
            photo.hidden=true;canvas.hidden=false;
            viewer.dataset.method=applied;
        }
    }catch(error){fail(error)}
    finally{busy=false}
    if(live&&(playing||dirty||applied!==mode))request();
}
function reset(){
    if(!live)return;
    freeze();time=0;last=0;pose=home.slice();dirty=true;request();
}
function toggle(){
    if(!live)return;
    if(playing)freeze();
    else{
        tween={start:pose.slice(),t0:performance.now()};
        time=0;last=0;playing=true;controls();request();
    }
}
$("cards").onclick=()=>choose("cards");
$("mesh").onclick=()=>choose("mesh");
$("motion").onclick=toggle;
$("home").onclick=reset;
$("resume").onclick=()=>{mode="cards";activate()};
$("full").hidden=!document.fullscreenEnabled;
$("full").onclick=async()=>{
    try{
        if(document.fullscreenElement)await document.exitFullscreen();
        else await viewer.requestFullscreen();
    }catch{$("full").hidden=true;controls()}
};
document.addEventListener("fullscreenchange",()=>{
    $("full").setAttribute("aria-label",document.fullscreenElement?"Exit fullscreen":"Enter fullscreen");
});
field.addEventListener("pointerdown",e=>{
    if(!live||!e.isPrimary||e.button!==0)return;
    freeze();
    field.setPointerCapture(e.pointerId);
    drag={x:e.clientX,y:e.clientY,pose:pose.slice()};
});
field.addEventListener("pointermove",e=>{
    if(!drag||!e.isPrimary||!live)return;
    pose[0]=clamp(drag.pose[0]-(e.clientX-drag.x)*2.2/field.clientHeight,-.69,.69);
    pose[1]=clamp(drag.pose[1]+(e.clientY-drag.y)*2.2/field.clientHeight,1.95,2.95);
    dirty=true;request();
});
field.addEventListener("lostpointercapture",()=>{drag=null;dirty=true;request()});
field.addEventListener("wheel",e=>{
    if(!live)return;
    e.preventDefault();freeze();
    pose[5]=clamp(pose[5]+Math.sign(e.deltaY)*2.5,26,68);
    dirty=true;request();
},{passive:false});
window.addEventListener("keydown",event=>{
    if(event.ctrlKey||event.altKey||event.metaKey||event.repeat)return;
    if(event.code==="Space"&&event.target.closest("button"))return;
    const action={Digit1:()=>choose("cards"),Digit2:()=>choose("mesh"),KeyR:reset,
        Space:toggle,KeyF:()=>$("full").click()}[event.code];
    if(action){event.preventDefault();action()}
});
window.addEventListener("resize",()=>{dirty=true;request()});
document.addEventListener("visibilitychange",()=>{last=0;if(!document.hidden)request()});
window.addEventListener("pagehide",e=>{if(!e.persisted){live=false;engine?.dispose()}});
boot();
