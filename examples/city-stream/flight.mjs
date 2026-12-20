import {createEngine} from "./engine.mjs";

const el=id=>document.getElementById(id);
const clamp=(v,lo,hi)=>Math.max(lo,Math.min(v,hi));
const compass=el("radar").getContext("2d");
const canvas=el("world"), keys=new Set();
let engine, drag, stick=[0,0], speed=32, last=0, nextHUD=0, sampled=0, frames=0;
let crosswind=false, progress=0, cruising=false, scale=620, routeLength=3200;
const views=[];

async function district(){
    if(typeof packedCity!=="undefined")return packedCity;
    const response=await fetch(new URL("./report.json",import.meta.url));
    if(!response.ok)throw new Error("Cannot read the city report.");
    return {report:await response.json(),source:new URL("./city.sccity",import.meta.url)};
}

function failed(error){
    const text=el("message");
    text.hidden=false;
    text.className="error";
    text.textContent=String(error.message||error);
    if(engine?.backend==="webgpu"){
        const retry=document.createElement("a"), url=new URL(location.href);
        url.searchParams.set("backend","webgl2");
        retry.href=url.href;
        retry.textContent="Restart in WebGL 2";
        text.append(document.createElement("br"),retry);
    }
    console.error(error);
}

function cruise(enabled,rewind=false){
    if(rewind)progress=0;
    cruising=enabled;
    const btn=el("cruise");
    btn.setAttribute("aria-pressed",String(enabled));
    btn.querySelector("span").textContent=enabled?"Pause":"Cruise";
    btn.querySelector("path").setAttribute("d",enabled?"M3 1h4v14H3zM10 1h4v14h-4z":"M3 1l12 7-12 7z");
}
function free(){
    if(cruising||progress)cruise(false,true);
    const active=el("routes").querySelector('[aria-pressed="true"]');
    if(active)active.setAttribute("aria-pressed","false");
}
function jump(i){
    if(!views[i])return;
    engine.camera=views[i][1].slice();
    engine.reset=true;
    free();
    el("routes").children[i].setAttribute("aria-pressed","true");
}
function routes(){
    el("routes").replaceChildren();
    views.forEach(([label],i)=>{
        const btn=document.createElement("button"), digit=document.createElement("span");
        digit.textContent=i+1;
        btn.append(digit,label);
        btn.title="Jump to "+label+" ("+(i+1)+")";
        btn.setAttribute("aria-pressed",i===0?"true":"false");
        btn.onclick=()=>jump(i);
        el("routes").append(btn);
    });
}
function input(){
    el("cruise").onclick=()=>{
        if(!crosswind)return;
        if(!progress){
            free();
            engine.reset=true;
        }
        cruise(!cruising);
    };
    const moves=["KeyW","KeyS","KeyD","KeyA","KeyQ","KeyE","Space","ShiftLeft","ShiftRight"];
    window.addEventListener("keydown",ev=>{
        if(ev.ctrlKey||ev.altKey||ev.metaKey)return;
        if(moves.includes(ev.code)){
            if(ev.code==="Space"&&ev.target instanceof HTMLButtonElement)return;
            ev.preventDefault();
            keys.add(ev.code);
        }
        if(ev.repeat)return;
        if(ev.code==="KeyH")el("hud").hidden=!el("hud").hidden;
        if(ev.code==="KeyR")jump(0);
        if(ev.code==="KeyC"&&crosswind)el("cruise").click();
        if(/^Digit[1-9]$/.test(ev.code))jump(Number(ev.code.slice(5))-1);
    });
    window.addEventListener("keyup",ev=>keys.delete(ev.code));
    window.addEventListener("blur",()=>{keys.clear();drag=null;resetStick();});
    canvas.onpointerdown=ev=>{
        if(drag||ev.button!==0)return;
        document.activeElement?.blur();
        canvas.setPointerCapture(ev.pointerId);
        drag=ev;
    };
    canvas.onpointermove=ev=>{
        if(!drag||drag.pointerId!==ev.pointerId)return;
        const c=engine.camera;
        c[3]+=(ev.clientX-drag.clientX)*.004;
        c[4]=clamp(c[4]-(ev.clientY-drag.clientY)*.004,-1.55,1.55);
        drag=ev;
        free();
    };
    canvas.onlostpointercapture=ev=>{if(drag?.pointerId===ev.pointerId)drag=null;};
    canvas.onwheel=ev=>{
        ev.preventDefault();
        speed=clamp(speed*Math.exp(clamp(-ev.deltaY*.002,-.5,.5)),1,220);
    };
    el("expand").hidden=!document.fullscreenEnabled;
    el("expand").onclick=async()=>{
        if(document.fullscreenElement)await document.exitFullscreen();
        else await document.documentElement.requestFullscreen();
    };
    for(const btn of el("touch").children){
        btn.onpointerdown=ev=>{btn.setPointerCapture(ev.pointerId);keys.add(btn.dataset.key);};
        btn.onlostpointercapture=()=>keys.delete(btn.dataset.key);
    }
    const pad=el("stick");
    function resetStick(){stick=[0,0];pad.firstElementChild.style.transform="";}
    pad.onpointermove=ev=>{
        if(!pad.hasPointerCapture(ev.pointerId))return;
        const b=pad.getBoundingClientRect(),x=ev.clientX-b.x-b.width/2,y=ev.clientY-b.y-b.height/2;
        const m=Math.max(32,Math.hypot(x,y));
        stick=[x/m,-y/m];
        pad.firstElementChild.style.transform="translate("+stick[0]*30+"px,"+(-stick[1]*30)+"px)";
    };
    pad.onpointerdown=ev=>{pad.setPointerCapture(ev.pointerId);pad.onpointermove(ev);};
    pad.onlostpointercapture=resetStick;
}
function rate(){return speed*(keys.has("ShiftLeft")||keys.has("ShiftRight")?4:1);}
function cruiseSpeed(){return rate()*Math.max(3200/60,routeLength/120)/32;}
function fly(dt){
    const f=keys.has("KeyW")-keys.has("KeyS")+stick[1], r=keys.has("KeyD")-keys.has("KeyA")+stick[0];
    const u=(keys.has("KeyE")||keys.has("Space"))-keys.has("KeyQ");
    if(!f&&!r&&!u){
        if(!cruising)return;
        // A continuous path along the central avenue. Climb smoothly
        // above the rooftops before looking back at the city.
        const t=progress=Math.min(1,progress+dt*cruiseSpeed()/routeLength);
        const ease=x=>{x=clamp(x,0,1);return x*x*(3-2*x);};
        const rise=ease((t-.05)/.72);
        engine.camera=[2*Math.sin(t*15),5+260*rise,routeLength*(.5-t),
            .18*Math.sin(t*19)-Math.PI*ease((t-.75)*4),.075-.4*rise-.045*Math.sin(t*17),62];
        if(t===1)cruise(false,true);
        return;
    }
    free();
    const c=engine.camera, s=Math.sin(c[3]), t=Math.cos(c[3]);
    const v=dt*rate()/Math.max(1,Math.hypot(f,r,u));
    c[0]+=(s*Math.cos(c[4])*f+t*r)*v;
    c[2]+=(-t*Math.cos(c[4])*f+s*r)*v;
    c[1]+=(u+f*Math.sin(c[4]))*v;
    if(crosswind)c[1]=Math.max(1.25,c[1]);
}

// Local north-up footprint uses the real admission and readiness data.
function map(scale){
    const g=compass, [x,,z,yaw]=engine.camera, cells=engine.cityCoverage();
    g.setTransform(1,0,0,1,104,104);
    g.clearRect(-104,-104,208,208);
    const step=scale/8;
    g.strokeStyle="#ffffff18";
    g.lineWidth=1.5;
    g.beginPath();
    for(let i=-5;i<=5;i++){
        const a=(i-x%step/step)*26, b=(i-z%step/step)*26;
        g.moveTo(a,-104);g.lineTo(a,104);g.moveTo(-104,b);g.lineTo(104,b);
    }
    g.stroke();
    g.strokeStyle="#d8f6ff33";
    g.beginPath();g.arc(0,0,84,0,Math.PI*2);g.stroke();
    const k=208/scale;
    for(let i=0;i<cells.length;i+=5){
        g.fillStyle=cells[i+4]?"#bcf95691":"#ffb55fb3";
        g.fillRect((cells[i]-x)*k+1,(cells[i+1]-z)*k+1,Math.max(1,(cells[i+2]-cells[i])*k-2),
            Math.max(1,(cells[i+3]-cells[i+1])*k-2));
    }
    g.fillStyle="#e0e9ed";g.font="bold 17px sans-serif";g.textAlign="center";g.fillText("N",0,-81);
    g.rotate(yaw);
    g.lineWidth=3.5;g.strokeStyle="#10212a";g.fillStyle="white";
    g.beginPath();g.moveTo(0,-17);g.lineTo(12,12);g.lineTo(0,7);g.lineTo(-12,12);g.closePath();g.stroke();g.fill();
}

function readout(scale,now){
    const s=engine.cityStats();
    if(now-sampled>600){
        el("fps").textContent=Math.round(1000*frames/(now-sampled))+" FPS";
        sampled=now;
        frames=0;
    }
    const busy=s.resident<s.wanted;
    const state=!s.visible?"R to return":busy?(s.lastError&&!s.pending?"Retrying":"Streaming"):
        (s.limited?"At capacity":s.wanted?"In detail":"Skyline");
    el("cells").textContent=s.resident+" / "+s.wanted;
    el("bytes").textContent=(s.received/1048576).toFixed(2)+" MiB";
    el("alt").textContent=Math.round(engine.camera[1])+" m";
    el("speed").textContent=Math.round(cruising?cruiseSpeed():rate())+" m/s";
    el("state").textContent=state.toUpperCase();
    el("state").style.color=el("status").style.background=busy?"#ffb55f":"var(--accent)";
    el("panel").title=s.reads+" range reads · "+s.cacheHits+" cache hits · "+s.evicted+" pages evicted · "+s.faults+" faults";
    map(scale);
}

async function start(){
    const {source,report}=await district();
    const name=report.project.replace(/\.uproject$/i,""), generated=report.fixture==="crosswind";
    crosswind=generated;
    scale=clamp(report.pitch*6.2,100,1200);
    document.title=name+" · Schwartz";
    el("name").textContent=name;
    el("scene-credit").textContent=name+(generated?" · Streaming test":" · Static mesh export");
    el("credit").onclick=()=>{el("hud").hidden=false;};
    const km=report.pitch*(report.blocks||40)/1000;
    if(generated)routeLength=km*1000-800;
    el("caption").textContent=(generated?"Generated city · "+km+" × "+km+" km":"Static mesh export")+" · "+
        report.cells.toLocaleString("en")+" cells";
    const backend=new URLSearchParams(location.search).get("backend")||"auto";
    engine=await createEngine(canvas,0,{backend});
    el("api").textContent=engine.backend==="webgpu"?"WebGPU":"WebGL 2";
    engine.quality=2;
    await engine.mountCity(source,{uploads:8});
    views.push([generated?"Midtown":"Start",engine.camera.slice()]);
    if(generated){
        views.push(["Street",[1.5,3.8,878,-.07,.08,68]],
            ["West End",[-1099,66,-498,.62,-.28,62]],["Skyline",[402,266,404,-.72,-.29,54]]);
        if(routeLength>=6000)views.push(["North",[0,149,-routeLength/2,2.61,-.32,61]],
            ["South",[1.5,24,routeLength/2,-.08,-.06,64]]);
    }else speed=clamp((report.bounds[1][0]-report.bounds[0][0])/10,3,32);
    el("cruise").hidden=!crosswind;
    routes();
    input();
    el("message").hidden=true;
    let hide;
    async function open(file){
        if(!file||el("open").disabled)return;
        clearTimeout(hide);
        el("open").disabled=true;
        el("message").hidden=false;
        el("message").textContent="Reading city index…";
        try{
            const info=await engine.mountCity(file,{uploads:8});
            free();
            crosswind=false;
            scale=620;
            speed=32;
            el("name").textContent=file.name.replace(/\.sccity$/i,"");
            el("scene-credit").textContent=el("name").textContent+" · Local city";
            document.title=el("name").textContent+" · Schwartz";
            el("caption").textContent="Local file · "+info.cells.toLocaleString("en")+" cells";
            views.splice(0,views.length,["Start",engine.camera.slice()]);
            routes();
            el("cruise").hidden=true;
            el("message").hidden=true;
        }catch(error){
            el("message").textContent="Could not open this city. "+error.message;
            hide=setTimeout(()=>{el("message").hidden=true;},4200);
        }finally{
            el("open").disabled=false;
            el("local").value="";
        }
    }
    el("open").onclick=()=>el("local").click();
    el("local").onchange=ev=>open(ev.target.files[0]);
    window.ondragover=ev=>ev.preventDefault();
    window.ondrop=ev=>{ev.preventDefault();open(ev.dataTransfer.files[0]);};
    function frame(now){
        try{
            engine.resize();
            engine.resolution=Math.min(1,Math.sqrt(2304000/(canvas.width*canvas.height)));
            fly(Math.min(.1,(now-last)/1000));
            engine.draw(Math.min(.1,(now-last)/1000));
            if(!sampled)sampled=now;
            last=now;
            frames++;
            if(now>=nextHUD&&!el("hud").hidden){readout(scale,now);nextHUD=now+120;}
            requestAnimationFrame(frame);
        }catch(error){failed(error);}
    }
    window.addEventListener("pagehide",ev=>{if(!ev.persisted)engine.dispose();});
    requestAnimationFrame(frame);
}
start().catch(failed);
