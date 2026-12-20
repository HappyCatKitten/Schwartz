// The studio is an ordinary client of the generated module. Cameras and
// controls are local to the example. All rendering uses the public engine API.
const $=id=>document.getElementById(id);
const icon=id=>'<svg aria-hidden="true"><use href="#'+id+'"/></svg>';
const canvas=$('view');
const narrow=matchMedia('(max-width:740px), (max-height:540px)');
const reduce=matchMedia('(prefers-reduced-motion: reduce)');
const fmt=new Intl.NumberFormat('en-US');
const clamp=(v,min,max)=>Math.min(max,Math.max(min,v));
function textAt(id,value){
    const elem=$(id);
    const s=String(value);
    if(elem.textContent!==s)elem.textContent=s;
}
function chart(rows,bar=true){
    $('readout').innerHTML='<dl>'+rows.map(([label,id,hi])=>
        '<dt>'+label+'</dt><dd id="'+id+'" class="'+(hi?'hi':'')+'">—</dd>').join('')+
        '</dl>'+(bar?'<div class="ticks" id="bar" aria-hidden="true"></div>':'');
}
function progress(f){$('bar').style.setProperty('--pc',clamp(100*f,0,100)+'%')}
function slider(id,label,min,max,step,v,format,change){
    const wrap=document.createElement('div');
    wrap.innerHTML='<div class="pair"><label for="'+id+'">'+label+'</label><output for="'+id+'"></output></div>';
    const el=document.createElement('input');
    Object.assign(el,{type:'range',id,min,max,step,value:v});
    const sync=()=>{
        wrap.firstChild.lastChild.textContent=format(+el.value);
        el.setAttribute('aria-valuetext',format(+el.value));
        el.style.setProperty('--pc',(100*(+el.value-min)/(max-min))+'%');
    };
    el.oninput=()=>{sync();change(+el.value)};
    wrap.append(el);$('controls').append(wrap);sync();
    el.refresh=value=>{el.value=value;sync()};
    return el;
}
function buttons(entries){
    const group=document.createElement('div');
    group.className='extras';
    for(const [id,caption,click] of entries){
        const b=document.createElement('button');
        b.id=id;b.className='extra';b.innerHTML=caption;b.onclick=click;group.append(b);
    }
    $('controls').append(group);
}
function inspector(show){
    $('panel').hidden=!show;
    $('toggle').setAttribute('aria-expanded',String(show));
}
function fail(error){
    makeStudy.failed?.(error);
    $('ui').hidden=true;$('boot').hidden=false;
    textAt('message',error.message||error);
    console.error(error);
}
async function startLab(){
    const engine=await (makeStudy.open?.(canvas)??createEngine(canvas));
    if(engine.disposed)return;
    const scene=makeStudy(engine);
    if(scene.className)document.body.classList.add(scene.className);
    let mode=0,index=0,playing=false,elapsed=0;
    let orbit=0,tilt=0,zoom=1,last=null,frames=0,start=0,statsAt=-1,ready=false;
    let previousWidth=0,previousHeight=0;
    const pointers=new Map();
    const modes=scene.modes.map((name,i)=>{
        const b=document.createElement('button');
        b.textContent=name;b.title=name+' ('+(i+1)+')';
        b.onclick=()=>setMode(i);
        $('modes').append(b);
        return b;
    });
    function setMode(i){
        const prev=mode;
        mode=i;
        modes.forEach((b,j)=>b.setAttribute('aria-pressed',String(i===j)));
        scene.mode(i,prev);
        engine.reset=true;statsAt=-1;
    }
    function play(on){
        playing=on;
        const name=on?'Pause':(scene.cta||'Flythrough');
        $('tour').innerHTML=icon(on?'pause':'play')+name;
        $('tour').setAttribute('aria-pressed',String(playing));
        $('tour').title=name+' (Space)';
        scene.play?.(on);
    }
    function preset(i){
        index=(i+scene.views.length)%scene.views.length;
        const label=scene.views[index][0];
        textAt('pose',label);
        $('pose').setAttribute('aria-label','Reset '+label+' camera');
        play(false);
        orbit=tilt=elapsed=0;zoom=1;engine.reset=true;
        scene.preset?.(index);
    }
    function aim(dt){
        if(playing)elapsed+=dt;
        const [,pos,target,fov]=scene.pose?.(elapsed,index)??scene.views[index];
        const move=scene.motion?.(elapsed,index)||[0,0,1,0];
        const p=pos.map((v,i)=>v-target[i]);
        const ratio=canvas.width/canvas.height;
        const a=Math.atan2(p[0],p[2])+orbit+move[0];
        const b=clamp(Math.atan2(p[1],Math.hypot(p[0],p[2]))+tilt+move[1],-1.5,1.53);
        const dist=Math.hypot(...p)*zoom*move[2];
        const ground=scene.minY??-1e4;
        const eye=[target[0]+Math.sin(a)*Math.cos(b)*dist,
            Math.max(ground,target[1]+Math.sin(b)*dist+move[3]),
            target[2]+Math.cos(a)*Math.cos(b)*dist];
        scene.constrain?.(eye,index);
        const v=target.map((c,i)=>c-eye[i]);
        const vfov=Math.min(scene.wideFov||88,2*Math.atan(Math.tan(fov*Math.PI/360)*clamp(Math.pow(1.34/ratio,.52),1,1.98))*180/Math.PI);
        engine.camera=[...eye,Math.atan2(v[0],-v[2]),Math.atan2(v[1],Math.hypot(v[0],v[2])),vfov];
        scene.tick?.(playing?dt:0,elapsed,index,mode);
    }
    function setZoom(f){zoom=clamp(zoom*f,...(scene.zoom||[.25,2.4]))}
    const gap=()=>{const [a,b]=pointers.values();return a&&b?Math.max(1,Math.hypot(a[0]-b[0],a[1]-b[1])):0};
    canvas.onpointerdown=e=>{
        if(e.button!==0)return;
        if(narrow.matches&&!$('panel').hidden){inspector(false);return}
        canvas.focus({preventScroll:true});
        canvas.setPointerCapture(e.pointerId);
        pointers.set(e.pointerId,[e.clientX,e.clientY]);
        if(playing)play(false);
    };
    canvas.onpointermove=e=>{
        const old=pointers.get(e.pointerId);
        if(!old)return;
        const g=gap();
        pointers.set(e.pointerId,[e.clientX,e.clientY]);
        if(g){setZoom(g/gap());return}
        orbit=clamp(orbit-(e.clientX-old[0])*3.3/Math.max(360,innerWidth),...(scene.orbit||[-Math.PI,Math.PI]));
        tilt=clamp(tilt+(e.clientY-old[1])*1.75/Math.max(320,innerHeight),...(scene.tilt||[-.52,1.15]));
    };
    canvas.onlostpointercapture=canvas.onpointerup=canvas.onpointercancel=e=>pointers.delete(e.pointerId);
    canvas.onwheel=e=>{
        e.preventDefault();
        if(playing)play(false);
        setZoom(Math.exp(clamp(e.deltaY*(e.deltaMode===0?.001:.026),-.6,.6)));
    };
    $('tour').onclick=()=>play(!playing);
    $('next').onclick=()=>preset(index+1);
    $('back').onclick=()=>preset(index-1);
    $('pose').onclick=()=>preset(index);
    $('toggle').onclick=()=>inspector($('panel').hidden);
    $('close').onclick=()=>{inspector(false);$('toggle').focus()};
    narrow.onchange=()=>inspector(!narrow.matches);
    const full=$('full');
    full.hidden=!document.fullscreenEnabled;
    full.onclick=async()=>{
        try{await (document.fullscreenElement?document.exitFullscreen():document.documentElement.requestFullscreen())}
        catch{full.hidden=true}
    };
    document.onfullscreenchange=()=>{full.innerHTML=icon(document.fullscreenElement?'contract':'expand')};
    $('hint').innerHTML=icon('orbit')+'<span>Drag to orbit</span><i></i><span>'+
        (matchMedia('(pointer:coarse)').matches?'Pinch':'Scroll')+' to zoom</span><i class="desktop"></i>'+
        '<button id="hideUI" aria-label="Hide controls"><kbd>H</kbd> Hide UI</button>';
    let fade;
    function reveal(){
        clearTimeout(fade);
        $('reveal').classList.remove('fade');
        if($('ui').hidden)fade=setTimeout(()=>$('reveal').classList.add('fade'),1900);
    }
    function toggleUi(){
        $('ui').hidden=!$('ui').hidden;$('reveal').hidden=!$('ui').hidden;
        canvas.focus();reveal();
    }
    document.addEventListener('pointermove',reveal,{passive:true});
    $('hideUI').onclick=$('reveal').onclick=toggleUi;
    document.addEventListener('keydown',e=>{
        if(e.altKey||e.ctrlKey||e.metaKey)return;
        if(e.target.tagName==='INPUT'&&(e.key.startsWith('Arrow')||['Home','End','PageUp','PageDown'].includes(e.key)))return;
        if(e.code==='Space'&&e.target.tagName==='BUTTON')return;
        switch(e.code){
            case 'Space':play(!playing);break;
            case 'KeyH':toggleUi();break;
            case 'KeyI':if($('ui').hidden)toggleUi();inspector($('panel').hidden);break;
            case 'KeyF':if(!full.hidden)full.click();break;
            case 'Escape':if($('ui').hidden)toggleUi();else inspector(false);break;
            case 'KeyR':preset(0);break;
            case 'ArrowLeft':preset(index-1);break;
            case 'ArrowRight':preset(index+1);break;
            case 'ArrowUp':case 'Equal':setZoom(.9);break;
            case 'ArrowDown':case 'Minus':setZoom(1.1);break;
            default:{
                const m=+e.key-1;
                if(!modes[m])return;
                setMode(m);
            }
        }
        e.preventDefault();
    });
    document.onvisibilitychange=()=>{start=0;last=null;engine.reset=true};
    canvas.onwebglcontextlost=e=>{e.preventDefault();fail(new Error('Graphics connection lost. Reload to restart.'))};
    window.addEventListener('pagehide',e=>{if(!e.persisted)engine.dispose()});
    function render(now){
        if(engine.disposed)return;
        const dt=last===null?1/60:clamp((now-last)/1000,0,0.1);
        last=now;
        if(!start){start=now;frames=0}
        if(now-start>=600){textAt('fps',Math.round(1000*frames/(now-start)));start=now;frames=0}
        frames++;
        engine.resize();
        if(canvas.width!==previousWidth||canvas.height!==previousHeight){
            previousWidth=canvas.width;previousHeight=canvas.height;
            engine.resolution=Math.min(1,Math.sqrt((scene.maxPixels||3400000)/(canvas.width*canvas.height)));
        }
        aim(dt);
        engine.draw(dt);
        if(!ready||statsAt<0||now-statsAt>120){
            scene.stats();statsAt=now;
        }
        if(!ready){
            ready=true;
            $('boot').hidden=true;
            scene.ready?.();
        }
        requestAnimationFrame(frame);
    }
    function frame(t){try{render(t)}catch(error){fail(error)}}
    textAt('heading',scene.heading);
    inspector(!narrow.matches);
    setMode(0);preset(0);
    // Inspectable from the console for teaching, profiling and regression tests.
    window.lab=Object.freeze({engine,preset,setMode,play,get mode(){return mode},
        get index(){return index},get playing(){return playing},get time(){return elapsed}});
    scene.start?.(window.lab);
    requestAnimationFrame(frame);
}
startLab().catch(fail);
