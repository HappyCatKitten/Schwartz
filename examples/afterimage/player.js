// The same still, lens, light rig and sample sequence are used on both sides
// of the comparison. Freeze even a moving camera when a tracing mode changes.
async function launchAfterimage(){
    const node=id=>document.getElementById(id);
    const canvas=document.querySelector("canvas"),nav=document.querySelector("nav");
    const query=new URLSearchParams(location.search),capture=query.has("capture");
    const embedded=window.parent!==window,disk=location.protocol==="file:";
    function gallery(type,info={}){
        if(embedded)parent.postMessage({type:"schwartz:"+type,...info},disk?"*":location.origin);
    }
    function failure(error){
        const message=String(error?.message||error);
        node("wait").textContent=message;
        node("wait").dataset.failed="true";
        node("wait").hidden=false;
        gallery("error",{message});
        console.error(error);
    }
    const requested=query.get("backend");
    const backend=["webgpu","webgl2"].includes(requested)?requested:"auto";
    let e;
    try{e=await createEngine(canvas,0,{backend})}catch(error){failure(error);return}
    const supported=e.hierarchicalReflectionStats().supported;
    e.quality=3;
    e.taa=true;
    e.setRenderScale?.(100);
    e.setExposure({strength:0,grade:.27,warmth:-.15,tint:-.08,toe:-.16});
    e.updateSettings();

    // Name, eye, target, vertical FOV, dolly vector. All distances in metres.
    const shots=[
        ["Concourse",[-.79,1.16,4.15],[.51,1.06,-14.5],41.5,[.48,-.22,-1.62]],
        ["Arrival",[-1.11,1.18,.82],[4.05,1.53,-8.48],44,[.76,-.38,-.75]],
        ["Meridian",[.41,.84,-3.02],[-.29,.63,-17.15],46,[-.84,.52,-1.09]],
        ["Terminal",[-.32,1.42,5.46],[.75,1.61,-16],39,[-.74,-.36,-1.45]],
    ];
    const step=8,duration=step*shots.length;
    let paused=true,stopped=false,trace=false,last=-1,previous=0,pending=0,timer,frameId=0;
    let time=Math.max(0,Math.min(shots.length-1,Math.floor(Number(query.get("view"))) - 1||0))*step;
    const index=()=>Math.floor(time/step);

    function invalidate(){
        e.api.rewind_effects?.();
        e.reset=true;
        pending=24;
        schedule();
    }
    function resize(){
        if(stopped)return;
        const w=Math.max(2,innerWidth*devicePixelRatio),h=Math.max(2,innerHeight*devicePixelRatio);
        const scale=Math.min(1,Math.sqrt((capture?8294400:2100000)/(w*h)));
        canvas.width=Math.max(2,Math.round(w*scale/2)*2);
        canvas.height=Math.max(2,Math.round(h*scale/2)*2);
        invalidate();
    }
    function seek(seconds){
        if(!Number.isFinite(seconds))throw new TypeError("Invalid time");
        time=(seconds%duration+duration)%duration;
        previous=0;
        invalidate();
    }
    function draw(dt=0){
        if(stopped)return;
        if(time+dt>=duration)gallery("loop");
        time=(time+dt)%duration;
        const i=index(),[name,origin,at,fov,move]=shots[i];
        if(last!==i){
            node("title").textContent=name;
            node("view").textContent=String(i+1).padStart(2,"0");
            last=i;
            if(!capture)gallery("station",{view:i+1});
            invalidate();
        }
        const dolly=.5-.5*Math.cos(Math.PI*(time/step-i));
        const eye=origin.map((v,k)=>v+move[k]*dolly);
        const [dx,dy,dz]=at.map((v,k)=>v-eye[k]);
        const ratio=Math.max(1,Math.min(1.7,(16/9)*canvas.height/canvas.width));
        const lens=2*Math.atan(Math.tan(fov*Math.PI/360)*ratio)*180/Math.PI;
        e.camera=[...eye,Math.atan2(dx,-dz),Math.atan2(dy,Math.hypot(dx,dz)),lens];
        e.draw(0);
        if(pending>0)pending--;
    }
    function schedule(){
        if(!stopped&&!capture&&!frameId&&!document.hidden&&(!paused||pending))
            frameId=requestAnimationFrame(frame);
    }
    function frame(ms){
        frameId=0;
        if(stopped)return;
        const dt=paused||!previous?0:Math.min(.1,(ms-previous)*.001);
        previous=ms;
        try{draw(dt)}catch(error){dispose();failure(error);return}
        schedule();
    }
    function pause(on){
        paused=on;
        previous=0;
        node("play").classList.toggle("playing",!paused);
        node("play").setAttribute("aria-label",paused?"Play":"Pause");
        invalidate();
    }
    function setTrace(on){
        trace=supported&&on;
        e.setHierarchicalReflections(trace);
        if(!capture&&supported)gallery("station",{trace:trace?"hierarchical":"standard"});
        node("standard").setAttribute("aria-pressed",String(!trace));
        node("hierarchical").setAttribute("aria-pressed",String(trace));
        pause(true);
    }
    function next(n=1){seek((index()+n)*step)}
    function wake(){
        nav.classList.remove("idle");
        clearTimeout(timer);
        timer=setTimeout(()=>nav.classList.add("idle"),3500);
    }
    function dispose(){
        if(stopped)return;
        stopped=true;
        clearTimeout(timer);
        cancelAnimationFrame(frameId);
        e.dispose();
    }
    node("play").onclick=()=>pause(!paused);
    node("prev").onclick=()=>next(-1);
    node("next").onclick=()=>next();
    node("standard").onclick=()=>setTrace(false);
    node("hierarchical").onclick=()=>setTrace(true);
    node("hierarchical").disabled=node("hierarchical").hidden=!supported;
    node("gl").hidden=supported;
    node("full").hidden=!embedded&&!document.fullscreenEnabled;
    node("full").onclick=()=>{
        if(embedded)return gallery("full");
        if(document.fullscreenElement)document.exitFullscreen();
        else document.documentElement.requestFullscreen();
    };
    window.addEventListener("keydown",ev=>{
        if(stopped||ev.altKey||ev.ctrlKey||ev.metaKey||ev.repeat)return;
        if(ev.code==="Space"&&ev.target.tagName==="BUTTON")return;
        switch(ev.code){
            case "KeyA":setTrace(false);break;
            case "KeyB":if(supported)setTrace(true);break;
            case "Space":pause(!paused);break;
            case "ArrowLeft":next(-1);break;
            case "ArrowRight":next();break;
            case "KeyF":if(!node("full").hidden)node("full").click();break;
            case "Escape":if(!embedded)return;gallery("back");break;
            case "BracketLeft":if(!embedded)return;gallery("prev");break;
            case "BracketRight":if(!embedded)return;gallery("next");break;
            default:return;
        }
        ev.preventDefault();wake();
    });
    window.addEventListener("pagehide",ev=>{if(!ev.persisted)dispose()});
    if(embedded)window.addEventListener("message",ev=>{
        if(ev.source===parent&&(disk||ev.origin===location.origin)&&ev.data?.type==="schwartz:dispose")dispose();
    });
    window.addEventListener("resize",resize);
    window.addEventListener("pointermove",wake);
    window.addEventListener("pointerdown",wake);
    document.addEventListener("visibilitychange",()=>{
        previous=0;
        if(!document.hidden&&!stopped)invalidate();
    });
    try{
        resize();setTrace(query.get("trace")!=="standard");
        draw();
        node("wait").hidden=true;
        nav.hidden=capture;
        gallery("ready",{title:"Afterimage",duration,backend:e.backend});
        if(capture)window.film={e,draw,seek,next,dispose,step,duration,get time(){return time},
            setTrace,get trace(){return trace},get paused(){return paused}};
        else wake();
    }catch(error){dispose();failure(error)}
}
launchAfterimage();
