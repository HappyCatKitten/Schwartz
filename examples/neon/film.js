// A 32-second loop. Poses are expressed in the car's local coordinate
// system, then the shared drive rig moves both camera and car in world space.
const clamp=(v,lo,hi)=>Math.min(hi,Math.max(lo,v));
const query=new URLSearchParams(location.search);
const screenCanvas=document.querySelector('canvas');
const loading=document.getElementById('wait');
const offline=query.has('capture');
const mix=(a,b,t)=>a+(b-a)*t;
const blend=(a,b,t)=>a.map((value,i)=>mix(value,b[i],t));
// [camera from, camera to, look from, look to, vertical fov, aperture, speed]
const shots=[
    [[4.41,.822,-5.36],[2.12,.51,-6.18],[-.38,.653,-.38],[-.13,.661,-.25],28.7,3.8,28],
    [[-2.85,.54,-1.92],[-3.13,.50,-.49],[-.71,.404,-1.37],[-.71,.48,-1.19],27.5,5.3,52],
    [[-3.54,.706,5.24],[-1.28,1.26,5.95],[.34,.59,.22],[.1,.55,-.56],30,3.5,97],
    [[.11,4.35,7.42],[3.86,2.1,5.21],[-.48,.46,-.99],[-.12,.33,-1.13],41,2.2,116],
    [[-5.06,.77,-3.78],[-4.83,1.22,-4.88],[.11,.61,-.3],[.03,.571,-.152],30.5,3.2,74],
    [[1.921,.58,3.86],[2.82,.81,4.45],[.56,.61,1.35],[.175,.595,.72],29,4.7,78],
    [[.005,.34,-5.41],[-.91,.73,-5.59],[-.04,.697,-.01],[.01,.651,0],28,4.4,107],
    [[4.77,1.24,-3.71],[4.41,.822,-5.36],[-.01,.596,-.1],[-.38,.653,-.38],29.4,3.6,42],
];
async function startFilm(){
    const e=await createEngine(screenCanvas);
    const car=circuitRig(e,true),spray=createSpray(e),music=createNeonSound();
    e.quality=3;
    e.setRenderScale(100);
    e.setGeometryBudget?.({pages:2048,bytes:128<<20,triangles:1500000,errorPx:0,uploads:40,transferBytes:8<<20});
    e.setWeather({rain:.75,wetness:1,clouds:.82,mist:.6,wind:[1.65,.48]});
    const trains=e.actors.flatMap((actor,i)=>actor[0]>=49201&&actor[0]<=49248?[[i,actor[7]*Math.PI/180]]:[]);
    const skin=e.actors[0];
    skin.splice(12,5,1.38,1.43,1.52,.194,.62);
    e.buffer().set(skin);e.api.set_actor(0);
    const settings=e.settings;
    settings[12]=.06;settings[13]=1.21;settings[14]=.97;settings[15]=.46;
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
        clock+=dt;
        const t=(clock+1.e-8)%duration,idx=Math.floor(t/4),u=t/4-idx;
        const [eye0,eye1,target0,target1,fov,aperture,velocity]=shots[idx];
        const eye=blend(eye0,eye1,u),target=blend(target0,target1,u);
        const speed=velocity*(.84+.3*u);
        const [x,y,z]=target.map((n,i)=>n-eye[i]);
        const ratio=screenCanvas.width/screenCanvas.height;
        const degrees=2*Math.atan(Math.tan(fov*Math.PI/360)*Math.max(1,2.2/ratio))*180/Math.PI;
        e.camera=[...eye,Math.atan2(x,-z),Math.atan2(y,Math.hypot(x,z)),degrees];
        settings[35]=Math.max(1,Math.hypot(x,y,z)-(idx===1?.1:1.04));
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
        music.update(speed,clock,.75);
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
    fs.onclick=async()=>{if(document.fullscreenElement)await document.exitFullscreen();else await document.documentElement.requestFullscreen()};
    window.addEventListener('keydown',ev=>{
        if(ev.ctrlKey||ev.metaKey||ev.altKey||ev.target.tagName==='BUTTON'&&ev.key===' ')return;
        switch(ev.code){
            case 'Space':toggle();break;
            case 'ArrowRight':next();break;
            case 'ArrowLeft':next(-1);break;
            case 'KeyM':toggleAudio();break;
            case 'KeyF':fs.click();break;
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
    window.addEventListener('pagehide',ev=>{
        if(!ev.persisted){stopped=true;spray.dispose();music.dispose();e.dispose()}
    });
    // Let the inline page reader upload the coarse and detailed car meshes
    // before bringing up the first shot.
    for(let i=0;i<8;i++){draw(0);await new Promise(r=>setTimeout(r,0))}
    playState();loading.remove();
    if(offline)window.film={draw,e,car,get time(){return clock},next};
    else {requestAnimationFrame(frame);wake()}
}
function failure(err){
    document.body.append(loading);
    loading.textContent=String(err.message||err);
    console.error(err);
}
startFilm().catch(failure);
