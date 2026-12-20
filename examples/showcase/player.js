// The same frame function drives the live browser tour and fixed-step capture.
const tourUI=id=>document.getElementById(id);
const queryParams=new URLSearchParams(location.search);
const captureMode=queryParams.has("capture");
const mixPose=(a,b,t)=>a.map((v,i)=>v+(b[i]-v)*t);
const satTime=x=>Math.min(1,Math.max(0,x));
const turn=(eye,target,fov)=>{
    const [x,y,z]=target.map((n,i)=>n-eye[i]);
    return [...eye,Math.atan2(x,-z),Math.atan2(y,Math.hypot(x,z)),fov];
};
const timecode=t=>[Math.floor(t/60),Math.floor(t%60)].map(n=>String(n).padStart(2,"0")).join(":");

const embedded=window.parent!==window;
const onDisk=location.protocol==="file:";
const galleryMessage=(name,detail={})=>{
    if(embedded)parent.postMessage({type:"schwartz:"+name,...detail},onDisk?"*":location.origin);
};
function showFailure(error) {
    if(error?.name==="AbortError" && embedded)return;
    galleryMessage("error",{message:String(error?.message||error)});
    console.error(error);
    const loading=tourUI("loading");
    loading.hidden=false;
    loading.style.opacity="1";
    tourUI("state").textContent=String(error?.message||error);
    tourUI("progress").hidden=true;
}

async function startTour(){
    const node=tourUI("stage");
    const hosted=typeof loadHostedStage==="function";
    const {meta,pack,blobs,compact,geometry}=hosted ? await loadHostedStage(node) : JSON.parse(node.textContent);
    if(geometry&&!hosted){
        const mode=queryParams.get("geometry");
        if(["stream","pages","roots"].includes(mode))geometry.mode=mode;
    }
    node.remove();
    const progress=tourUI("progress"),state=tourUI("state"),screen=document.querySelector("canvas");
    const loadingProgress=x=>{progress.value=hosted ? .8+.2*x : x};
    loadingProgress(.03);
    const requested=queryParams.get("backend");
    const backend=["webgpu","webgl2"].includes(requested)?requested:"auto";
    const engine=await createEngine(screen,0,{backend});
    const read=async file=>{
        if(!Object.hasOwn(blobs,file)) throw new Error("Missing texture "+file);
        return decodeBytes(blobs[file]);
    };
    screen.addEventListener("webglcontextlost",event=>{
        event.preventDefault();
        showFailure(new Error("Graphics memory was reset. Reload the page or open the compact edition."));
    });
    engine.quality=compact?2:3;
    engine.setRenderScale?.(100);
    const gains=meta.radiance?pack.materials.map(m=>m[7]):null;
    if(typeof prepareTour==="function")prepareTour(engine,meta,pack);
    state.textContent="Loading materials";
    await engine.mountSurfaces(pack,read,(n,total)=>{loadingProgress(.07+.8*n/total)});
    for(const {file,first,tier} of meta.detail??[]){
        if(compact && tier===2)continue;
        state.textContent="Loading geometry";
        engine.mountDetail(first,tier,await decodePayload(blobs[file]));
        delete blobs[file];
    }
    let settle=0,monitorLighting;
    const pages=geometry?await mountTourGeometry(engine,geometry,compact,blobs,()=>{
        settle=Math.max(5,settle);
    },compact?meta.geometryError:(meta.fullGeometryError??meta.geometryError)):null;
    for(const name of meta.streams??[]){
        const bytes=await decodePayload(blobs[name]);
        if(name===meta.radiance?.file){
            // Capture the active material preset, including the daytime
            // exposure of emissive surfaces. The texels stay shared.
            const view=new DataView(bytes.buffer,bytes.byteOffset,bytes.byteLength);
            const stride=32+8*view.getUint32(0,true)**2;
            if(view.getUint32(4,true)!==pack.materials.length||8+stride*pack.materials.length!==bytes.length)
                throw new Error("Lighting and surface tables do not match.");
            for(const [i,m] of pack.materials.entries()){
                const offset=8+stride*i;
                // Use the time-averaged energy of a half-wave flicker.
                const gain=Math.min(4096,view.getFloat32(offset+8,true)*(gains[i]?m[7]/gains[i]:0)*(m[8]&8?1/Math.PI:1));
                for(const [k,v] of [m[10],m[11],gain,view.getFloat32(offset+12,true),...m.slice(0,3),m[6]].entries())
                    view.setFloat32(offset+4*k,v,true);
            }
            engine.configureRadiance({...meta.radiance,maps:bytes});
        }else if(name===meta.surfaceCache?.file){
            state.textContent="Loading surface lighting";
            engine.setSurfaceCache(bytes);
        }else{
            engine.mountInstances(new Float32Array(bytes.buffer,bytes.byteOffset,bytes.length/4));
        }
        delete blobs[name];
    }
    const tour=createTour(engine,meta,compact);
    if(meta.reflections){
        const which=new URLSearchParams(location.search).get("light")==="day"?"day":"night";
        const capture=await decodePayload(blobs[which+".scre"]);
        engine.setReflectionMaps(capture);
        const options=tour.options;
        tour.options=register=>{
            register("reflections","Local reflections","Show scenery beyond the frame in polished surfaces.",true,
                enabled=>engine.setReflectionMaps(enabled?capture:null));
            options?.(register);
        };
    }
    for(const name in blobs)delete blobs[name];
    const {shots,step=4}=tour, duration=step*shots.length;
    const reduced=matchMedia("(prefers-reduced-motion: reduce)").matches;
    const about=tourUI("about"),track=tourUI("track"),audio=tourUI("audio"),toggle=tourUI("toggle");
    const score=createScore(tour.score,duration);
    let at=0,mode=0,rig=0,last=-1,previous=0,paused=reduced&&!captureMode;
    let sound=false,drag=null,stopped=false,free=null,timeout=0,scale=1;
    const keys=new Set();
    const panel=tourUI("panel"),effects=tourUI("effects");
    const inputs=new Map();
    function inspect(open){
        if(effects.hidden)return;
        panel.hidden=!open;
        if(open)pages?.update();
        if(open&&monitorLighting)settle=Math.max(24,settle);
        effects.setAttribute("aria-expanded",String(open));
        if(open)keys.clear();
        previous=0;
        score.set(sound&&!paused&&!open&&!about.open,at);
        reveal();
    }
    function option(id,label,description,value,change,choices=null){
        const row=document.createElement("label");
        const title=document.createElement("span");
        const help=document.createElement("small");
        const input=document.createElement(choices?"select":"input");
        title.textContent=label;help.textContent=description;
        if(description)title.append(help);
        input.id="fx-"+id;
        input.setAttribute("aria-label",label);
        if(choices){
            for(const [k,v] of Object.entries(choices))input.add(new Option(v,k));
            input.value=value;
        }else{
            input.type="checkbox";
            input.checked=value;
        }
        inputs.set(id,input);
        input.onchange=()=>{
            change(choices?input.value:input.checked);
            engine.reset=true;
            // Refill temporal history and the sliced GI cache while the
            // clock is stopped. Do not advance the tour or the soundtrack.
            settle=24;
            if(captureMode)draw();
        };
        row.append(title,input);tourUI("options").append(row);
        effects.hidden=false;
        return help;
    }
    function resize(){
        if(captureMode)return;
        const max=compact?1334:2048;
        const w=screen.clientWidth,h=screen.clientHeight;
        const factor=Math.min(devicePixelRatio,max/w,(compact?850:1170)/h)*scale;
        screen.width=Math.max(2,Math.round(w*factor/2)*2);
        screen.height=Math.max(2,Math.round(h*factor/2)*2);
        engine.reset=true;
    }
    function controls(){
        const label=mode===0?"Film":mode===1?"Original":"Free flight";
        const id=mode===0?Math.floor(at/step)+1:rig+1;
        const count=mode===0?shots.length:meta.cameras.length;
        tourUI("mode").textContent=label;
        tourUI("view").setAttribute("aria-label",label+" · Change camera mode");
        toggle.setAttribute("aria-label",paused?"Play":"Pause");
        audio.setAttribute("aria-pressed",String(sound));
        track.hidden=mode!==0;
        tourUI("status").textContent=mode===2?"Drag to look · WASD to fly":(mode===1?"Original camera ":"Shot ")+id+" / "+count;
        tourUI("time").textContent=mode===0?timecode(at)+" / "+timecode(duration):label;
        if(!mode){
            track.value=at/duration;
            track.style.setProperty("--progress",(100*at/duration)+"%");
        }
    }
    function reveal(){
        clearTimeout(timeout);
        document.body.classList.remove("idle");
        if(!paused&&!about.open)timeout=setTimeout(()=>{
            if(!about.open && panel.hidden && !document.querySelector("button:focus-visible,input:focus-visible"))
                document.body.classList.add("idle");
        },2400);
    }
    function fly(dt){
        const d=(a,b)=>Number(keys.has(a))-Number(keys.has(b));
        const forward=d("KeyW","KeyS"),side=d("KeyD","KeyA");
        const speed=(keys.has("ShiftLeft")||keys.has("ShiftRight")?14:3.75)*dt;
        const y=free[3],p=free[4],f=Math.cos(p)*forward;
        free[0]+=speed*(Math.sin(y)*f+Math.cos(y)*side);
        free[1]+=speed*(Math.sin(p)*forward+d("KeyE","KeyQ"));
        free[2]+=speed*(-Math.cos(y)*f+Math.sin(y)*side);
    }
    function draw(delta=0,move=delta){
        const s=engine.settings;
        if(!mode){
            if(at+delta>=duration)galleryMessage("loop");
            at=(at+delta)%duration;
        }
        let index=Math.floor((at+1.e-7)/step)%shots.length;
        let ratio=screen.width/screen.height;
        let k=mode===0?index:100+rig+100*mode;
        let lens=0,focus=12;
        if(mode===0){
            let t=satTime((at-index*step)/step);
            t=t*.78+.22*t*t*(3.-2.*t);
            const [a,b,c,d,from,to=from,aperture=1.3,near=0,far=near,arc,aimArc]=shots[index];
            const eye=mixPose(a,b,t), target=mixPose(c,d,t);
            if(arc)for(let i=0;i<3;i++)eye[i]+=arc[i]*4*t*(1-t);
            if(aimArc)for(let i=0;i<3;i++)target[i]+=aimArc[i]*4*t*(1-t);
            const fov=(from+(to-from)*t)*Math.PI/360;
            const lensAngle=2*Math.atan(Math.tan(fov)*Math.min(1.43,Math.max(.82,(32/15)/ratio)))*180/Math.PI;
            engine.camera=turn(eye,target,lensAngle);
            focus=near>0?near+(far-near)*t:Math.hypot(...target.map((x,i)=>x-eye[i]));
            lens=aperture;
        }else if(mode===1){
            engine.camera=meta.cameras[rig].slice();
        }else{
            fly(move);engine.camera=free.slice();
        }
        s[35]=focus;
        s[36]=lens*(screen.height/900);
        tour.update?.(at,index,mode,delta);
        engine.updateSettings();
        if(k!==last){last=k;engine.reset=true}
        engine.draw(delta);
        pages?.update();
        if(!captureMode)controls();
    }
    function refresh(){
        engine.reset=true;
        if(paused)settle=24;
        if(paused || !mode)draw();
        controls();reveal();
    }
    function go(next){
        if(next===2)free=engine.camera.slice();
        mode=next;
        document.body.classList.toggle("original",mode===1);
        resize();refresh();
    }
    function change(offset){
        if(mode===1)rig=(rig+offset+meta.cameras.length)%meta.cameras.length;
        else{
            at=((Math.floor(at/step)+offset+shots.length)%shots.length)*step;
            if(mode===2)return go(0);
        }
        refresh();
    }
    function pause(){
        paused=!paused;previous=0;
        if(paused)settle=24;
        score.set(sound&&!paused,at);
        controls();reveal();
    }
    function tick(now){
        if(stopped)return;
        const dt=previous?Math.min(.1,Math.max(0,(now-previous)/1000)):0;
        previous=now;
        const running=panel.hidden&&(!paused||mode===2&&keys.size);
        if(!document.hidden&&!about.open&&(running||settle)){
            if(settle)settle--;
            try{
                draw(!running||paused?0:dt,running?dt:0);
                if(!running)monitorLighting?.();
            }catch(err){showFailure(err);return}
        }
        requestAnimationFrame(tick);
    }
    function soundToggle(){
        sound=!sound;
        try{score.set(sound&&!paused,at)}
        catch{sound=false;audio.title="Audio unavailable"}
        controls();reveal();
    }
    function dialog(){
        if(about.open)about.close();
        else{about.showModal();score.set(false,at);reveal()}
    }
    function full(){
        if(embedded){galleryMessage("full");return}
        if(document.fullscreenElement)document.exitFullscreen().catch(()=>{});
        else document.documentElement.requestFullscreen?.().catch(()=>{});
    }
    // The full-screen diagnostic views share one output. Clear the
    // previous choice in the panel whenever a different pass is selected.
    function diagnostic(view){
        engine.debug=view;
        const contact=inputs.get("ao-view"),bounce=inputs.get("indirect");
        if(contact)contact.checked=view===3;
        if(bounce)bounce.checked=view===4;
        const cache=inputs.get("cache-view");
        if(view&&cache&&cache.value!=="lit"){
            cache.value="lit";
            cache.onchange();
        }
    }
    if(meta.surfaceCache){
        const views={lit:0,probes:1,gloss:2,coverage:3,cards:4};
        const preset=queryParams.get("lighting");
        let diffuse=preset!=="classic",specular=diffuse;
        let mode=Object.hasOwn(views,preset)?preset:"lit";
        const apply=()=>engine.configureSurfaceCache({
            diffuse:diffuse?1:0,specular:specular?1:0,emission:meta.surfaceCache.emission??1,view:views[mode]
        });
        apply();
        option("cache-view","Lighting view","Pink marks gaps in the captured surfaces.",mode,value=>{
            if(value!=="lit")diagnostic(0);
            mode=value;apply();
        },{lit:"Final",probes:"Probes",gloss:"Gloss rays",coverage:"Coverage",cards:"Lit cards"});
        option("gather","Screen probes","Trace bounce rays across the screen and into the city.",diffuse,on=>{
            diffuse=on;apply();
        });
        option("gloss","World rays","Trace reflections beyond the camera.",specular,on=>{
            specular=on;apply();
        });
        if(engine.setAdaptiveProbes){
            const adaptive=queryParams.get("adaptive")==="1";
            engine.setAdaptiveProbes(adaptive);
            option("adaptive","Adaptive probes","Find thin surfaces between screen probes.",adaptive,
                enabled=>engine.setAdaptiveProbes(enabled));
        }
        let count=0,bounceInfo,graphInfo,linkInfo;
        if(engine.setRadiosity){
            const b=queryParams.get("bounces");
            count=["1","2","4"].includes(b)?Number(b):0;
            engine.setRadiosity(count);
            bounceInfo=option("bounces","Extra bounces","Reflect diffuse light between surfaces.",String(count),
                n=>{
                    count=Number(n);
                    engine.setRadiosity(count);
                    if(linkInfo)inputs.get("links").disabled=!count;
                },{"0":"Off","1":"1","2":"2","4":"4"});
        }
        if(engine.backend==="webgpu"&&engine.setTransportLinks){
            // This city's 197,171 cards need 33.2 MiB at Ultra. Allow
            // two complete iterations per edit at both quality levels.
            // Budget two complete updates per lamp edit at up to 20 rays.
            // The GPU pads each row to 512 cards and uses two extra records.
            const capacity=Math.ceil(engine.lightingStats().surfaceCache.cards/512)*512;
            const cache=enabled=>engine.setTransportLinks(enabled,{
                maxBytes:capacity*22*8,maxLookups:capacity*20*2
            });
            const links=queryParams.get("links")==="1";
            cache(links);
            linkInfo=option("links","Reuse ray hits","Update bounced light when a lamp moves.",links,cache);
            inputs.get("links").disabled=!count;
        }
        if(engine.backend==="webgpu"&&engine.setHierarchicalReflections){
            const sharp=queryParams.get("rays")==="hierarchical";
            engine.setHierarchicalReflections(sharp);
            option("hierarchical","Fine reflections","Follow thin features in polished surfaces at High and Ultra.",
                sharp,on=>engine.setHierarchicalReflections(on));
        }
        if(engine.backend==="webgpu"&&engine.setRenderGraph){
            const graph=queryParams.get("graph")==="1";
            engine.setRenderGraph(graph);
            graphInfo=option("graph","Reuse textures","Share memory between render passes.",graph,
                enabled=>engine.setRenderGraph(enabled));
        }
        if(bounceInfo||graphInfo)monitorLighting=()=>{
            if(bounceInfo){
                let label="Reflect diffuse light between surfaces.";
                if(count){
                    const {radiosity:r,transportLinks:links}=engine.lightingStats();
                    // A slice writes only part of one bounce. After the last
                    // slice the next frame publishes it to the screen gather.
                    if(r.active&&(r.written||links?.iterations))settle=Math.max(24,settle);
                    label=r.active?r.visible+" of "+count+" bounces complete.":"Enable screen probes or world rays.";
                }
                if(bounceInfo.textContent!==label)bounceInfo.textContent=label;
            }
            if(linkInfo&&!panel.hidden){
                const links=engine.lightingStats().transportLinks;
                const label=!count?"Choose an extra bounce first.":
                    !links.enabled?"Reuse surface hits during light changes.":
                    links.ready?"Ready · "+(links.allocatedBytes/1048576).toFixed(1)+" MiB cached.":
                    links.state==="recording"?"Recording surface hits…":"Using ordinary tracing.";
                if(linkInfo.textContent!==label)linkInfo.textContent=label;
            }
            if(graphInfo&&!panel.hidden){
                const g=engine.renderGraphStats();
                const label=g.active?(g.savedBytes/1048576).toFixed(1)+" MiB saved in render targets.":
                    "Share memory between render passes.";
                if(graphInfo.textContent!==label)graphInfo.textContent=label;
            }
        };
    }
    if(meta.radiance){
        option("radiance","Dynamic bounce","Light from surfaces beyond the screen.",true,on=>engine.setRadiance(on));
        option("indirect","Indirect view","Isolate bounced light.",false,on=>diagnostic(on?4:0));
    }
    if(engine.setHorizonAO){
        const modes={standard:"Standard",half:"Horizon · half",full:"Horizon · full",off:"Off"};
        const name=queryParams.get("ao"),view=queryParams.get("aoView")==="1";
        const method=Object.hasOwn(modes,name)?name:"standard";
        const apply=value=>engine.setHorizonAO(value==="standard"?null:
            value==="off"?{strength:0}:{full:value==="full"});
        option("ao","Contact shading","Trace blocked ambient light at half or full resolution.",
            method,apply,modes);
        option("ao-view","Occlusion view","Inspect contact shadows without surface colour.",
            view,on=>diagnostic(on?3:0));
        if(method!=="standard")apply(method);
        if(view)diagnostic(3);
    }
    pages?.controls(option);
    tour.options?.(option);
    if(tour.exposure && engine.setExposure){
        const preset=tour.exposure;
        let meter=true,grade=true;
        const apply=()=>engine.setExposure({...preset,
            strength:meter?preset.strength:0,grade:grade?preset.grade:0});
        apply();
        option("meter","Auto exposure","Adapt to bright and shaded areas.",meter,on=>{
            meter=on;apply();
        });
        option("grade","Film colour","Adjust shadow tones and highlight roll-off.",grade,on=>{
            grade=on;apply();
        });
    }
    if(tour.canopy&&engine.setCanopy){
        const preset=tour.canopy;
        let leaves=true,gusts=true;
        const apply=()=>engine.setCanopy({...preset,
            transmission:leaves?preset.transmission:0,motion:gusts?preset.motion:0});
        apply();
        option("leaves","Leaf transmission","Let sunlight through leaves and petals.",leaves,on=>{
            leaves=on;apply();
        });
        option("gusts","Wind","Bend stems and leaves in the breeze.",gusts,on=>{
            gusts=on;apply();
        });
    }
    if(tour.aerial&&engine.setAerial){
        engine.setAerial(tour.aerial);
        option("aerial","Aerial perspective","Scatter sunlight through the air.",true,on=>
            engine.setAerial(on?tour.aerial:null));
    }
    if(engine.setRenderScale){
        option("scale","Render scale","Shading resolution per axis. The display stays full size.","100",
            value=>engine.setRenderScale(Number(value)),{"100":"100%","75":"75%","67":"67%","50":"50%"});
    }
    if(engine.modules.includes("taa")){
        option("temporal","Temporal AA","Combine samples across frames to steady thin detail.",engine.taa,
            enabled=>{engine.taa=enabled});
    }
    effects.onclick=()=>inspect(panel.hidden);
    tourUI("panel-close").onclick=()=>{inspect(false);effects.focus()};
    document.addEventListener("pointerdown",e=>{
        if(!panel.hidden&&!panel.contains(e.target)&&!effects.contains(e.target))inspect(false);
    },true);
    const action={toggle:pause,prev:()=>change(-1),next:()=>change(1),audio:soundToggle,
        view:()=>go((mode+1)%3),info:dialog,close:dialog,full};
    for(const [name,fn] of Object.entries(action))tourUI(name).addEventListener("click",fn);
    if(!document.fullscreenEnabled||embedded)tourUI("full").hidden=true;
    if(embedded){
        document.body.classList.add("embedded");
        document.querySelector("header.hud").hidden=true;
        tourUI("audio").before(tourUI("view"));
    }
    tourUI("notes").textContent=meta.notes;
    track.oninput=()=>{at=Math.min(duration-1e-4,Number(track.value)*duration);refresh()};
    track.onchange=()=>score.set(sound&&!paused,at);
    about.onclose=()=>{previous=0;score.set(sound&&!paused,at);reveal()};
    const hot={Space:pause,ArrowLeft:action.prev,ArrowRight:action.next,KeyF:full,KeyM:soundToggle,
        KeyH:dialog,KeyC:action.view,Escape:()=>go(0)};
    document.addEventListener("keydown",event=>{
        if(about.open&&event.code==="Escape"){
            event.preventDefault();
            about.close();
            return;
        }
        if(event.metaKey||event.ctrlKey||event.altKey||about.open)return;
        if(event.code==="KeyR"&&!effects.hidden){
            if(!event.repeat)inspect(panel.hidden);
            event.preventDefault();return;
        }
        if(!panel.hidden){
            if(event.code==="Escape"){event.preventDefault();inspect(false);effects.focus()}
            return;
        }
        if(embedded && (event.code==="Escape"||event.code==="BracketLeft"||event.code==="BracketRight")){
            event.preventDefault();
            if(!event.repeat)galleryMessage(event.code==="Escape"?"back":event.code==="BracketLeft"?"prev":"next");
            return;
        }
        let code=event.code;
        if(event.target===track && (code==="ArrowLeft"||code==="ArrowRight"))return;
        if(hot[code]){
            if(code==="Space"&&event.target.matches("button:focus-visible"))return;
            event.preventDefault();
            if(!event.repeat)hot[code]();
        }else if(["KeyW","KeyA","KeyS","KeyD","KeyQ","KeyE","ShiftLeft","ShiftRight"].includes(code)){
            if(mode!==2 && !code.startsWith("Shift"))go(2);
            keys.add(code);
        }
    });
    document.addEventListener("keyup",event=>keys.delete(event.code));
    window.addEventListener("blur",()=>{drag=null;keys.clear()});
    document.addEventListener("visibilitychange",()=>{
        previous=0;score.set(sound&&!paused&&!about.open&&!document.hidden&&panel.hidden,at);
    });
    screen.onpointerdown=event=>{
        screen.setPointerCapture(event.pointerId);
        drag={x:event.clientX,y:event.clientY,moved:false};
    };
    screen.onpointermove=event=>{
        if(!drag)return;
        const dx=event.clientX-drag.x,dy=event.clientY-drag.y;
        if(!drag.moved && Math.abs(dx)+Math.abs(dy)<4)return;
        if(mode!==2)go(2);
        drag={x:event.clientX,y:event.clientY,moved:true};
        free[3]-=dx*.004;
        free[4]=Math.max(-1.54,Math.min(1.54,free[4]+dy*.004));
        if(paused)draw();
    };
    screen.onpointerup=()=>{if(drag&&!drag.moved)pause();drag=null};
    screen.onpointercancel=()=>{drag=null};
    screen.onwheel=event=>{
        event.preventDefault();
        if(mode!==2)go(2);
        free[5]=Math.max(17,Math.min(94,free[5]*Math.exp(.001*event.deltaY)));
        if(paused)draw();
    };
    window.addEventListener("pointermove",reveal);
    window.addEventListener("pointerdown",reveal);
    window.addEventListener("resize",()=>{resize();if(paused)draw()});
    function dispose(){
        if(stopped)return;
        stopped=true;
        clearTimeout(timeout);
        score.dispose();
        engine.dispose();
    }
    window.addEventListener("pagehide",e=>{if(!e.persisted)dispose()});
    if(embedded){
        window.addEventListener("message",e=>{
            if(e.source!==parent||(!onDisk&&e.origin!==location.origin))return;
            if(e.data?.type==="schwartz:dispose")dispose();
        });

    }
    const shot=Number(queryParams.get("shot"));
    if(Number.isInteger(shot)&&shot>0&&shot<=shots.length){
        at=(shot-1)*step;
        const pose=queryParams.get("pose");
        if(pose&&Number(pose)>=at&&Number(pose)<at+step){
            at=Number(pose);
            paused=true;
        }
    }
    const original=Number(queryParams.get("camera"));
    if(Number.isInteger(original)&&original>=1&&original<=meta.cameras.length){
        mode=1;rig=original-1;document.body.classList.add("original");
    }else if(tour.closeups&&Object.hasOwn(tour.closeups,queryParams.get("look"))){
        // A matched, paused 16:9 camera doubles as a free-flight starting point.
        free=turn(...tour.closeups[queryParams.get("look")]);
        mode=2;paused=true;
        document.body.classList.add("original");
    }
    resize();state.textContent="Preparing the first shot";loadingProgress(.94);
    for(let i=0;i<6;i++){draw();await new Promise(r=>setTimeout(r,0))}
    loadingProgress(1);
    const cover=tourUI("loading");
    cover.style.opacity="0";cover.style.pointerEvents="none";
    setTimeout(()=>cover.hidden=true,600);
    window.film={e:engine,draw,duration,step,renderAudio:score.render,dispose,geometry:pages,
        get time(){return at},get mode(){return mode},get paused(){return paused},
        seek(t){at=((t%duration)+duration)%duration;last=-1;draw()},go,change,inputs};
    galleryMessage("ready",{title:meta.title,compact,duration,backend:engine.backend});
    if(captureMode)document.body.classList.add("idle");
    else{if(paused)settle=18;controls();reveal();requestAnimationFrame(tick)}
}
startTour().catch(showFailure);
