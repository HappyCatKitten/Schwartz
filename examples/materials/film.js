// Four physical camera moves, one mesh and one light rig. Each A/B change
// holds the exact pose until the viewer deliberately resumes playback.
async function launchDynamo(){
    const node=id=>document.getElementById(id);
    const canvas=document.querySelector("canvas"),nav=document.querySelector("nav");
    const views=Array.from(document.querySelectorAll("button[data-view]"));
    const query=new URLSearchParams(location.search),capture=query.has("capture");
    const embedded=window.parent!==window,disk=location.protocol==="file:";
    const reduced=matchMedia("(prefers-reduced-motion: reduce)").matches;
    const requested=query.get("backend");
    const backend=["webgpu","webgl2"].includes(requested)?requested:"auto";

    // Start and end eye.xyz, target.xyz and vertical field of view.
    const moves=[
        [[2.45,1.14,5.68, 0,-.297,0,35],[-1.88,.8,5.95, 0,-.225,0,34]],
        [[-1.42,.51,1.71, -.28,.49,.33,31],[.12,1.17,1.61, .19,.47,.29,32]],
        [[3.09,.12,1.38, 1.43,.32,-.03,31.5],[2.25,1.32,1.81, 1.41,.2,-.08,30.5]],
        [[-1.6,-.93,2.52, -.55,-1.05,.63,30.5],[2.1,-.72,2.13, .70,-1.02,.58,30.5]],
    ];
    const step=8,duration=step*moves.length;
    const view=Number(query.get("view"));
    let time=(Number.isInteger(view)&&view>=1&&view<=moves.length?view-1:0)*step;
    let paused=capture||reduced||query.has("paused"),stopped=false,finish;
    let e,home,last=-1,previous=0,pending=0,frameId=0,timer;
    const index=()=>Math.floor(time/step);

    function gallery(type,info={}){
        if(embedded)parent.postMessage({type:"schwartz:"+type,...info},disk?"*":location.origin);
    }
    function controls(snapshot=false){
        if(!capture)gallery("dynamo",{view:index()+1,finish,paused,snapshot});
    }
    function dispose(){
        if(stopped)return;
        stopped=true;
        clearTimeout(timer);
        cancelAnimationFrame(frameId);
        e?.dispose();
    }
    function fail(error){
        dispose();
        const message=String(error?.message||error);
        node("wait").textContent=message;
        node("wait").dataset.failed="true";
        node("wait").hidden=false;
        gallery("error",{message});
        console.error(error);
    }
    window.addEventListener("pagehide",ev=>{if(!ev.persisted)dispose()});
    if(embedded)window.addEventListener("message",ev=>{
        if(ev.source!==parent||(!disk&&ev.origin!==location.origin))return;
        if(ev.data?.type==="schwartz:dispose")dispose();
        if(ev.data?.type==="schwartz:controls"&&e&&!stopped)controls(true);
    });

    function wake(){
        if(stopped||capture)return;
        nav.classList.remove("idle");
        clearTimeout(timer);
        if(!paused)timer=setTimeout(()=>nav.classList.add("idle"),3500);
    }
    function schedule(){
        if(!capture&&!stopped&&!frameId&&!document.hidden&&(!paused||pending>0))
            frameId=requestAnimationFrame(frame);
    }
    function invalidate(){
        if(stopped)return;
        e.api.rewind_effects?.();
        e.reset=true;
        previous=0;
        pending=24;
        schedule();
    }
    function resize(){
        if(stopped)return;
        const w=Math.max(2,canvas.clientWidth*devicePixelRatio);
        const h=Math.max(2,canvas.clientHeight*devicePixelRatio);
        const budget=capture?8294400:2100000;
        const scale=Math.min(1,4096/w,4096/h,Math.sqrt(budget/(w*h)));
        canvas.width=Math.max(2,Math.round(w*scale/2)*2);
        canvas.height=Math.max(2,Math.round(h*scale/2)*2);
        invalidate();
    }
    function pause(on){
        paused=on;
        previous=0;
        pending=24;
        node("play").classList.toggle("playing",!paused);
        node("play").setAttribute("aria-label",paused?"Play":"Pause");
        wake();
        schedule();
        controls();
    }
    const finishes=node("layers")?["base","graph","layers"]:["base","graph"];
    function setFinish(value){
        if(!finishes.includes(value))throw new RangeError("Choose "+finishes.join(", "));
        if(stopped)return;
        if(value!==finish){
            // Only the cutaway's unused flat tint channels select finishes.
            e.actors[1][12]=Number(value!=="base");
            if(node("layers"))e.actors[1][13]=Number(value==="layers");
            e.updateActors();
            finish=value;
            for(const id of finishes)node(id).setAttribute("aria-pressed",String(id===value));
            invalidate();
        }
        pause(true);
    }
    function seek(seconds){
        if(!Number.isFinite(seconds))throw new TypeError("Invalid time");
        time=(seconds%duration+duration)%duration;
        invalidate();
    }
    function next(n=1){seek((index()+n)*step);pause(true)}
    function draw(dt=0){
        if(stopped)return;
        if(!Number.isFinite(dt)||dt<0)throw new TypeError("Invalid time step");
        if(time+dt>=duration&&!capture)gallery("loop");
        time=(time+dt)%duration;
        const i=index(),[a,b]=moves[i];
        if(last!==i){
            last=i;
            for(let k=0;k<views.length;k++)views[k].setAttribute("aria-pressed",String(k===i));
            invalidate();
            controls();
        }
        const t=time/step-i;
        if(!capture)nav.style.setProperty("--progress",String(t));
        const ease=.5-.5*Math.cos(t*Math.PI);
        const [x,y,z,tx,ty,tz,fov]=a.map((v,k)=>v+(b[k]-v)*ease);
        const dx=tx-x,dy=ty-y,dz=tz-z;
        // Keep the entire pedestal in frame on a phone. In the closer
        // details permit a modest crop so the hardware still fills the view.
        const ratio=Math.max(1,Math.min(i===0?3.7:2.1,1.53*canvas.height/canvas.width));
        const lens=2*Math.atan(Math.tan(fov*Math.PI/360)*ratio)*180/Math.PI;
        // Preserve the packaged f32 pose at the first keyframe. Recomputing
        // yaw from decimal coordinates can move a subpixel silhouette.
        e.camera=time===0?[...home,lens]:[x,y,z,Math.atan2(dx,-dz),Math.atan2(dy,Math.hypot(dx,dz)),lens];
        e.draw(0);
        if(pending>0)pending--;
    }
    function frame(ms){
        frameId=0;
        if(stopped)return;
        const dt=paused||!previous?0:Math.min(.1,(ms-previous)*.001);
        previous=ms;
        try{draw(dt)}catch(error){fail(error);return}
        schedule();
    }

    try{
        e=await createEngine(canvas,0,{backend});
        if(stopped){e.dispose();return}
        if(e.actors[0][1]!==e.actors[1][1]+1)throw Error("Missing generator");
        home=e.camera.slice(0,5);
        e.quality=3;
        e.taa=true;
        e.setRenderScale?.(100);
        const hold=paused;
        resize();
        setFinish(finishes.includes(query.get("finish"))?query.get("finish"):"graph");
        draw();
        pause(hold);
        node("wait").hidden=true;
        nav.hidden=capture;
        if(capture)window.film={e,draw,seek,next,dispose,setFinish,step,duration,
            get time(){return time},get finish(){return finish},get paused(){return paused}};
        gallery("ready",{title:"Dynamo",duration,backend:e.backend});
    }catch(error){fail(error);return}
    window.addEventListener("resize",resize);
    if(capture)return;
    for(const button of views)button.onclick=()=>{seek((Number(button.dataset.view)-1)*step);pause(true)};
    node("play").onclick=()=>pause(!paused);
    for(const id of finishes)node(id).onclick=()=>setFinish(id);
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
            case "KeyA":setFinish("base");break;
            case "KeyB":setFinish("graph");break;
            case "KeyC":if(!node("layers"))return;setFinish("layers");break;
            case "Space":pause(!paused);break;
            case "ArrowLeft":next(-1);break;
            case "ArrowRight":next();break;
            case "Digit1":case "Digit2":case "Digit3":case "Digit4":
                views[Number(ev.code.slice(-1))-1].click();break;
            case "KeyF":if(!node("full").hidden)node("full").click();break;
            case "Escape":if(!embedded)return;gallery("back");break;
            case "BracketLeft":if(!embedded)return;gallery("prev");break;
            case "BracketRight":if(!embedded)return;gallery("next");break;
            default:return;
        }
        ev.preventDefault();wake();
    });
    window.addEventListener("pointermove",wake);
    window.addEventListener("pointerdown",wake);
    document.addEventListener("visibilitychange",()=>{
        previous=0;
        if(!document.hidden&&!stopped)invalidate();
    });
    wake();
}
launchDynamo();
