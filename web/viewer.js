// An orbit camera without a player, physics loop or game controller.
const $=id=>document.getElementById(id);
let engine;
function failed(error) {
    $("boot").hidden=false;
    $("loading-label").textContent=String(error);
// @if webgpu
    if(engine?.backend==="webgpu"){
        const retry=document.createElement("a");
        const url=new URL(location.href);
        url.searchParams.set("backend","webgl2");
        retry.href=url.href;
        retry.style.color="inherit";
        retry.textContent="Restart in WebGL 2";
        $("loading-label").append(document.createElement("br"),retry);
    }
// @end
    console.error(error);
}
async function start(){
    const project=JSON.parse($("project").textContent);
    const canvas=$("view");
// @if webgpu
    const backend=new URLSearchParams(location.search).get("backend")==="webgl2"?"webgl2":"auto";
    engine=new Schwartz(canvas,{backend});
// @else
    engine=new Schwartz(canvas);
// @end
    await engine.init(project?3:0,null,project);
    if(project&&!project.data){
        // A short procedural example for the bare renderer. SDK scenes start blank.
        const object=(kind,position,rotation,size,rgb,metal,glow=0)=>{
            const a=engine.createActor(kind,position);
            a.splice(6,12,...rotation,...size,...rgb,0.28,metal,glow);
            engine.addActor(a);
        };
        object(2,[0,0.17,0],[0,0,0],[4.2,0.34,4.2],[0.2,0.25,0.31],0.5);
        object(4,[0,2.4,0],[14,26,0],[4.7,4.7,1.3],[0.96,0.48,0.13],0.72);
        object(4,[0,2.4,0],[-13,-42,0],[3.4,3.4,1.6],[0.19,0.6,0.79],0.64);
        object(1,[0,2.4,0],[0,0,0],[1.7,1.7,1.7],[0.91,0.95,1.0],0.5);
        engine.updateActors();
        engine.camera=[0,3.8,8.7,0,-0.175,41];
    }
    const keys=new Set();
    if(/swiftshader|llvmpipe/i.test(engine.device.name))engine.resolution=0.58;
    let initial,distance,origin,yaw,pitch,radius;
    function direction() {
        const c=Math.cos(pitch);
        return [Math.sin(yaw)*c,Math.sin(pitch),-Math.cos(yaw)*c];
    }
    function reset(){
        yaw=initial[3]; pitch=initial[4]; radius=distance;
        origin=direction().map((n,i)=>initial[i]+n*distance);
        engine.reset=true;
    }
    function frameScene(){
        initial=engine.camera.slice();
        distance=Math.max(2,Math.min(45,Math.hypot(initial[0],initial[2])/Math.max(0.01,Math.cos(initial[4]))));
        reset();
    }
    frameScene();
    $("reset").onclick=reset;
// @if catalog
    const presets=[0,1,2,4], titles=["Sunken Relay","Red Canyon","Physics Range","Aurora Run"];
    let level=0;
    $("next").onclick=()=>{
        level=(level+1)%presets.length;
        engine.preset(presets[level]);
        $("title").textContent=titles[level];
        frameScene();
    };
// @end
// @if audio
    const sound=new Sound(engine);
    $("sound").onclick=async()=>{
        try {
            await sound.toggle();
            $("sound").textContent=sound.enabled?"Sound on":"Sound off";
            $("sound").setAttribute("aria-pressed",sound.enabled);
        } catch { $("sound").textContent="Audio unavailable"; }
    };
// @end
    const touches=new Map();
    function separation(){
        if(touches.size<2)return 0;
        const [a,b]=touches.values();
        return Math.hypot(a[0]-b[0],a[1]-b[1]);
    }
    function zoom(factor){radius=Math.max(0.5,Math.min(200,radius*factor));}
    canvas.onpointerdown=e=>{
        canvas.setPointerCapture(e.pointerId);
        touches.set(e.pointerId,[e.clientX,e.clientY]);
    };
    canvas.onlostpointercapture=canvas.onpointerup=canvas.onpointercancel=e=>touches.delete(e.pointerId);
    canvas.onpointermove=e=>{
        const prior=touches.get(e.pointerId);
        if(!prior)return;
        const d=separation();
        touches.set(e.pointerId,[e.clientX,e.clientY]);
        if(touches.size>1) {
            if(d)zoom(d/Math.max(1,separation()));
        }else{
            yaw-=(e.clientX-prior[0])*0.006;
            pitch+=(e.clientY-prior[1])*0.006;
        }
    };
    canvas.addEventListener("wheel",e=>{e.preventDefault();zoom(Math.exp(e.deltaY*0.001));},{passive:false});
    window.onkeydown=e=>{
        if(e.key==="r"||e.key==="R")reset();
        if(e.key.startsWith("Arrow"))e.preventDefault();
        keys.add(e.key);
    };
    window.onkeyup=e=>keys.delete(e.key);
    window.onblur=()=>keys.clear();
    canvas.addEventListener("webglcontextrestored",()=>location.reload());
    canvas.addEventListener("webglcontextlost",e=>e.preventDefault());
    let last=performance.now();
    const held=key=>Number(keys.has(key));
    function frame(now){
        try {
            const dt=Math.max(0,Math.min((now-last)/1000,0.1));
            last=now;
            yaw+=dt*1.6*(held("ArrowRight")-held("ArrowLeft"));
            pitch=Math.max(-1.54,Math.min(1.54,pitch+dt*(held("ArrowUp")-held("ArrowDown"))));
            zoom(Math.exp(dt*(held("-")-held("=")-held("+"))));
            const position=direction().map((n,i)=>origin[i]-n*radius);
            engine.camera=[...position,yaw,pitch,initial[5]];
            engine.resize();
            engine.draw(dt);
// @if audio
            sound.pump();
// @end
            $("boot").hidden=true;
            requestAnimationFrame(frame);
        } catch(e) {failed(e);}
    }
    requestAnimationFrame(frame);
}
start().catch(failed);
