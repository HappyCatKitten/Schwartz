// Browser controls for the same cooked ocean used by inspect and record.
async function openOcean() {
    const $=id=>document.getElementById(id);
    const canvas=document.querySelector("canvas");
    const params=new URLSearchParams(location.search);
    const capture=params.has("capture");
    const backend=agentCapture?"webgl2":params.get("backend")||"auto";
    const embedded=window.parent!==window;
    const reduced=matchMedia("(prefers-reduced-motion: reduce)").matches;
    const send=(type,data={})=>{if(embedded)parent.postMessage({type:"schwartz:"+type,...data},
        location.protocol==="file:"?"*":location.origin)};
    const {scene,pack,files}=stage;
    const e=await createEngine(canvas,0,{backend});
    const bytes=key=>Uint8Array.from(atob(files[key]),c=>c.charCodeAt(0));
    await e.mountSurfaces(pack,bytes);
    if(files.reflection)e.setReflectionMaps(bytes("reflection"));
    for(const k in files)delete files[k];
    e.quality=3;e.taa=true;
    const sim=createOcean(e,scene);
    const weather=[
        [0,"Clear","sun","5"],[1,"Cloudy","cloud","6"],[5,"Fog","fog","7"],
        [2,"Rain","rain","8"],[3,"Storm","storm","9"],[4,"Heavy storm","squall","0"]
    ];
    const modes={director:"Director",follow:"Chase",survey:"Survey",source:"Original",orbit:"Orbit"};
    let mode=reduced&&!capture?"orbit":"director", auto=!reduced||capture, paused=false, driving=false;
    let az=-.79,el=-.055,radius=22,focus=3.55;
    let prev=performance.now(), frameId, disposed=false, hidden=false, inspecting=false, inspectAt=null;
    let lastInput=prev, dirty=true, fps=60, lastRead=-1, prevShot=-1, lastStorm=0, stopHint=0;
    let helmX=0, helmZ=0, autoQuality=2, scale=1, settling=0;
    let audio=null, ctx=null, loud=false, pointer=null;
    const keys=new Set(), held=new Map(), listeners=new AbortController();
    const listen=(target,type,fn,opts={})=>target.addEventListener(type,fn,{...opts,signal:listeners.signal});
    const clamp=(n,lo,hi)=>Math.max(lo,Math.min(n,hi));
    const camera=()=>sim.camera(mode,az,el,radius,focus);
    const icon=(button,id)=>$(button).querySelector("use").setAttribute("href","#"+id);
    const press=(button,active)=>$(button).setAttribute("aria-pressed",String(active));
    const delay=()=>{lastInput=performance.now();$("hud").classList.remove("away")};
    const choose=(id,seconds=2.7)=>{
        sim.setWeather(id,seconds);
        for(const b of $("sky").children){
            const active=Number(b.dataset.id)===id;
            b.classList.toggle("active",active);
            b.setAttribute("aria-pressed",String(active));
        }
        dirty=true;
    };
    const manualWeather=id=>{
        auto=false;$("tour").checked=false;
        choose(id,paused?0:2.7);
        if(paused)sim.step(0);
        delay();
    };
    const autoKeyframe=shot=>{
        if(auto&&prevShot!==shot){
            const id=[0,0,1,5,2,3,4,0][shot];
            if(sim.preset!==id)choose(id,shot===7?4.7:shot===4?2.1:3.3);
        }
        prevShot=shot;
    };
    const setMode=next=>{
        if(!Object.hasOwn(modes,next))return;
        mode=next;
        $("lens").querySelector("span").textContent=modes[mode];
        e.reset=true;dirty=true;delay();
    };
    const cycle=()=>{const list=Object.keys(modes);setMode(list[(list.indexOf(mode)+1)%list.length])};
    const orbit=()=>{
        if(mode==="orbit")return;
        const b=sim.boat;
        const dx=e.camera[0]-b.position[0],dz=e.camera[2]-b.position[2];
        const dy=e.camera[1]-sim.sea-focus;
        const d=Math.hypot(dx,dz);
        el=clamp(Math.atan2(dy,d),-.15,1.42);
        az=Math.atan2(dz,dx)-b.heading;
        radius=clamp(Math.hypot(dy,d)*Math.tan(e.camera[5]*Math.PI/360)/.374,9,90);
        setMode("orbit");
    };
    const drive=value=>{
        if(value===driving)return;
        driving=value;keys.clear();held.clear();
        press("drive",value);
        $("drive").querySelector("span").textContent=value?"End drive":"Drive";
        $("touch").hidden=!value;
        if(value){
            auto=false;$("tour").checked=false;
            setMode("follow");
            if(paused)pause();
        }else setMode("director");
    };
    const pause=()=>{
        paused=!paused;delay();
        icon("pauseBtn",paused?"play":"pause");
        $("pauseBtn").setAttribute("aria-label",paused?"Resume":"Pause");
        $("pauseBtn").title=(paused?"Resume":"Pause")+" (space)";
        syncAudio();
    };
    const syncAudio=()=>{
        if(ctx&&ctx.state!=="closed"){
            const on=loud&&!paused&&!document.hidden&&!$("guide").open;
            (on?ctx.resume():ctx.suspend()).catch(()=>{});
        }
    };
    const sound=async()=>{
        if(!ctx){
            const Audio=window.AudioContext||window.webkitAudioContext;
            if(!Audio)return;
            ctx=new Audio();
            await ctx.resume();
            audio=createOceanAudio(ctx);
        }
        loud=!loud;syncAudio();press("audio",loud);
        icon("audio",loud?"sound":"mute");
        $("audio").setAttribute("aria-label",loud?"Mute sound":"Enable sound");
    };
    function acoustic(){
        if(!loud||!audio)return;
        const b=sim.boat,s=sim.weather,dx=b.position[0]-e.camera[0],dz=b.position[2]-e.camera[2];
        const distance=Math.hypot(dx,dz,b.position[1]-e.camera[1]);
        const pan=(Math.cos(e.camera[3])*dx+Math.sin(e.camera[3])*dz)/Math.max(.1,distance);
        audio.update({rain:s.rainIntensity,storm:s.stormCloudAmount,speed:Math.abs(b.speed),
                      heave:b.velocity[1],distance,pan,time:sim.time});
        if(sim.strike&&sim.strikeId!==lastStorm){
            audio.thunder(sim.strike.azimuth*Math.PI/180-e.camera[3]);lastStorm=sim.strikeId;
        }
    }
    // The showcase recorder first requests offline stereo audio, then draws
    // the same voyage at fixed time steps. No microphone or remote streams.
    async function renderAudio(){
        if(!capture)throw Error("Open in capture mode first");
        const rate=48000;
        const offline=new OfflineAudioContext(2,rate*sim.duration,rate);
        let clock=0;
        audio=createOceanAudio(offline,()=>clock);loud=true;
        try {
            reset();camera();
            for(let frame=0;frame<60*sim.duration;frame++){
                clock=frame/60;
                if(frame)tick(1/60);
                acoustic();
            }
            const buffer=await offline.startRendering();
            const left=buffer.getChannelData(0),right=buffer.getChannelData(1);
            for(let i=0;i<rate;i++){
                const n=left.length-1-i;
                left[n]*=i/rate;right[n]*=i/rate;
            }
            return {left,right,rate};
        } finally {
            audio.dispose();audio=null;loud=false;
            reset();camera();
        }
    }
    function inspect(value=!inspecting){
        inspecting=value;inspectAt=null;lastRead=-1;
        $("readout").hidden=!value;$("marker").hidden=true;
        press("inspect",value);canvas.classList.toggle("probe",value);
        delay();dirty=true;
    }
    const display=(x,unit)=>x.toFixed(2)+" "+unit;
    function telemetry(now){
        if(!inspecting||now-lastRead<90&&lastRead>0)return;
        lastRead=now;
        const b=sim.boat,[x,,z]=b.position;
        const q=inspectAt?sim.pick(...inspectAt):null;
        const sample=q||sim.sample(x,z);
        const rows=[
            ["Boat speed",display(b.speed*1.943844,"kn")],
            ["Pitch",display(b.pitch*180/Math.PI,"°")],
            ["Roll",display(b.roll*180/Math.PI,"°")],
            ["Wave height",display(sample.height,"m")],
            ["Water depth",display(sample.depth,"m")],
            ["Surface rise",display(sample.velocity[1],"m/s")],
            ["Frame rate",paused?"Paused":Math.round(fps)+" FPS"],
            ["Triangles",Math.round(e.stats[4]).toLocaleString("en")]
        ];
        $("values").replaceChildren(...rows.flatMap(([label,value])=>{
            const dt=document.createElement("dt"),dd=document.createElement("dd");
            dt.textContent=label;dd.textContent=value;return [dt,dd];
        }));
        $("hint").textContent=q?"XZ  "+q.x.toFixed(1)+" / "+q.z.toFixed(1)+" m":
            inspectAt?"Select open water. Showing hull.":"At hull · Click water to sample";
        $("marker").hidden=!q;
    }
    function resize(){
        const q=$("quality").value==="auto"?autoQuality:Number($("quality").value);
        const ratio=canvas.clientWidth/Math.max(1,canvas.clientHeight);
        const limit=[0,680000,1490000,2949120][q]*scale*scale;
        const width=Math.round(Math.min(3840,canvas.clientWidth*devicePixelRatio,Math.sqrt(limit*ratio)));
        const height=Math.round(Math.min(3840,width/ratio));
        e.quality=q;
        if(width&&height&&(canvas.width!==width||canvas.height!==height)){
            canvas.width=width;canvas.height=height;
        }
        $("renderer").textContent=(e.backend==="webgpu"?"WebGPU":"WebGL 2")+" · "+canvas.width+" × "+canvas.height;
        e.reset=true;dirty=true;
    }
    const reset=(id=0)=>{
        sim.reset(id);choose(id,0);prevShot=-1;lastStorm=0;inspectAt=null;
        if(driving)drive(false);
        e.reset=true;dirty=true;
    };
    function restart(){
        auto=!reduced;$("tour").checked=auto;
        if(paused)pause();
        reset();setMode(auto?"director":"orbit");
    }
    function setFlash(allow){sim.lightning=allow;$("bolts").checked=allow;dirty=true}
    const fullscreen=()=>{
        if(embedded)send("full");
        else if(document.fullscreenElement)document.exitFullscreen?.();
        else document.documentElement.requestFullscreen?.().catch(()=>{});
    };
    function clearInputs(){
        pointer=null;keys.clear();held.clear();
        for(const b of $("touch").querySelectorAll("button"))b.classList.remove("down");
    }
    function input(){
        const down=(key,alt)=>Number(keys.has(key)||keys.has(alt)||[...held.values()].includes(key));
        helmZ=down("KeyW","ArrowUp")-down("KeyS","ArrowDown");
        helmX=down("KeyD","ArrowRight")-down("KeyA","ArrowLeft");
    }
    function tick(dt){
        if(!driving&&mode==="director"&&sim.time+dt>=sim.duration){
            const id=auto?0:sim.preset;
            reset(id);send("loop");
        }
        const t=sim.time%sim.duration;
        autoKeyframe(sim.shot(t)+Number(t>=23.7));
        input();
        sim.step(dt,driving?helmZ:1,driving?helmX:0);
        camera();
    }
    function draw(dt=0){
        if(disposed)return;
        camera();sim.draw(dt);
        if(e.device.error)throw new Error(e.device.error.message||String(e.device.error));
        dirty=false;
    }
    function dispose(){
        if(disposed)return;
        disposed=true;cancelAnimationFrame(frameId);
        listeners.abort();audio?.dispose();ctx?.close().catch(()=>{});e.dispose();
    }
    function frame(now){
        if(disposed)return;
        try{
            const interval=(now-prev)*.001;prev=now;
            const dt=clamp(interval,0,.098);
            const playing=!paused&&!document.hidden&&!$("guide").open;
            if(playing&&dt>0){
                if(interval<1)fps+=(1/interval-fps)*.062;
                tick(dt);
                acoustic();
                if($("quality").value==="auto"&&interval<.5){
                    settling+=dt;
                    if(settling>3.5){
                        if(fps<35&&(scale>.7||autoQuality>1)){
                            if(scale>.7)scale-=.14;
                            else {autoQuality=1;scale=.86}
                            resize();
                        }else if(fps>58&&scale<1){
                            scale=Math.min(1,scale+.07);resize();
                        }
                        settling=0;
                    }
                }
            }
            if(playing||dirty)draw(playing?dt:0);
            telemetry(now);
            const hide=hidden||(!paused&&!driving&&!inspecting&&now-lastInput>5200&&!$("hud").matches(":focus-within"));
            $("hud").classList.toggle("away",hide);
            if(driving&&sim.grounded)stopHint=now+1200;
            $("notice").hidden=now>stopHint;
            if(now<=stopHint)$("notice").textContent="Shallow water · Reverse to turn";
            frameId=requestAnimationFrame(frame);
        }catch(error){dispose();oceanError(error)}
    }
    function ui(){
        for(const [id,title,glyph,key] of weather){
            const button=document.createElement("button");
            button.type="button";button.dataset.id=String(id);button.title=title+" ("+key+")";
            button.innerHTML='<svg><use href="#'+glyph+'"/></svg><span>'+title+'</span>';
            button.onclick=()=>manualWeather(id);$("sky").append(button);
        }
        for(const pair of [["KeyA","KeyD"],["KeyS","KeyW"]]){
            const group=document.createElement("div");group.className="group";
            for(const key of pair){
                const button=document.createElement("button");
                const [name,angle]={KeyA:["Port",-90],KeyD:["Starboard",90],KeyW:["Ahead",0],KeyS:["Reverse",180]}[key];
                button.setAttribute("aria-label",name);
                button.innerHTML='<svg viewBox="0 0 24 24" style="transform:rotate('+angle+'deg)"><path d="M12 20V4m-7 7 7-7 7 7"/></svg>';
                button.onpointerdown=ev=>{
                    ev.preventDefault();button.setPointerCapture(ev.pointerId);
                    held.set(ev.pointerId,key);button.classList.add("down");
                };
                button.onlostpointercapture=ev=>{held.delete(ev.pointerId);button.classList.remove("down")};
                group.append(button);
            }
            $("touch").append(group);
        }
        $("pauseBtn").onclick=pause;$("lens").onclick=cycle;
        $("drive").onclick=()=>drive(!driving);
        $("audio").onclick=sound;$("inspect").onclick=()=>inspect();
        $("help").onclick=()=>{clearInputs();$("guide").showModal();syncAudio()};
        $("close").onclick=()=>$("guide").close();
        $("guide").onclose=()=>{syncAudio();delay()};
        $("tour").onchange=()=>{auto=$("tour").checked;prevShot=-1};
        $("bolts").onchange=()=>setFlash($("bolts").checked);
        $("expand").onclick=fullscreen;
        $("quality").onchange=()=>{scale=1;settling=0;resize()};
        $("info").textContent=(sim.ship.asset==="Sable"?"RV Sable · Original research vessel":"Original vessel · Imported hull")+
            " on the L_Dev_Ocean map. Drag to orbit and scroll to zoom. Select a weather preset or let the voyage play.";
        listen(window,"resize",resize);
        listen(window,"blur",clearInputs);
        listen(document,"visibilitychange",()=>{clearInputs();prev=performance.now();syncAudio()});
        listen(window,"pagehide",dispose);
        listen(window,"message",ev=>{
            if(embedded&&ev.source===parent&&(location.protocol==="file:"||ev.origin===location.origin)
                &&ev.data?.type==="schwartz:dispose")dispose();
        });
        listen(window,"pointermove",()=>{if(!hidden)delay()});
        listen(document,"pointerdown",()=>{hidden=false;delay()});
        listen(document,"click",ev=>{if(ev.detail>0)ev.target.closest("button")?.blur()});
        listen(window,"keydown",ev=>{
            if($("guide").open){
                if(ev.code==="Escape"){ev.preventDefault();$("guide").close()}
                return;
            }
            if(ev.metaKey||ev.altKey||ev.ctrlKey||ev.target.tagName==="SELECT")return;
            if(ev.code==="Space"&&ev.target.tagName==="BUTTON")return;
            const code=ev.code;
            const mapped=weather.find(w=>w[3]===ev.key);
            const action={KeyR:restart,KeyF:fullscreen,KeyH:()=>{hidden=!hidden},
                KeyM:sound,KeyI:()=>inspect(),ShiftLeft:()=>inspect(),Space:pause,KeyC:cycle,
                Slash:()=>$("help").click(),Digit1:()=>inspect(true),Digit2:()=>inspect(true),
                Digit3:()=>inspect(true),Digit4:()=>inspect(true)}[code];
            if(code==="Tab"){hidden=false;delay();return}
            if(code==="Escape"&&(driving||inspecting)){
                ev.preventDefault();if(inspecting)inspect(false);else drive(false);return;
            }
            if(["KeyW","KeyS","KeyA","KeyD","ArrowUp","ArrowDown","ArrowLeft","ArrowRight"].includes(code)){
                ev.preventDefault();drive(true);keys.add(code);delay();return;
            }
            if(mapped||action){
                ev.preventDefault();if(ev.repeat)return;
                if(code!=="KeyH")hidden=false;
                delay();
                if(mapped)manualWeather(mapped[0]);else action();
            }
        });
        listen(window,"keyup",ev=>keys.delete(ev.code));
        listen(canvas,"pointerdown",ev=>{
            if(inspecting){
                inspectAt=[ev.clientX/canvas.clientWidth,ev.clientY/canvas.clientHeight];
                $("marker").style.left=100*inspectAt[0]+"%";$("marker").style.top=100*inspectAt[1]+"%";
                lastRead=-1;
            }else{
                canvas.setPointerCapture(ev.pointerId);
                pointer={id:ev.pointerId,x:ev.clientX,y:ev.clientY};
            }
        });
        listen(canvas,"lostpointercapture",()=>pointer=null);
        listen(canvas,"pointermove",ev=>{
            if(!pointer||ev.pointerId!==pointer.id)return;
            orbit();az-=(ev.clientX-pointer.x)*.0065;
            el=clamp(el+(ev.clientY-pointer.y)*.005,-.19,1.44);
            pointer.x=ev.clientX;pointer.y=ev.clientY;dirty=true;
        });
        listen(canvas,"wheel",ev=>{
            ev.preventDefault();orbit();radius=clamp(radius*Math.exp(ev.deltaY*.0012),9,90);
            dirty=true;
        },{passive:false});
    }
    // A repeatable, stepped render can be captured without browser timing drift.
    // Live and capture modes share assets, camera cuts, weather and physics.
    if(agentCapture){
        e.canvas.width=1440;e.canvas.height=810;e.quality=3;
        camera();
        window.schwartz={engine:e,scene,ocean:sim};
        $("start").hidden=true;
        return;
    }
    ui();
    if(params.has("weather")){
        const requested=weather.find(row=>row[1].toLowerCase().replace(" ","-")===params.get("weather")||row[3]===params.get("weather"));
        if(requested){auto=false;reset(requested[0])}
    }
    if(Object.hasOwn(modes,params.get("camera")))mode=params.get("camera");
    setFlash(!reduced||capture);setMode(mode);
    if(["1","2","3"].includes(params.get("quality")))$("quality").value=params.get("quality");
    $("tour").checked=auto;
    choose(sim.preset,0);resize();
    if(capture)e.quality=3;
    for(let i=0;i<4;i++)draw(0);
    if(e.device.gpu)await e.device.gpu.queue.onSubmittedWorkDone();
    $("start").hidden=true;$("hud").hidden=capture;
    const film=window.film={engine:e,simulation:sim,dispose,
        get mode(){return mode},get paused(){return paused},get driving(){return driving},
        get sound(){return loud},get tour(){return auto},
        camera:setMode,weather:manualWeather,reset:restart,pause,
        frame(dt=0){if(!capture)throw Error("Open in capture mode first");if(dt)tick(dt);draw(dt)},
        get ready(){return !disposed}
    };
    if(capture)Object.assign(film,{e,draw:film.frame,renderAudio,aspect:16/9,
        duration:sim.duration,step:2});
    send("ready",{backend:e.backend});
    prev=lastInput=performance.now();
    if(!capture)frameId=requestAnimationFrame(frame);
}
function oceanError(error){
    window.schwartzError=String(error?.message||error);
    const panel=document.getElementById("start");
    panel.hidden=false;panel.querySelector("i").hidden=true;
    document.getElementById("state").textContent=window.schwartzError;
    if(window.parent!==window)parent.postMessage({type:"schwartz:error",message:window.schwartzError},
        location.protocol==="file:"?"*":location.origin);
    console.error(error);
}
openOcean().catch(oceanError);
