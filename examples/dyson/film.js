// Eight continuous camera moves. One coordinate system is used throughout,
// from the conductor banks to the opposite side of the nested rings.
const shots=[
    // eye, eye, target, target, vertical FOV, aperture, focal offset, EV
    [[-51,118.6,187.5],[-6,103,170],[-7,2,0],[-13,0,0],37,.07,0,-.17],
    [[6.06,1.08,115.44],[2.89,-.59,114.61],[.83,.24,119.22],[.17,.03,119.44],36,5.5,.44,-.15],
    [[-13.8,11.62,128.8],[-1.2,15.41,124.4],[.65,8.64,107],[3.3,9.45,99],39,2.4,-9,-.67],
    [[1.7,-2.36,117.14],[6.68,-3.53,116.08],[-2.2,-2.03,119.04],[-7.6,-2.46,118.68],36,2.3,.12,.02],
    [[59,-13,97],[21,1,103],[3,0,120],[-24,0,113],46,2.7,1,.21],
    [[-43,16,56],[-35,10,42],[-37,11,2],[-38,11,0],37,.2,0,-1.09],
    [[-2.27,-1.62,116.1],[-.04,-.015,114.65],[-.15,0,118.91],[0,0,119.03],36,3.62,.08,.04],
    [[96,86,272],[174,129,424],[5,1,0],[-6,0,0],42,.13,0,.19],
];
// Midpoint offsets for the travelling camera. Blend linearly through
// each cut, then bend the dolly path to reveal a different depth plane.
const arc=[
    [2,3.8,5],[.17,.23,-.13],[.45,.86,0],[-.26,-.25,-.36],
    [-.15,1.3,1.8],[-1.3,-.48,.67],[.13,.37,-.15],[-7,6,2]
];
const step=4,duration=step*shots.length,aspect=32/15;
const canvas=document.querySelector("canvas");
const loading=document.getElementById("wait");
const embedded=window.parent!==window,disk=location.protocol==="file:";
const offline=new URLSearchParams(location.search).has("capture");
function gallery(name,data={}){
    if(embedded)parent.postMessage({type:"schwartz:"+name,...data},disk?"*":location.origin);
}
function blend(a,b,t){return a.map((v,i)=>v+(b[i]-v)*t)}
async function launchDyson(){
    const params=new URLSearchParams(location.search);
    const requested=params.get("backend");
    const backend=["webgpu","webgl2"].includes(requested)?requested:"auto";
    const e=await createEngine(canvas,0,{backend}),score=createDysonSound();
    e.quality=3;
    e.setExposure({strength:0,grade:.45,warmth:.035,tint:-.08,toe:-.35,
        shadows:[-.31,-.06,.08],midtones:[.09,.035,-.09],highlights:[.02,.08,.08]});
    // The flyover opens just above the night side of an inhabited moon.
    e.setSatellite({center:[-48.8,92.67,160.91],radius:13});
    const control=document.querySelector("nav"),button=id=>document.getElementById(id);
    // A one-based shot link opens the requested scene immediately. Captures
    // always start at zero to keep the picture and score on the same clock.
    const shot=Number(params.get("shot"));
    const start=!offline&&Number.isInteger(shot)&&shot>=1&&shot<=shots.length?(shot-1)*step:0;
    let time=start,last=-1,previous=0,stopped=false,audio=false,idle,settle=0;
    let paused=!offline&&matchMedia("(prefers-reduced-motion: reduce)").matches;
    // Keep the output canvas stable. Only the internal shading grid changes.
    // The highest mode shades four locations per pixel where memory allows.
    const modes=["Ultra","High","Native","Fast"];
    const requestedQuality=params.get("quality")?.toLowerCase();
    let quality=Math.max(0,modes.findIndex(label=>label.toLowerCase()===requestedQuality));
    function setQuality(){
        const budget=!offline&&matchMedia("(pointer: coarse)").matches?3300000:7200000;
        const ceiling=Math.floor(100*Math.sqrt(budget/(canvas.width*canvas.height)));
        const scale=Math.min([200,150,100,75][quality],Math.max(100,Math.floor(ceiling/10)*10));
        if(scale<=100)e.setRenderScale(scale);
        else e.setSupersampling(scale);
        const b=button("quality"),label=modes[quality];
        b.textContent=label;
        b.title=label+" · "+scale+"% render scale (Q)";
        b.setAttribute("aria-label","Render quality "+b.title);
        e.reset=true;
    }
    function resize(){
        const width=Math.min(4096,innerWidth*devicePixelRatio,innerHeight*devicePixelRatio*aspect);
        const scale=Math.min(1,Math.sqrt((offline?8300000:2260000)*aspect/(width*width)));
        canvas.width=Math.max(2,Math.round(width*scale/2)*2);
        canvas.height=Math.max(2,Math.round(width*scale/aspect/2)*2);
        setQuality();
    }
    function rotate(index,angle){
        const a=e.actors[index];
        a[8]=angle;
        applyPose(index);
    }
    function applyPose(index){
        e.buffer().set(e.actors[index]);
        if(!e.api.set_actor(index))throw new Error("Invalid orbital assembly");
    }
    const craft=e.actors.flatMap((actor,i)=>actor[0]>=210&&actor[0]<215?[i]:[]);
    const models=craft.map(i=>e.actors[i][1]);
    const jets=e.actors.flatMap((actor,i)=>actor[0]>=220&&actor[0]<230?[i]:[]);
    const spill=jets.slice(0,2).map((_,j)=>e.actors.findIndex(actor=>actor[0]===230+j));
    // Match the ship's Y-X-Z pose. Spotlights emit down local -Z,
    // while the engines face aft along local +Z.
    function exhaust(enabled,t){
        for(const [j,i] of jets.entries()){
            const ship=e.actors[craft[j>>1]],lamp=e.actors[i];
            const a=ship[6]*Math.PI/180,b=ship[7]*Math.PI/180,c=ship[8]*Math.PI/180;
            const side=j%2?1.12:-1.12;
            const x=side*Math.cos(c)+.074*Math.sin(c);
            const y=side*Math.sin(c)-.074*Math.cos(c);
            const z=y*Math.sin(a)+2.15*Math.cos(a);
            lamp[3]=ship[3]+x*Math.cos(b)+z*Math.sin(b);
            lamp[4]=ship[4]+y*Math.cos(a)-2.15*Math.sin(a);
            lamp[5]=ship[5]-x*Math.sin(b)+z*Math.cos(b);
            lamp[6]=-ship[6];lamp[7]=180+ship[7];
            lamp[17]=enabled?2.85:0;
            lamp[27]=3.4+.12*Math.sin(t*35+j)+.86*t;
            applyPose(i);
            if(j<spill.length){
                const light=e.actors[spill[j]];
                const distance=.52;
                light[3]=lamp[3]+distance*Math.cos(a)*Math.sin(b);
                light[4]=lamp[4]-distance*Math.sin(a);
                light[5]=lamp[5]+distance*Math.cos(a)*Math.cos(b);
                light[17]=enabled?1.86+.84*t:0;
                applyPose(spill[j]);
            }
        }
    }
    // The first and quarter-turn bays give the two scaled orbital axes.
    // The level stores signed angular speed, launch time and starting angle
    // in the light's motion fields, shared with the mesh generator.
    const pulses=e.actors.flatMap((actor,i)=>{
        if(actor[0]<240||actor[0]>=252)return [];
        const base=1000+100*Math.floor((actor[0]-240)/2);
        const axis=id=>e.actors.find(a=>a[0]===id).slice(3,6);
        return [{i,x:axis(base+24),z:axis(base)}];
    });
    function powerWave(){
        for(const {i,x,z} of pulses){
            const lamp=e.actors[i],age=time-lamp[25];
            const travel=age*lamp[24],angle=lamp[26]+travel;
            const envelope=Math.max(0,Math.min(1,age*9,(Math.PI-Math.abs(travel))*5));
            if(!envelope&&!lamp[17])continue;
            for(let k=0;k<3;k++){
                lamp[3+k]=1.057*(z[k]*Math.cos(angle)+x[k]*Math.sin(angle));
            }
            lamp[17]=236*envelope*envelope*(3-2*envelope);
            applyPose(i);
        }
    }
    const shell=e.actors.findIndex(actor=>actor[0]===3000);
    const sails=e.actors.findIndex(actor=>actor[0]===3001);
    // Bank into the equator. The camera tracks a formation with the nearest
    // service ship in the foreground, then falls behind as it accelerates.
    function flyBy(eye,forward,progress){
        const [fx,fy,fz]=forward;
        const d=Math.hypot(fx,fz);
        const right=[-fz/d,0,fx/d],up=[-fx*fy/d,d,-fz*fy/d];
        const formation=[
            [7.25+progress*6.1+11.7*progress**2,1.17+4.82*progress,-.37+3.16*progress],
            [24+14*progress,-.81+1.94*progress,4.2],
            [37+8*progress,6.+2.7*progress,-3.1],
            [46+7*progress,33.-1.52*progress,3.6+1.9*progress],
            [57+6*progress,10.74,16.3-2.1*progress],
        ];
        for(const [j,i] of craft.entries()){
            const a=e.actors[i],[z,x,y]=formation[j];
            a[1]=models[j];
            for(let k=0;k<3;k++)a[k+3]=eye[k]+z*forward[k]+x*right[k]+y*up[k];
            a[6]=Math.asin(fy)*180/Math.PI-3;
            a[7]=Math.atan2(-fx,-fz)*180/Math.PI+(j?2:18-25*progress);
            a[8]=(j?3*j:22)-31*progress;
            applyPose(i);
        }
    }
    function transit(progress){
        for(const [j,i] of craft.entries()){
            // A second view of the convoy, crossing the stellar disk
            // before joining the service ring. Yaw follows the orbit.
            const a=e.actors[i],radius=88.3+j*3.1;
            a[1]=models[0];
            const theta=.188-.77*progress+j*.131;
            a[3]=radius*Math.sin(theta);a[4]=9.6+j*.92-progress*5.82;
            a[5]=radius*Math.cos(theta);
            a[6]=-3.;
            a[7]=90+theta*180/Math.PI;
            a[8]=-13+j*3.3;
            applyPose(i);
        }
    }
    function draw(dt){
        if(stopped)return;
        time+=dt;
        if(time+1e-8>=duration){
            time=Math.max(0,time-duration);
            gallery("loop");
        }
        const idx=Math.floor((time+1e-8)/step),t=time/step-idx;
        const [p0,p1,q0,q1,fov,aperture,offset,ev]=shots[idx];
        const eye=blend(p0,p1,t).map((value,k)=>value+arc[idx][k]*4*t*(1-t));
        const at=blend(q0,q1,t);
        const [x,y,z]=at.map((a,i)=>a-eye[i]);
        e.camera=[...eye,Math.atan2(x,-z),Math.atan2(y,Math.hypot(x,z)),fov];
        // The unlit backs of the rings pick up more of the cool sky in the wides.
        e.settings[6]=idx===7?3.11:idx===0?2.13:idx===2?1.61:1.04;
        e.settings[12]=ev;
        // Longer glare tails when the power front reaches the outer rings.
        e.settings[15]=idx===7?.38:idx===4?.305:.245;
        e.settings[35]=Math.max(.5,Math.hypot(x,y,z)-offset);
        // Pull focus from the service deck to the passing convoy.
        if(idx===2){
            const rack=Math.min(1,t*3.4);
            e.settings[35]=1/(.1+(1/38-.1)*rack*rack*(3-2*rack));
        }
        if(idx===4)e.settings[35]=6.16+6.1*t+11.7*t*t+26*t**6;
        e.settings[36]=aperture*canvas.height/800;
        e.updateSettings();
        const cut=idx!==last;
        if(cut){e.reset=true;last=idx}
        // Finish a jitter cycle on a held shot, then leave the GPU idle.
        if(!offline&&(e.reset||!paused))settle=15;
        const ignition=Math.max(0,Math.min(1,(time-24.76)/2.16));
        const ramp=ignition*ignition*(3-2*ignition);
        const pulse=Math.exp(-((time-27.12)**2)*14.);
        const eruption=Math.exp(-((time-22.38)**2)*1.3);
        e.setStellar({time,radius:39,brightness:1,corona:1.62,stars:1.15,dust:1.1,
            rotation:.041*Math.sin(time*.25),activity:1.91+3.08*eruption,
            output:.16+2.6*ramp+5.1*pulse});
        // Keep the terminal speed past ignition so the rotor coasts through the cut.
        const spin=ignition*ignition+2*Math.max(0,(time-26.92)/2.16);
        rotate(1,360*(time/duration)*3+169*spin);
        rotate(2,-360*(time/duration)-47*spin);
        e.actors[sails][7]=-8+20*time/duration;
        applyPose(sails);
        rotate(shell,27.+5.*Math.sin(time*Math.PI/16));
        const lamp=e.actors[3];
        lamp[5]=118.14-.91*ramp-.46*pulse;
        lamp[17]=1.64+14.2*ramp+35.5*pulse;
        lamp[27]=1.72+3.86*ramp+1.4*pulse;
        applyPose(3);
        powerWave();
        if(idx===2)transit(t);
        else if(idx===4)flyBy(eye,[x,y,z].map(v=>v/Math.hypot(x,y,z)),t);
        else if(cut)flyBy([5,-8,-88],[-.98,.12,.159],.76);
        if(cut||idx===2||idx===4)exhaust(idx===2||idx===4,t);
        e.draw(dt);
        if(audio)score.sync(time);
    }
    function seek(t){
        time=(t%duration+duration)%duration;
        previous=0;e.reset=true;draw(0);
    }
    function next(by=1){seek((Math.floor((time+1e-8)/step)+by)*step)}
    function frame(ms){
        if(stopped)return;
        const dt=previous?Math.min(.125,(ms-previous)*.001):0;
        previous=ms;
        try{
            if(!paused)draw(dt);
            else if(settle>0){settle--;draw(0)}
        }catch(err){dispose();failure(err);return}
        requestAnimationFrame(frame);
    }
    function wake(){
        control.classList.add("on");
        clearTimeout(idle);
        idle=setTimeout(()=>control.classList.remove("on"),1900);
    }
    async function applySound(){
        button("audio").setAttribute("aria-pressed",String(audio));
        if(!audio||paused||document.hidden){score.pause();return}
        try{await score.play(time)}catch(_){
            audio=false;
            button("audio").setAttribute("aria-pressed","false");
        }
    }
    function playState(){
        document.body.classList.toggle("paused",paused);
        button("play").setAttribute("aria-label",paused?"Play":"Pause");
    }
    button("play").onclick=()=>{paused=!paused;previous=0;playState();applySound();wake()};
    button("next").onclick=()=>next();
    button("audio").onclick=()=>{audio=!audio;applySound()};
    button("quality").onclick=()=>{
        quality=(quality+1)%modes.length;
        setQuality();draw(0);wake();
    };
    button("full").hidden=!document.fullscreenEnabled;
    button("full").onclick=async()=>{
        if(embedded)return gallery("full");
        if(document.fullscreenElement)await document.exitFullscreen();
        else await document.documentElement.requestFullscreen();
    };
    window.addEventListener("keydown",ev=>{
        if(ev.ctrlKey||ev.metaKey||ev.altKey||ev.target.tagName==="BUTTON"&&ev.key===" ")return;
        switch(ev.code){
            case "Space":button("play").click();break;
            case "ArrowRight":next();break;
            case "ArrowLeft":next(-1);break;
            case "KeyQ":button("quality").click();break;
            case "KeyM":button("audio").click();break;
            case "KeyF":button("full").click();break;
            case "Escape":if(!embedded)return;gallery("back");break;
            case "BracketRight":if(!embedded)return;gallery("next");break;
            case "BracketLeft":if(!embedded)return;gallery("prev");break;
            default:return;
        }
        ev.preventDefault();wake();
    });
    function dispose(){
        if(stopped)return;
        stopped=true;clearTimeout(idle);score.dispose();e.dispose();
    }
    canvas.addEventListener("click",wake);
    window.addEventListener("pointermove",wake);
    window.addEventListener("resize",()=>{if(!stopped){resize();draw(0)}});
    window.addEventListener("pagehide",ev=>{if(!ev.persisted)dispose()});
    document.addEventListener("visibilitychange",()=>{
        if(stopped)return;
        previous=0;e.reset=true;applySound();
    });
    if(embedded)window.addEventListener("message",ev=>{
        if(ev.source===parent&&(disk||ev.origin===location.origin)&&ev.data?.type==="schwartz:dispose")dispose();
    });
    resize();
    for(let i=0;i<5;i++){draw(0);await new Promise(r=>setTimeout(r,0))}
    playState();loading.remove();
    gallery("ready",{title:"Dyson Sphere",duration,backend:e.backend});
    if(offline)window.film={e,draw,seek,next,get time(){return time},duration,step,aspect,
        renderAudio:score.renderAudio};
    else {requestAnimationFrame(frame);wake()}
}
function failure(err){
    const message=String(err.message||err);
    gallery("error",{message});
    document.body.append(loading);
    loading.textContent=message;
    loading.dataset.failed="true";
    console.error(err);
}
launchDyson().catch(failure);
