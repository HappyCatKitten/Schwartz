// Self-contained Sundial also runs in the gallery. The automatic backend keeps
// the original camera planner on WebGL 2 and on SDKs without shadow_feedback.
const sundialQuery=new URLSearchParams(location.search);
const inGallery=parent!==window;
const offlineLab=location.protocol==='file:';
function sundialEvent(name,info={}){
    if(inGallery)parent.postMessage({type:'schwartz:'+name,...info},offlineLab?'*':location.origin);
}
makeStudy.open=async canvas=>{
    const backend=sundialQuery.get('backend');
    let closed=false,engine;
    function close(){
        closed=true;
        engine?.dispose();
    }
    window.addEventListener('message',event=>{
        if(!inGallery||event.source!==parent||(!offlineLab&&event.origin!==location.origin))return;
        if(event.data?.type==='schwartz:dispose')close();
    });
    engine=await createEngine(canvas,0,{backend:['webgpu','webgl2'].includes(backend)?backend:'auto'});
    if(closed)engine.dispose();
    return engine;
};
makeStudy.failed=error=>sundialEvent('error',{message:String(error.message||error)});

function makeStudy(e){
    const views=[
        ['Sun court',[-.88,1.79,5.6],[0,2.17,-2.5],54],
        ['Pergola',[-1.28,3.8,4.2],[-1.57,.1,1.16],42],
        ['Dial',[2.7,2.85,.89],[0,2.57,-2.62],51],
        ['Steps',[-2.25,1.08,1.79],[.15,1.58,-2.53],60],
        ['Aperture',[1.49,3.52,5.99],[.23,1.3,-1.23],64],
        ['Aerial',[-8,29,-9],[-1.7,.35,.55],15]
    ];
    const aerial=views.length-1;
    const available=!!e.lightingStats().shadowFeedback?.supported;
    let mode=0,shadow=false,feedback=available,pose=0;
    const i=e.actors.findIndex(a=>a[0]===48001);
    if(i<0)throw Error('Use the sundial example with this study.');
    const homeAngle=e.actors[i][7];
    const backend=document.createElement('span');
    backend.className='micro api';
    backend.textContent=e.backend==='webgpu'?'WebGPU':'WebGL 2';
    $('heading').after(backend);

    chart([['Shadow pitch','pitch',true],['Resident tiles','tiles'],['Cache hits','hits'],
        ['Redrawn this frame','jobs'],['Fine shadow weight','weight',true],['Receiver samples','samples']]);
    $('weight').title='Mean contribution of the fine atlas after blending, sampled on visible surfaces.';
    $('samples').title='Number of receiver samples and how many frames ago they were measured.';
    const planner=document.createElement('div');
    planner.id='planner';
    planner.innerHTML='<div class="pair"><span>Tile selection</span><output id="cost"></output></div>'+
        '<div class="choice" role="group" aria-label="Tile selection">'+
        '<button id="predict">Prediction</button><button id="feedback">Feedback</button></div>';
    $('controls').append(planner);
    const predict=$('predict'),assist=$('feedback');
    predict.title='Use only the camera position, orientation and field of view.';
    assist.title=available?'Also use recent visible surfaces from the GPU.':'Receiver feedback requires WebGPU and shadow_feedback.';
    const sun=slider('height','Sun elevation',22,69,1,e.settings[3],v=>v+'°',v=>{
        e.settings[3]=v;
        e.updateSettings();
    });
    const quality=slider('quality','Shadow quality',0,3,1,2,v=>['Low','Medium','High','Ultra'][v],v=>{
        e.quality=v;e.reset=true;
    });
    buttons([['only','Shadows only',()=>{shadow=!shadow;display()}],['refresh',icon('reset')+' Refill',flush]]);
    $('refresh').title='Flush the atlas and watch the tiles refill';
    const note=document.createElement('p');note.className='note';$('controls').append(note);
    const test=document.createElement('button');
    test.id='aerial';
    test.innerHTML='Aerial test '+icon('arrow');
    test.title='Reset to a distant camera at Medium quality with the sun at 44°.';
    // Keep an A/B control on the canvas when the inspector is collapsed,
    // especially on narrow phones where the open panel covers the floor.
    const swap=document.createElement('button');
    swap.id='swap';
    swap.onclick=()=>plan(!feedback);
    document.querySelector('.tag').append(test,swap);

    function display(){
        const pages=mode!==1;
        e.debug=mode===2?8:shadow?6:0;
        e.reset=true;
        $('only').disabled=mode===2;
        $('refresh').disabled=!pages;
        $('only').setAttribute('aria-pressed',String(shadow&&mode!==2));
        predict.disabled=!pages;
        assist.disabled=!pages||!available;
        predict.setAttribute('aria-pressed',String(pages&&!feedback));
        assist.setAttribute('aria-pressed',String(pages&&feedback));
        swap.hidden=!(pages&&pose===aerial&&available);
        swap.textContent=feedback?'Try prediction':'Try feedback';
        note.textContent=mode===2?'Teal marks fine tiles. Amber shows where the wider cascades take over.':
            !pages?'Cascades cover the whole court. Switch to Fine tiles to sharpen the shadows under the slats.':
            !available?'This device uses camera prediction. Compare Fine tiles and Cascades from the Pergola. Feedback requires WebGPU.':
            pose===aerial?'The court sits beyond most camera samples. Switch tile selection and watch the stripes on the stone.':
            'Try the Aerial test to compare tile selection. Feedback adds a GPU pass and a 2 KiB read per capture.';
    }
    function plan(on){
        feedback=on&&available;
        e.setShadowFeedback?.(feedback&&mode!==1);
        display();
    }
    predict.onclick=()=>plan(false);
    assist.onclick=()=>plan(true);
    function flush(){
        e.setShadowPages(false);
        e.setShadowPages(true);
        e.reset=true;
    }
    function turn(angle){
        const dial=e.actors[i];
        dial[7]=angle;
        e.buffer().set(dial);
        if(!e.api.set_actor(i))throw Error('Dial update failed.');
    }
    return {
        modes:['Fine tiles','Cascades','Coverage'],views,heading:'Shadow atlas',cta:'Turn dial',className:'sundial',
        zoom:[.38,1.48],orbit:[-1.11,1.11],tilt:[-.65,1.13],minY:.33,
        constrain(eye,index){
            if(index===aerial){eye[1]=Math.max(8,eye[1]);return}
            eye[0]=clamp(eye[0],-5.64,5.87);
            eye[1]=Math.min(4.65,eye[1]);
            eye[2]=clamp(eye[2],index===1?1.13:-3.8,7.22);
        },
        start(lab){
            test.onclick=()=>{
                lab.preset(aerial);
                turn(homeAngle);
                sun.refresh(44);sun.oninput();
                quality.refresh(1);quality.oninput();
                shadow=false;
                lab.setMode(0);
                plan(true);
                flush();
            };
            if(sundialQuery.get('view')==='aerial')test.click();
            if(sundialQuery.get('view')==='pergola')lab.preset(1);
            if(sundialQuery.get('feedback')==='0')plan(false);
            if(sundialQuery.get('mode')==='cascades')lab.setMode(1);
            if(sundialQuery.get('mode')==='coverage')lab.setMode(2);
            if(inGallery){
                $('full').hidden=false;
                $('full').onclick=()=>sundialEvent('full');
            }
        },
        ready(){sundialEvent('ready',{backend:e.backend??'webgl2'})},
        preset(index){pose=index;display()},
        mode(index){
            mode=index;
            e.setShadowPages(index!==1);
            plan(feedback);
        },
        tick(dt){if(dt)turn((e.actors[i][7]+dt*43)%360)},
        stats(){
            const {shadowPages:s,shadowFeedback:f}=e.lightingStats();
            const pages=mode!==1;
            const pitch=pages?3000/([128,192,256,384][e.quality]-8):76000/[1024,1536,2048,3072][e.quality];
            textAt('pitch',pitch.toFixed(1)+' mm');
            textAt('tiles',pages?s.resident+' / 64':'Off');
            textAt('hits',pages?s.hits+' / '+s.requested:'—');
            textAt('jobs',pages?s.drawn:'—');
            textAt('weight',f?.active?(100*f.coverage).toFixed(1)+'%':'—');
            textAt('samples',f?.active?fmt.format(f.samples)+' · '+f.age+'f':f?.enabled?'Pending':'—');
            textAt('cost',!pages?'Off':!available?'Camera only':f.enabled?(f.bytes/1024)+' KiB buffers':'No readback');
            progress(pages?s.resident/64:0);
        }
    };
}
