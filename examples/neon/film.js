// A 32-second loop. Poses are expressed in the car's local coordinate
// system, then the shared drive rig moves both camera and car in world space.
const clamp=(v,lo,hi)=>Math.min(hi,Math.max(lo,v));
const query=new URLSearchParams(location.search);
const screenCanvas=document.querySelector('canvas');
const loading=document.getElementById('wait');
const offline=query.has('capture');
const embedded=window.parent!==window;
const fromDisk=location.protocol==="file:";
const gallery=(name,detail={})=>{
    if(embedded)parent.postMessage({type:"schwartz:"+name,...detail},fromDisk?"*":location.origin);
};
const mix=(a,b,t)=>a+(b-a)*t;
const blend=(a,b,t)=>a.map((value,i)=>mix(value,b[i],t));
// [camera from, camera to, look from, look to, vertical fov, aperture, speed]
const shots=[
    [[4.41,.822,-5.36],[2.68,.54,-5.96],[-.36,.653,-.38],[-.16,.64,-.21],26.5,4.7,28],
    [[-2.98,.49,-2.14],[-3.24,.57,-.44],[-.76,.421,-1.37],[-.71,.466,-1.19],27.5,5.3,52],
    [[5.09,.49,4.07],[3.77,.8,5.31],[-.22,.64,.27],[-.14,.616,.22],26.6,4.8,75],
    [[.11,4.35,7.42],[3.86,2.1,5.21],[-.48,.46,-.99],[-.12,.33,-1.13],41,2.2,116],
    [[-5.06,.77,-3.78],[-4.83,1.22,-4.88],[.11,.61,-.3],[.03,.571,-.152],30.5,3.2,74],
    [[-1.947,.43,3.99],[-3.42,.84,4.6],[-.48,.57,1.48],[-.13,.583,.74],28,4.4,78],
    [[.005,.34,-5.41],[-.91,.73,-5.59],[-.04,.697,-.01],[.01,.651,0],28,4.4,107],
    [[5.02,1.28,-4.05],[4.41,.822,-5.36],[-.03,.633,-.15],[-.36,.653,-.38],26.5,4.4,42],
];
async function startFilm(){
    const requested=query.get("backend");
    const backend=["webgpu","webgl2"].includes(requested)?requested:"auto";
    const e=await createEngine(screenCanvas,0,{backend});
    const car=circuitRig(e,true),spray=createSpray(e),music=createNeonSound();
    e.quality=3;
    e.setRenderScale(100);
    e.setGeometryBudget?.({pages:2048,bytes:128<<20,triangles:1500000,errorPx:0,uploads:40,transferBytes:8<<20});
    e.setWeather({rain:.57,wetness:1,clouds:.74,mist:.54,wind:[1.65,.48]});
    const trains=e.actors.flatMap((actor,i)=>actor[0]>=49201&&actor[0]<=49248?[[i,actor[7]*Math.PI/180]]:[]);
    const skin=e.actors[0];
    skin.splice(12,5,1.17,1.79,1.57,.207,.64);
    e.buffer().set(skin);e.api.set_actor(0);
    const settings=e.settings;
    settings[12]=.14;settings[13]=1.18;settings[14]=.99;settings[15]=.42;
    settings[16]=.61;settings[7]=.037;
    let clock=0,lastShot=-1,previous=0,stopped=false,paused=matchMedia('(prefers-reduced-motion: reduce)').matches&&!offline;
    const duration=4*shots.length;
    const size=()=>{
        const w=Math.min(3840,innerWidth*devicePixelRatio);
        // Keep the frame in a wide format. Portrait displays get a full
        // width projection with the camera's horizontal coverage preserved.
        const h=Math.min(innerHeight*devicePixelRatio,w/2.2);
        const scale=Math.min(1,Math.sqrt((offline?8300000:2500000)/(w*h)));
        screenCanvas.width=Math.round(w*scale/2)*2;
        screenCanvas.height=Math.round(h*scale/2)*2;
        e.reset=true;
    };
    size();
    function draw(dt){
        if(stopped)return;
        if(Math.floor((clock+dt)/duration)>Math.floor(clock/duration))gallery("loop");
        clock+=dt;
        const t=(clock+1.e-8)%duration,idx=Math.floor(t/4),u=t/4-idx;
        const [eye0,eye1,target0,target1,fov,aperture,velocity]=shots[idx];
        const eye=blend(eye0,eye1,u),target=blend(target0,target1,u);
        const speed=velocity*(.84+.3*u);
        const [x,y,z]=target.map((n,i)=>n-eye[i]);
        const ratio=screenCanvas.width/screenCanvas.height;
        const degrees=2*Math.atan(Math.tan(fov*Math.PI/360)*Math.max(1,2.2/ratio))*180/Math.PI;
        e.camera=[...eye,Math.atan2(x,-z),Math.atan2(y,Math.hypot(x,z)),degrees];
        settings[35]=Math.max(1,Math.hypot(x,y,z)-[1.21,.1,1.4,1.04,1.11,.86,1.81,1.26][idx]);
        settings[36]=aperture*(screenCanvas.height/800);
        e.updateSettings();
        if(lastShot!==idx){e.reset=true;lastShot=idx}
        car.step(dt,speed,.4*Math.sin(clock*.57));
        for(const [index,start] of trains){
            const angle=(start-clock*.217)%(2*Math.PI),a=e.actors[index];
            a[3]=71.622*Math.cos(angle)-65;a[5]=-71.622*Math.sin(angle);a[7]=angle*180/Math.PI;
            e.buffer().set(a);e.api.set_actor(index);
        }
        e.draw(dt);
        spray.draw(dt,speed,1);
        music.update(speed,clock,.57);
    }
    function frame(ms){
        if(stopped)return;
        const dt=previous?clamp((ms-previous)*.001,0,.0667):0;
        previous=ms;
        try{if(!paused)draw(dt)}catch(err){failure(err);return}
        requestAnimationFrame(frame);
    }
    let audio=false,idle;
    const control=document.querySelector('nav');
    const wake=()=>{
        control.classList.add('on');
        clearTimeout(idle);
        idle=setTimeout(()=>control.classList.remove('on'),1900);
    };
    function playState(){
        document.body.classList.toggle('paused',paused);
        document.getElementById('play').setAttribute('aria-label',paused?'Play':'Pause');
    }
    async function toggleAudio(){
        audio=!audio;
        try{if(audio&&!paused)await music.start();else music.stop()}catch(_){audio=false}
        document.getElementById('audio').setAttribute('aria-pressed',String(audio));
    }
    function toggle(){
        paused=!paused;
        if(paused)music.stop();else if(audio)music.start().catch(()=>{audio=false});
        previous=0;playState();wake();
    }
    function next(by=1){
        clock=(Math.floor(clock/4)+by+shots.length)*4%duration;
        previous=0;e.reset=true;draw(0);
    }
    document.getElementById('play').onclick=toggle;
    document.getElementById('audio').onclick=toggleAudio;
    document.getElementById('next').onclick=()=>next();
    const fs=document.getElementById('full');
    fs.hidden=!document.fullscreenEnabled;
    fs.onclick=async()=>{
        if(embedded)return gallery("full");
        if(!document.fullscreenElement)await document.documentElement.requestFullscreen();else await document.exitFullscreen();
    };
    window.addEventListener('keydown',ev=>{
        if(ev.ctrlKey||ev.metaKey||ev.altKey||ev.target.tagName==='BUTTON'&&ev.key===' ')return;
        switch(ev.code){
            case 'Space':toggle();break;
            case 'ArrowRight':next();break;
            case 'ArrowLeft':next(-1);break;
            case 'KeyM':toggleAudio();break;
            case 'KeyF':fs.click();break;
            case 'Escape':if(!embedded)return;gallery('back');break;
            case 'BracketRight':if(!embedded)return;gallery('next');break;
            case 'BracketLeft':if(!embedded)return;gallery('prev');break;
            default:return;
        }
        ev.preventDefault();wake();
    });
    screenCanvas.addEventListener('click',wake);
    window.addEventListener('pointermove',wake);
    window.addEventListener('resize',()=>{size();draw(0)});
    document.addEventListener('visibilitychange',()=>{
        previous=0;e.reset=true;
        if(document.hidden)music.stop();else if(audio&&!paused)music.start().catch(()=>{});
    });
    const dispose=()=>{
        if(stopped)return;
        stopped=true;clearTimeout(idle);spray.dispose();music.dispose();e.dispose();
    };
    window.addEventListener('pagehide',ev=>{if(!ev.persisted)dispose()});
    if(embedded)window.addEventListener("message",ev=>{
        if(ev.source===parent&&(fromDisk||ev.origin===location.origin)&&ev.data?.type==="schwartz:dispose")dispose();
    });
    // Let the inline page reader upload the coarse and detailed car meshes
    // before bringing up the first shot.
    for(let i=0;i<8;i++){draw(0);await new Promise(r=>setTimeout(r,0))}
    playState();loading.remove();
    gallery("ready",{title:"Neon Run",duration,backend:e.backend});
    if(offline){
        const step=duration/shots.length;
        const speedAt=time=>{
            const shot=((time+1.e-8)%duration)/step;
            const i=Math.floor(shot);
            return shots[i][6]*(.84+.3*(shot-i));
        };
        // Replay the drive rig and tyre track for arbitrary stills. The fixed
        // camera and wheel transforms follow the same 60 Hz trajectory as
        // the recorded loop. GPU histories rebuild at the requested pose.
        function seek(seconds){
            if(!Number.isFinite(seconds))throw TypeError("Expected a time in seconds");
            const at=(seconds%duration+duration)%duration;
            car.reset();spray.reset?.();
            for(let i=1;i<=Math.ceil(at*60);i++){
                const t=Math.min(at,i/60),delta=t-(i-1)/60;
                const speed=speedAt(t);
                car.step(delta,speed,.4*Math.sin(t*.57));
                spray.advance?.(delta,speed,1);
            }
            clock=at;lastShot=-1;e.api.rewind_effects();e.reset=true;draw(0);
        }
        window.film={draw,e,car,get time(){return clock},next,seek,duration,step,aspect:2.2,
            renderAudio:()=>createNeonSound().render(duration,speedAt,.57)};
    }
    else {requestAnimationFrame(frame);wake()}
}
function failure(err){
    gallery("error",{message:String(err.message||err)});
    document.body.append(loading);
    loading.textContent=String(err.message||err);
    loading.dataset.failed="true";
    console.error(err);
}
startFilm().catch(failure);
