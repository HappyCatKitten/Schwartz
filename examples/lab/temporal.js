// Driving and capture rig for a repeatable temporal reconstruction test.
function makeStudy(e){
    const car=circuitRig(e);
    let mode=0;
    const views=[
        ['Apex',[4.1,1.19,-5.7],[-.78,.44,-.54],36],
        ['Chase',[-2.35,1.49,5.51],[.63,.43,-.62],40],
        ['Spokes',[3.54,.56,-2.61],[.64,.23,-1.55],32],
        ['Overpass',[-3.73,6.45,-5.22],[.6,.24,-.58],39],
        ['Causeway',[9.5,4.81,10.6],[-.83,.8,-1.22],37]
    ];
    chart([['Output','resolution',true],['Rendered','rendered'],['Pixels shaded','cost'],['Moving parts','rig']]);
    function choose(){
        e.taa=mode!==1;
        e.setRenderScale(mode===2?100:+scale.value);
        scale.disabled=mode===2;
        e.reset=true;
    }
    const scale=slider('scale','Render scale',50,100,1,75,v=>v+'%',choose);
    const speed=slider('carSpeed','Speed',18,144,1,72,v=>v+' km/h',()=>{});
    buttons([['restart',icon('reset')+' Restart lap',()=>car.reset()],
        ['clear','Clear history',()=>{e.reset=true}]]);
    const note=document.createElement('p');note.className='note';$('controls').append(note);
    return {
        modes:['Temporal','Spatial','Full res'],views,heading:'Reconstruction',cta:'Drive',className:'lighting',
        zoom:[.52,1.65],minY:.24,tilt:[-.74,1.21],
        mode(i){
            mode=i;
            choose();
            $('clear').disabled=i===1;
            if(i===2)scale.parentElement.firstChild.lastChild.textContent='100%';
            else scale.refresh(+scale.value);
            note.textContent=[
                'Watch the wheel spokes and bridge cables as the engine combines samples from several frames.',
                'Each frame uses only its own samples. Compare the lane markings and thin cables in motion.',
                'The engine shades every output pixel and uses temporal anti-aliasing at full resolution.'
            ][i];
        },
        tick(dt){car.step(dt,+speed.value)},
        stats(){
            const s=e.lightingStats();
            const shaded=s.width*s.height/(s.outputWidth*s.outputHeight);
            textAt('resolution',s.outputWidth+' × '+s.outputHeight);
            textAt('rendered',s.width+' × '+s.height);
            textAt('cost',(shaded*100).toFixed(1)+'%');
            textAt('rig',mode===1?'History off':String(s.motion.moving));
            progress(shaded);
        }
    };
}
