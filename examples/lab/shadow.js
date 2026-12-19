function makeStudy(e){
    const views=[
        ['Sun court',[-.88,1.79,5.6],[0,2.17,-2.5],54],
        ['Pergola',[-1.28,3.8,4.2],[-1.57,.1,1.16],42],
        ['Dial',[2.7,2.85,.89],[0,2.57,-2.62],51],
        ['Steps',[-2.25,1.08,1.79],[.15,1.58,-2.53],60],
        ['Aperture',[1.49,3.52,5.99],[.23,1.3,-1.23],64]
    ];
    chart([['Shadow pitch','pitch',true],['Resident tiles','tiles'],['Cache hits','hits'],['Redrawn this frame','jobs']]);
    let mode=0,shadow=false;
    const i=e.actors.findIndex(a=>a[0]===48001);
    if(i<0)throw Error('Use the sundial example with this study.');
    function display(){
        e.debug=mode===2?8:shadow?6:0;
        e.reset=true;
        $('only').disabled=mode===2;
        $('refresh').disabled=mode===1;
        $('only').setAttribute('aria-pressed',String(shadow));
        $('refresh').title='Flush the atlas and watch the tiles refill';
    }
    function flush(){
        e.setShadowPages(false);
        e.setShadowPages(true);
        e.reset=true;
    }
    slider('height','Sun elevation',22,69,1,e.settings[3],v=>v+'°',v=>{
        e.settings[3]=v;
        e.updateSettings();
    });
    slider('quality','Shadow quality',0,3,1,2,v=>['Low','Medium','High','Ultra'][v],v=>{
        e.quality=v;e.reset=true;
    });
    buttons([['only','Shadows only',()=>{shadow=!shadow;display()}],['refresh',icon('reset')+' Refill',flush]]);
    const note=document.createElement('p');note.className='note';$('controls').append(note);
    return {
        modes:['Fine tiles','Cascades','Coverage'],views,heading:'Shadow atlas',cta:'Turn dial',className:'lighting',
        zoom:[.38,1.48],orbit:[-1.11,1.11],tilt:[-.65,1.13],minY:.33,
        constrain(eye,index){eye[0]=clamp(eye[0],-5.64,5.87);eye[1]=Math.min(4.65,eye[1]);eye[2]=clamp(eye[2],index===1?1.13:-3.8,7.22)},
        mode(i){
            mode=i;
            e.setShadowPages(i!==1);
            note.textContent=i===2?'Teal tiles use the fine atlas. Amber areas fall back to the wider cascades.':'Try the Pergola camera to inspect the gaps between narrow slat shadows.';
            display();
        },
        tick(dt,t){
            if(!dt)return;
            const a=e.actors[i];
            a[7]=(a[7]+dt*43)%360;
            e.buffer().set(a);
            if(!e.api.set_actor(i))throw Error('Dial update failed.');
        },
        stats(){
            const s=e.lightingStats().shadowPages;
            const pitch=mode===1?76000/[1024,1536,2048,3072][e.quality]:3000/([128,192,256,384][e.quality]-8);
            textAt('pitch',pitch.toFixed(1)+' mm');
            textAt('tiles',mode===1?'Off':s.resident+' / 64');
            textAt('hits',mode===1?'—':s.hits+' / '+s.requested);
            textAt('jobs',mode===1?'—':s.drawn);
            progress(mode===1?0:s.resident/64);
        }
    };
}
