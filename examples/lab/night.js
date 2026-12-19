// A lane-change time trial written in JavaScript. The Rust/Wasm renderer
// owns the car geometry, lights, rain, reflections and temporal reconstruction.
function makeStudy(e){
    const car=circuitRig(e,true);
    const views=[
        ['Apex',[3.78,.76,-5.84],[-.926,.72,-.38],37],
        ['Pursuit',[0,2.48,7.48],[-.89,.43,-3.85],52],
        ['Arcade',[-3.4,.86,-5.55],[.29,.552,-.23],36],
        ['Afterburn',[-3.681,.895,5.197],[.486,.61,.41],36],
        ['Oncoming',[.076,.495,-5.712],[-.826,.85,-.45],39],
        ['Overhead',[2.93,6.55,3.54],[-.61,.12,-.75],54]
    ];
    // Each gate has a pair of luminaires that can be removed as one group.
    const laneWidth=3.55,course=[0,-1,0,1,1,-1,0,-1,1,0,-1,1];
    const gates=course.map((x,i)=>({x:x*laneWidth,d:(i+.70)*car.total/course.length}));
    const original=e.actors.length;
    let lastRail=-1,firstWeather=true;
    const weather=[
        {rain:.82,wetness:1,clouds:.82,mist:.54,wind:[1.2,.35]},
        {rain:0,wetness:.96,clouds:.45,mist:.25,wind:[.64,-.42]},
        {rain:0,wetness:0,clouds:.14,mist:.095,wind:[.2,-.11]}
    ];
    const trains=e.actors.flatMap((a,i)=>a[0]>=49201&&a[0]<=49248?[[i,a[7]*Math.PI/180]]:[]);
    let elapsed=0,trial=false,done=false,next=0,hits=0,lane=0,light=true,kmh=0,notice=0,miss=false;
    function placeGates(){
        for(const g of gates){
            const angle=g.d/65;
            const post=(offset,y,w,h,depth,tint)=>{
                const r=65+g.x+offset;
                const a=e.createActor(0,[r*Math.cos(angle)-65,y,-r*Math.sin(angle)]);
                a[7]=angle*180/Math.PI;
                a.splice(9,11,w,h,depth,...tint,.21,.08,4.1,-1,0);
                e.addActor(a);
            };
            const tint=[.11,1,.65];
            for(const sign of [-1,1]){
                post(sign*2.15,1.31,.085,2.61,.115,tint);
                post(sign*1.79,2.59,.806,.086,.117,tint);
                post(sign*1.85,.052,.65,.051,.23,tint);
            }
            post(0,.026,3.09,.014,.083,tint);
        }
        e.updateActors();
    }
    const hud=document.createElement('div');
    hud.className='racing';
    hud.hidden=true;
    hud.innerHTML='<div class="dash glass"><strong id="points"></strong><span id="nextGate" role="status"></span><span id="chrono"></span></div>'+
        '<div class="steer"><button class="glass" id="leftLane" aria-label="Steer left">‹</button><button class="glass" id="rightLane" aria-label="Steer right">›</button></div>';
    $('ui').append(hud);
    chart([['Track','track'],['Lap distance','lap',true],['Laps complete','laps']]);
    const speed=slider('carSpeed','Speed',36,144,1,72,v=>v+' km/h',()=>{});
    const scale=slider('scale','Render scale',50,100,1,100,v=>v+'%',v=>{e.setRenderScale(v);e.reset=true});
    buttons([['restart',icon('reset')+' Restart',()=>reset(trial)],['lights','Lights',()=>{
        light=!light;car.lights(light);$('lights').setAttribute('aria-pressed',String(light));
    }]]);
    $('lights').setAttribute('aria-pressed','true');
    const run=document.createElement('button');
    run.id='race';run.className='action';run.textContent='Gate run';
    run.title='Steer through twelve green gates (G)';
    $('tour').after(run);
    const note=document.createElement('p');note.className='note';$('controls').append(note);
    function hint(){
        note.textContent=trial?'Change lanes with A and D or tap the arrows. Each missed gate adds two seconds.':'Drive a lap or try Gate run. Steer with A and D. W and S change your speed.';
    }
    function reset(racing){
        trial=racing;car.reset();elapsed=lane=hits=next=notice=0;miss=false;done=false;
        e.actors.length=original;
        if(trial)placeGates();else e.updateActors();
        textAt('race',trial?'Exit run':'Gate run');
        hud.hidden=!trial;
        document.body.classList.toggle('trial',trial);
        run.setAttribute('aria-pressed',String(trial));
        $('tour').disabled=false;
        hint();
        if(trial){window.lab.preset(1);inspector(false);window.lab.play(true)}
        else{window.lab.preset(0);inspector(!narrow.matches)}
    }
    run.onclick=()=>reset(!trial);
    function steer(side){
        if(!done)lane=clamp(lane+side,-1,1);
    }
    $('leftLane').onclick=()=>steer(-1);
    $('rightLane').onclick=()=>steer(1);
    document.addEventListener('keydown',event=>{
        if(event.altKey||event.metaKey||event.ctrlKey)return;
        switch(event.code){
            case 'KeyG':if(!event.repeat)reset(!trial);break;
            case 'KeyD':case 'KeyA':if(!event.repeat)steer(event.code==='KeyD'?1:-1);break;
            case 'KeyW':case 'KeyS':speed.refresh(clamp(+speed.value+(event.code==='KeyW'?6:-6),36,144));break;
            case 'KeyR':if(trial)reset(true);else return;break;
            case 'ArrowLeft':case 'ArrowRight':
                if(!trial||event.target.tagName==='INPUT')return;
                if(!event.repeat)steer(event.code==='ArrowRight'?1:-1);
                break;
            case 'Space':
                if(!trial||(!done&&event.target.tagName==='BUTTON'&&!event.target.closest('.steer')))return;
                if(done)reset(true);else window.lab.play(!window.lab.playing);
                break;
            default:return;
        }
        event.stopImmediatePropagation();
        event.preventDefault();
    });
    function updateRail(){
        for(const [index,start] of trains){
            const angle=(start-elapsed*.217)%(2*Math.PI);
            const a=e.actors[index];
            a[3]=71.622*Math.cos(angle)-65;a[5]=-71.622*Math.sin(angle);a[7]=angle*180/Math.PI;
            e.buffer().set(a);
            if(!e.api.set_actor(index))throw Error('Railcar update failed.');
        }
    }
    function judge(before,oldLane){
        if(next<gates.length&&car.distance>=gates[next].d){
            const g=gates[next++];
            const t=clamp((g.d-before)/Math.max(.0001,car.distance-before),0,1);
            const hit=Math.abs(g.x-(oldLane+(car.lateral-oldLane)*t))<=1.26;
            if(hit)hits++;
            miss=!hit;
            $('points').style.color=hit?'#8bffd9':'#ff967a';
            notice=elapsed+.52;
        }
        if(car.distance>=car.total-.00001){
            done=true;
            window.lab.play(false);
            $('tour').disabled=true;
            textAt('nextGate','Finish · R to retry');
        }
        if(elapsed>=notice)$('points').style.color='';
        if(!done){
            const target=gates[next];
            const delta=target?Math.round(target.x/laneWidth)-lane:0;
            textAt('nextGate',!target?'Finish line':delta===0?'Hold lane':(delta>0?'Right':'Left')+(Math.abs(delta)>1?' × 2':''));
        }
        const missed=elapsed<notice&&miss;
        textAt('points',missed&&!done?'Miss  +2 s':hits+' / 12 gates');
        textAt('chrono',(elapsed+2*(next-hits)).toFixed(2)+' s');
    }
    hint();
    return {
        modes:['Rain','Wet','Dry'],views,heading:'Night circuit',cta:'Drive',className:'night',
        zoom:[.52,1.55],minY:.22,tilt:[-.78,1.23],maxPixels:2660000,
        mode(i){
            e.setWeather(weather[i],firstWeather?0:1.6);
            firstWeather=false;
            e.setRenderScale(+scale.value);
        },
        play(on){if(done&&on)window.lab.play(false)},
        tick(dt,t,index){
            const before=car.distance,oldLane=car.lateral;
            kmh=+speed.value;
            if(trial)dt=done?0:Math.min(dt,Math.max(0,car.total-before)*3.6/kmh);
            elapsed+=dt;
            car.step(dt,kmh,lane*laneWidth,index!==1);
            if(elapsed!==lastRail){updateRail();lastRail=elapsed;}
            if(trial)judge(before,oldLane);
        },
        stats(){
            const f=trial?car.distance/car.total:car.distance%car.total/car.total;
            textAt('track',trial?'Gate run':'Free drive');
            textAt('lap',Math.floor(f*car.total)+' / '+Math.round(car.total)+' m');
            textAt('laps',trial?+done:Math.floor(car.distance/car.total));
            progress(f);
        }
    };
}
