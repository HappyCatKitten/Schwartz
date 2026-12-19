// The file embeds one complete pack for offline use. The engine admits
// nearby detail cells into a bounded cache just as it does over HTTP.
function makeStudy(e){
    const base=e.partitionStats().budget;
    const views=[
        ['Harbor',[26,13,163],[-14,41,-16],50],
        ['Canal',[-10,5,98],[0,15,0],52],
        ['Café',[26,4.18,84],[29,7.52,25],57],
        ['Tram',[-11,18,52],[16,13,31],49],
        ['Skyline',[103,118,152],[-59,25,-56],45],
        ['North',[3,5.8,-1109],[1,15,-1208],57]
    ];
    const landmarks=[[-1,0],[0,0],[0,1],[1,1]].map(([x,z])=>e.findCell(x,z));
    let mode=0,hidden=false,distance=0,blend=0;
    chart([['Detail cells','resident',true],['Local actors','actors'],['Distant proxies','proxies'],['Evicted cells','evicted'],['Detail data','bytes']]);
    function apply(){
        const near=+range.value;
        const budget=[
            {...base,near},
            {...base,near:0,hysteresis:0,actors:1,bytes:1},
            {...base,near,far:near+8,hysteresis:4}
        ][mode];
        e.setPartitionBudget(budget);
        range.disabled=mode===1;
        e.reset=true;
    }
    const range=slider('range','Detail radius',36,174,2,96,v=>v+' m',apply);
    const speed=slider('pace','Cruise speed',5,60,1,24,v=>v+' m/s',()=>{});
    buttons([['landmarks','Hide landmarks',()=>{
        hidden=!hidden;
        for(const cell of landmarks)e.editCell(cell,1,hidden?{hidden:true}:null);
        textAt('landmarks',hidden?'Restore landmarks':'Hide landmarks');
        $('landmarks').setAttribute('aria-pressed',String(hidden));
        e.reset=true;
    }],['return',icon('reset')+' Harbor',()=>window.lab.preset(0)]]);
    const note=document.createElement('p');note.className='note';$('controls').append(note);
    return {
        modes:['Stream','Proxies','Nearby'],views,heading:'World partition',cta:'Cruise',className:'lighting',
        zoom:[.52,1.58],minY:1.55,tilt:[-.33,.8],orbit:[-1.11,1.11],maxPixels:2560000,
        mode(i){
            mode=i;apply();
            note.textContent=[
                'Cruise through 575 cells. The cache keeps nearby detail and uses simple silhouettes in the distance.',
                'Only the simplified city is visible. The same models cover a cell while its full details load.',
                'The far radius follows the detail radius. Watch where the last buildings disappear.'
            ][i];
        },
        preset(i){distance=i===5?1237:0;blend=0},
        pose(t,i){
            if(!blend)return views[i];
            const [label,eye,target,fov]=views[i];
            const z=128-distance;
            const x=3*Math.sin(distance/147.2);
            const s=blend*blend*(3-2*blend);
            const tween=(a,b)=>a.map((p,j)=>p+(b[j]-p)*s);
            // Take the high camera above the roofs during its approach. Start
            // the lower views straight on the water to avoid flying into shops.
            const p=tween(eye,[x,5.8,z]);
            const b=tween(target,[x+Math.sin(distance/57),14.9,z-87]);
            if(i===4)p[1]+=Math.sin(Math.PI*s)*42;
            return [label,p,b,fov+(57-fov)*s];
        },
        tick(dt,t,i){
            if(!dt)return;
            if(blend<1){blend=Math.min(1,blend+dt/(reduce.matches?.15:i===4?4.6:2.55));return}
            if(distance===1280){
                window.lab.play(false);
                return;
            }
            distance=Math.min(1280,distance+dt*+speed.value);
        },
        play(on){
            if(on&&distance>=1280){distance=0;blend=1;e.reset=true}
        },
        stats(){
            const s=e.partitionStats();
            textAt('resident',s.resident+' / '+s.budget.cells);
            textAt('actors',fmt.format(s.actors));
            textAt('proxies',fmt.format(s.proxies));
            textAt('evicted',fmt.format(s.totalEvictions));
            textAt('bytes',(s.bytes/1024).toFixed(1)+' KiB');
            progress(s.resident/s.budget.cells);
        }
    };
}
