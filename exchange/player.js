import {createEngine} from "./engine.js?v=a664001991a2";
import {makeFleet} from "./fleet.js?v=ae9570952753";

const el=id=>document.getElementById(id);
const query=new URLSearchParams(location.search);
const firstView=Number(query.get("view"))||1;
const canvas=el("city");
const keys=new Set();
const clamp=(v,lo,hi)=>Math.max(lo,Math.min(v,hi));
const wait=ms=>new Promise(r=>setTimeout(r,ms));
const text=(id,value)=>{el(id).textContent=value;};
const mobile=matchMedia("(any-pointer:coarse)").matches;
const movement=["KeyW","KeyS","KeyA","KeyD","KeyQ","KeyE","Space","ArrowUp","ArrowLeft","ArrowRight","ArrowDown"];
let e,report,fleet,baseline,bounds,poses,route;
let playing=false,elapsed=0,trafficTime=clamp(Number(query.get("time"))||0,0,1e6),paused=query.has("pause");
let drag=null,stick=[0,0],touchPointer=null,sampled=0,frames=0,last=0;
let light=0;
const looks=[
    ["Golden hour","golden",{}],
    ["Daylight","day",{2:28,3:35,4:9.6,5:1,6:.87,7:.0019,8:190,12:-.61,13:1.11,14:1.04,
        15:.12,16:.185,17:1.05,18:.38,19:.075,28:.56,29:.6,30:.96}],
    ["Low sun","low",{2:-3.7,3:7.8,4:6.5,6:.49,7:.0018,12:-.33,14:.98,18:.6,19:.22}]
];

const assetRoot="https://raw.githubusercontent.com/HappyCatKitten/Schwartz/3498a304c47f2478de56df2dafd06e3f968fdd67/";
const assets={"city.sccity": {"size": 14000238, "sha256": "3d2a2033f8265b6cf2c53e0ccb254d3dca6b3832bf7e57b4fd6cad3090c77f6c"}, "ref.scre.gz.bin": {"size": 2911000, "sha256": "96ac877b68af71471f9cb4ac34175855e125e0ffd5af05808985d17b3de5989e"}, "report.json": {"size": 1893, "sha256": "e80bff320c6addc6bd04277218b63d2f83087057c9236aa8541942823d7ea255"}};
async function loadCity(){
    const total=Object.values(assets).reduce((sum,item)=>sum+item.size,0);
    const received=new Map();
    function progress(file,bytes){
        if(document.body.dataset.state==="failed")return;
        received.set(file,bytes);
        const done=Array.from(received.values()).reduce((a,b)=>a+b,0);
        el("progress").value=done/total;
        text("status","Loading the district · "+(done/1048576).toFixed(1)+" / "+(total/1048576).toFixed(1)+" MiB");
    }
    async function read(file){
        const {size,sha256}=assets[file];
        const data=new Uint8Array(size);
        for(let attempt=0;attempt<2;attempt++){
            try{
                const res=await fetch(assetRoot+file,{credentials:"omit",referrerPolicy:"no-referrer",
                    cache:attempt?"reload":"default",signal:AbortSignal.timeout?.(90000)});
                if(!res.ok||!res.body)throw Error("HTTP "+res.status);
                const reader=res.body.getReader();
                let offset=0;
                for(;;){
                    const {value,done}=await reader.read();
                    if(done)break;
                    if(offset+value.length>size){
                        await reader.cancel();
                        throw Error("Response is too large");
                    }
                    data.set(value,offset);offset+=value.length;
                    progress(file,offset);
                }
                if(offset!==size)throw Error("Incomplete download");
                const digest=new Uint8Array(await crypto.subtle.digest("SHA-256",data));
                if(Array.from(digest,x=>x.toString(16).padStart(2,"0")).join("")!==sha256)
                    throw Error("Downloaded data did not match this build");
                return data;
            }catch(err){
                if(attempt)throw Error("Could not load "+file+". "+err.message);
                progress(file,0);
                await wait(600);
            }
        }
    }
    // GitHub raw URLs can return a complete file for a Range request. Download
    // this small immutable archive once, then page from it in the local engine.
    const [source,compressed,metadata]=await Promise.all(
        ["city.sccity","ref.scre.gz.bin","report.json"].map(read));
    const stream=new Blob([compressed]).stream().pipeThrough(new DecompressionStream("gzip"));
    const ref=new Uint8Array(await new Response(stream).arrayBuffer());
    const report=JSON.parse(new TextDecoder().decode(metadata));
    return {report,source,ref};
}

function failed(error){
    document.body.dataset.state="failed";
    el("loading").hidden=false;
    el("progress").hidden=true;
    text("status",String(error.message||error));
    if(query.get("backend")!=="webgl2"){
        const retry=document.createElement("a"),url=new URL(location.href);
        url.searchParams.set("backend","webgl2");
        retry.href=url.href;
        retry.textContent="Try WebGL 2";
        el("status").append(retry);
    }
    console.error(error);
}

// All camera stops are in metres with vertical field of view in degrees.
// The continuous path clears the gantry, then climbs above the train and orbits the clock.
function itinerary(start){
    return [
        start.slice(),
        [-5.6,7.87,66,-.16,.065,53],
        [-7.2,6.42,37,-.087,.041,57],
        [-6.9,4.35,7,.003,.055,57],
        [-5.4,4.6,-25,-.011,.092,54],
        [-4.6,6.13,-58,-.036,.079,50],
        [-3.6,12.74,-84,-.232,.167,57],
        [-.7,22.94,-105,-.525,.47,63],
        [4.6,38.3,-127,-.979,.541,64],
        [9.6,60.9,-154,-1.49,.415,60],
        [9.2,84.6,-183,-1.98,.125,55],
        [1.4,106.3,-208,-2.36,-.14,53],
        [-8.7,130.3,-230,-2.70,-.374,51],
        [-21.3,154,-258,-2.925,-.53,54],
        [-44.2,184,-286,-3.19,-.605,54],
        [-76.3,209,-313,-3.414,-.648,52]
    ];
}
const interval=3.45;
function dolly(t){
    const u=clamp(t/interval,0,route.length-1);
    const i=Math.min(Math.floor(u),route.length-2),v=u-i;
    const [a,b,c,d]=[-1,0,1,2].map(n=>route[clamp(i+n,0,route.length-1)]);
    return b.map((p,j)=>p+.5*v*(c[j]-a[j]+v*(2*a[j]-5*p+4*c[j]-d[j]+v*(3*(p-c[j])+d[j]-a[j]))));
}

function go(play){
    playing=play;
    const button=el("play");
    button.setAttribute("aria-pressed",String(play));
    button.setAttribute("aria-label",play?"Pause flythrough":"Play flythrough");
    button.querySelector("span").textContent=play?"Pause":"Flythrough";
    if(play){
        if(elapsed>=(route.length-1)*interval)elapsed=0;
        if(!elapsed)e.reset=true;
        e.camera=dolly(elapsed);
        active(-1);
        hintOff();
    }
}

function active(i){
    for(const [k,b] of Array.from(el("views").children).entries()){
        b.setAttribute("aria-pressed",String(i===k));
    }
}
function free(){
    if(playing)go(false);
    elapsed=0;
    active(-1);
    hintOff();
}
function composed(view,index){
    const c=view.slice();
    const narrow=clamp((1.13-canvas.clientWidth/Math.max(1,canvas.clientHeight))/.67,0,1);
    // Keep the focal landmark in a vertical crop, particularly on the avenue.
    if(index===0)c[3]-=.196*narrow;
    if(index===4)c[3]-=.028*narrow;
    c[5]+=narrow*4;
    return c;
}
function select(i){
    go(false);
    elapsed=0;
    const index=poses[i]?i:0;
    e.camera=composed(poses[index][1],index);
    e.reset=true;
    active(index);
}
function setLight(i){
    light=i;
    const [name,,settings]=looks[i];
    el("light").querySelector("span").textContent=name;
    el("light").setAttribute("aria-label","Light is "+name+". Switch light.");
    Object.assign(e.settings,baseline,settings);
    e.updateSettings();
    e.reset=true;
}
function hintOff(){el("hint").classList.add("gone");}
function hud(){
    const clean=document.body.classList.toggle("clean");
    el("credit").title=clean?"Show controls (H)":"Hide controls (H)";
}
function toggle(name){
    for(const [button,pane] of [["guide","help"],["stats","telemetry"]]){
        const show=button===name&&el(pane).hidden;
        el(pane).hidden=!show;
        el(button).setAttribute("aria-pressed",String(show));
    }
}
async function full(){
    try{
        if(document.fullscreenElement)await document.exitFullscreen();
        else await document.documentElement.requestFullscreen();
    }catch{el("full").hidden=true;}
}

function resize(){
    e.resize();
    const current=Array.from(el("views").children).findIndex(b=>b.getAttribute("aria-pressed")==="true");
    if(current>=0)e.camera=composed(poses[current][1],current);
    route=itinerary(composed(poses[0][1],0));
    const pixels=mobile?1.38e6:2.85e6;
    e.resolution=clamp(Math.sqrt(pixels/Math.max(1,canvas.width*canvas.height)),.38,1);
}

function input(){
    for(const [i,[name]] of poses.entries()){
        const b=document.createElement("button");
        b.title=name+" ("+(i+1)+")";
        b.setAttribute("aria-label",name);
        const j=document.createElement("span"),t=document.createElement("span");
        j.className="index";j.textContent=String(i+1);
        t.className="name";t.textContent=name;
        b.append(j,t);
        b.onclick=()=>select(i);
        el("views").append(b);
    }
    const change=()=>setLight((light+1)%looks.length);
    el("play").onclick=()=>go(!playing);
    el("light").onclick=change;
    el("stats").onclick=()=>toggle("stats");
    el("guide").onclick=()=>toggle("guide");
    el("full").hidden=!document.fullscreenEnabled;
    el("full").onclick=full;
    el("hide").onclick=el("credit").onclick=hud;
    addEventListener("resize",resize);
    addEventListener("keydown",ev=>{
        if(ev.altKey||ev.ctrlKey||ev.metaKey)return;
        if(ev.code==="Space"&&ev.target instanceof HTMLButtonElement)return;
        keys.add(ev.code);
        if(movement.includes(ev.code))ev.preventDefault();
        if(ev.repeat)return;
        if(/^Digit[1-6]$/.test(ev.code))select(Number(ev.code.slice(5))-1);
        switch(ev.code){
            case "KeyC":go(!playing);break;
            case "KeyF":full();break;
            case "KeyL":change();break;
            case "KeyR":select(0);break;
            case "KeyP":paused=!paused;break;
            case "KeyH":hud();break;
            case "KeyI":toggle("stats");break;
            case "Slash":toggle("guide");break;
            case "Escape":toggle("");break;
        }
    });
    addEventListener("keyup",ev=>keys.delete(ev.code));
    addEventListener("blur",()=>{keys.clear();drag=null;touchPointer=null;joystick(0,0);});
    document.addEventListener("visibilitychange",()=>{last=sampled=frames=0;});
    canvas.addEventListener("pointerdown",ev=>{
        if(drag||ev.button!==0)return;
        canvas.setPointerCapture(ev.pointerId);
        drag={id:ev.pointerId,x:ev.clientX,y:ev.clientY};
        toggle("");
    });
    canvas.addEventListener("pointermove",ev=>{
        if(!drag||drag.id!==ev.pointerId)return;
        const x=ev.clientX-drag.x,y=ev.clientY-drag.y;
        if(!x&&!y)return;
        free();
        const c=e.camera,amount=c[5]*Math.PI/180/Math.max(110,canvas.clientHeight)*1.58;
        c[3]+=x*amount;
        c[4]=clamp(c[4]-y*amount,-1.54,1.54);
        drag.x=ev.clientX;drag.y=ev.clientY;
    });
    canvas.onlostpointercapture=ev=>{if(ev.pointerId===drag?.id)drag=null;};
    canvas.addEventListener("wheel",ev=>{
        ev.preventDefault();
        free();
        const c=e.camera;
        c[5]=clamp(c[5]+Math.sign(ev.deltaY)*2.5,20,88);
    },{passive:false});
    for(const [id,key] of [["up","KeyE"],["down","KeyQ"]]){
        el(id).onpointerdown=ev=>{el(id).setPointerCapture(ev.pointerId);keys.add(key);};
        el(id).onlostpointercapture=()=>keys.delete(key);
    }
    const pad=el("stick");
    function joystick(dx,dy){
        const radius=Math.max(29,Math.hypot(dx,dy));
        stick=[dx/radius,-dy/radius];
        pad.firstElementChild.style.transform="translate("+stick[0]*25+"px,"+(-stick[1]*25)+"px)";
    }
    pad.onpointerdown=ev=>{
        if(touchPointer!==null)return;
        touchPointer=ev.pointerId;
        pad.setPointerCapture(touchPointer);
        pad.onpointermove(ev);
    };
    pad.onpointermove=ev=>{
        if(touchPointer!==ev.pointerId)return;
        const r=pad.getBoundingClientRect();
        joystick(ev.clientX-r.left-r.width/2,ev.clientY-r.top-r.height/2);
    };
    pad.onlostpointercapture=ev=>{
        if(touchPointer===ev.pointerId){joystick(0,0);touchPointer=null;}
    };
}

function move(dt){
    const f=keys.has("KeyW")-keys.has("KeyS")+stick[1]+keys.has("ArrowUp")-keys.has("ArrowDown");
    const r=keys.has("KeyD")-keys.has("KeyA")+stick[0]+keys.has("ArrowRight")-keys.has("ArrowLeft");
    const up=(keys.has("KeyE")||keys.has("Space"))-keys.has("KeyQ");
    if(f||r||up){
        const c=e.camera,sin=Math.sin(c[3]),cos=Math.cos(c[3]),level=Math.cos(c[4]);
        const speed=(keys.has("ShiftLeft")||keys.has("ShiftRight"))?88:clamp(8+c[1]*.32,11,45);
        const d=dt*speed/Math.max(1,Math.hypot(f,r,up));
        if(playing||elapsed||el("views").querySelector('[aria-pressed="true"]'))free();
        c[0]=clamp(c[0]+d*(sin*level*f+cos*r),-bounds,bounds);
        c[1]=clamp(c[1]+d*(up+f*Math.sin(c[4])),1.35,445);
        c[2]=clamp(c[2]+d*(-cos*level*f+sin*r),-bounds,bounds);
    }else if(playing){
        elapsed+=dt;
        e.camera=dolly(elapsed);
        if(elapsed>=interval*(route.length-1))go(false);
    }
}

function telemetry(now){
    if(!sampled)sampled=now;
    frames++;
    if(now-sampled<550)return;
    const s=e.cityStats();
    if(s.faults)throw Error(s.lastError||"City streaming failed.");
    if(!el("telemetry").hidden){
        const mib=bytes=>(bytes/1048576).toFixed(1)+" MiB";
        text("rate",Math.round(1000*frames/(now-sampled))+" fps");
        text("ready",s.resident+" / "+s.wanted);
        text("moving",s.moving+(paused?" · frozen":""));
        text("geometry",mib(s.geometryBytes));
        text("textures",mib(s.textureBytes));
        text("transfer",mib(s.received));
        text("elevation",e.camera[1].toFixed(1)+" m");
        text("lens",e.camera[5].toFixed(1)+"°");
        text("details",s.cells+" city cells · "+s.proxies+" distant objects · "+s.faults+" faults");
    }
    frames=0;sampled=now;
}

function frame(now){
    try{
        const dt=last?clamp((now-last)*.001,.001,.1):1/60;
        last=now;
        if(!paused)trafficTime+=dt;
        move(dt);
        fleet(e,trafficTime);
        e.draw(dt);
        telemetry(now);
        requestAnimationFrame(frame);
    }catch(error){failed(error);}
}

async function start(){
    const options={backend:query.get("backend")||"auto"};
    const [engine,city]=await Promise.all([createEngine(canvas,0,options),loadCity()]);
    e=engine;
    report=city.report;
    poses=report.views;
    route=itinerary(composed(poses[0][1],0));
    fleet=makeFleet(report);
    bounds=report.pitch*report.blocks/2-18;
    text("api",e.backend==="webgpu"?"WebGPU":"WebGL 2");
    text("status","Loading King Avenue");
    e.quality=2;
    await e.mountCity(city.source,{uploads:8,geometryBytes:96<<20,textureBytes:96<<20,near:340,
        far:1450,meshes:128,layers:20,cells:112,pending:12,requests:12,stagingBytes:42<<20,
        cacheBytes:24<<20,uploadBytes:10<<20});
    baseline=Array.from(e.settings);
    e.setHorizonAO?.({strength:.86,radius:1.7,thickness:.18,full:!mobile});
    e.setReflectionMaps(city.ref,1.045);
    input();
    select(firstView-1);
    setLight(Math.max(0,looks.findIndex(l=>l[1]===query.get("light"))));
    resize();
    if(query.has("clean"))hud();
    if(query.has("flight"))go(true);
    fleet(e,trafficTime);
    const timeout=performance.now()+7000;
    while(performance.now()<timeout){
        e.city.tick(1/60);
        const s=e.cityStats();
        if(s.faults)throw Error(s.lastError||"Could not load a city page.");
        el("progress").value=s.resident/Math.max(1,s.wanted);
        if(!s.pending&&s.resident===s.wanted&&s.resident>0)break;
        await wait(6);
    }
    text("status","Resolving reflections");
    for(let i=0;i<5;i++){
        e.draw(1/60);
        await new Promise(requestAnimationFrame);
    }
    el("loading").hidden=true;
    for(const node of document.querySelectorAll(".tools,footer,#touch"))node.hidden=false;
    document.body.dataset.state="ready";
    setTimeout(hintOff,8500);
    requestAnimationFrame(frame);
}
start().catch(failed);
