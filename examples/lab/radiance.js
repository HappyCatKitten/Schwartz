function makeStudy(e){
    const views=[
        ['Gallery',[0,2.1,4.4],[0,1.42,-1.7],56],
        ['Matte',[-1.27,1.88,2.18],[-2.23,1.66,-.76],39],
        ['Chrome',[.32,2.7,2.34],[0,2.14,-1],40],
        ['Brass',[1.24,2.1,2.26],[2.23,1.66,-.76],40],
        ['Emitter',[.35,2.6,.41],[0,2.38,5.14],64]
    ];
    chart([['Light probes','probes',true],['Surface voxels','occupied'],['Field atlas','atlas']],false);
    const i=e.actors.findIndex(a=>a[0]===47001);
    if(i<0)throw Error('Load the radiance_gallery example with this study.');
    const panel=e.actors[i];
    const defaults=e.settings.slice();
    const emitters=e.actors.map(a=>a[17]);
    const amber=[1,.39,.11],ice=[.04,.72,1];
    let room=false,tone=0,mode=0;
    function apply(x,glow,color){
        panel[3]=x;panel[17]=glow;
        panel.splice(12,3,...color);
        e.buffer().set(panel);
        if(!e.api.set_actor(i))throw Error('Light panel update failed.');
    }
    function edit(){
        window.lab.play(false);
        apply(+position.value,+power.value,tone===0?amber:ice);
    }
    const position=slider('x','Emitter position',-2.25,2.25,.05,-1.85,x=>(x>0?'+':'')+x.toFixed(2)+' m',edit);
    const power=slider('power','Intensity',0,7,.05,2.45,x=>x.toFixed(2)+' ×',edit);
    function preset(k){
        tone=k;
        position.refresh(k===0?-1.85:1.75);
        power.refresh(k===0?2.45:4.25);
        edit();e.reset=true;
        highlight(k);
    }
    function highlight(which){
        ['warm','cool'].forEach((id,j)=>$(id).setAttribute('aria-pressed',String(which===j)));
    }
    function isolate(){
        room=!room;
        for(const k of [4,6,15])e.settings[k]=room?0:defaults[k];
        e.updateSettings();
        for(let n=0;n<emitters.length;n++)if(i!==n&&emitters[n])e.actors[n][17]=room?0:emitters[n];
        e.updateActors();e.reset=true;
        $('dark').setAttribute('aria-pressed',String(room));
    }
    buttons([['warm','<span class="swatch amber"></span>Amber',()=>preset(0)],
        ['cool','<span class="swatch cyan"></span>Ice',()=>preset(1)],['dark','Isolate',isolate]]);
    highlight(0);$('dark').title='Switch off sunlight, ambient and all other emitters';
    $('dark').setAttribute('aria-pressed','false');
    const note=document.createElement('p');
    note.className='note';note.textContent='The light panel sits behind the starting camera. Look for its reflection in the chrome.';
    $('controls').append(note);
    return {
        modes:['World GI','Screen only','Bounce'],views,heading:'Light field',className:'lighting',cta:'Move light',
        zoom:[.52,1.5],orbit:[-1.11,1.11],tilt:[-.4,.62],minY:.58,wideFov:100,
        constrain(eye){
            eye[0]=clamp(eye[0],-4.1,4.1);
            eye[1]=Math.min(4.29,eye[1]);eye[2]=clamp(eye[2],.54,4.74);
        },
        play(enabled){
            highlight(enabled?-1:tone);
        },
        mode(i){
            mode=i;e.debug=i===2?4:0;e.setRadiance(i!==1);
        },
        tick(dt,t){
            if(!dt)return;
            const y=.5-.5*Math.cos(t*.72);
            const color=amber.map((c,j)=>c*(1-y)+ice[j]*y);
            const x=-1.85+3.6*y,k=2.45+1.8*y;
            position.refresh(x);power.refresh(k);
            apply(x,k,color);
            tone=Number(y>.5);
        },
        stats(){
            const s=e.lightingStats().radiance;
            textAt('probes',mode===1?'Off':fmt.format(s.active));
            textAt('occupied',mode===1?'—':fmt.format(s.occupied));
            textAt('atlas',s.bytes?fmt.format(Math.round(s.bytes/1024))+' KiB':'—');
        }
    };
}
