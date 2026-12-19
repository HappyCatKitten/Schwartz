function makeStudy(e){
    const views=[
        ['Headland',[21.3,15.2,45.9],[-1.7,11.38,-1],42],
        ['Cliff face',[-17,8,11],[-11,6,0],54],
        ['Lantern',[17,21,16],[2,16,-1],50],
        ['West bay',[-28,6.2,41],[5,10,0],41],
        ['Offshore',[53,11,26],[8,9.3,1],44]
    ];
    chart([['Source triangles','src'],['Drawn triangles','shown',true],
        ['Mesh buffers','mem'],['Resident pages','pages']]);
    let current=0,light=false;
    const apply=flush=>{
        const pages=current===2?2:+limit.value;
        e.setGeometryBudget({pages,uploads:8,triangles:Math.min(800000,Math.max(145000,pages*745))});
        e.setGeometryMode(true,current===1,flush);
        e.reset=true;
    };
    const limit=slider('budget','Page budget',32,1024,32,384,v=>v+' pages',()=>apply(false));
    const az=e.settings[2];
    buttons([
        ['reload',icon('reset')+' Reload pages',()=>apply(true)],
        ['sun','Sunset',()=>{
            light=!light;
            e.settings[2]=light?2:az;
            e.settings[3]=light?8:12;
            e.updateSettings();e.reset=true;
            $('sun').setAttribute('aria-pressed',String(light));
        }]
    ]);
    $('sun').setAttribute('aria-pressed','false');
    $('shown').title='Visible rock geometry, excluding buildings and water';
    $('mem').title='Vertex and index buffers in the page cache';
    $('pages').title='Unique pages in the GPU cache, including both base meshes';
    return {
        modes:['Shaded','Clusters','Base mesh'],views,heading:'Virtual geometry',minY:1.75,zoom:[.26,3.8],
        mode(i,prev){
            current=i;
            limit.disabled=$('reload').disabled=i===2;
            if(i===2){
                limit.closest('div').querySelector('output').textContent='2 roots';
                limit.style.setProperty('--pc','0%');
            }else limit.refresh(limit.value);
            apply(i===2||prev===2);
        },
        motion(t,i){
            const s=t*Math.PI/21;
            const bend=.5-.5*Math.cos(s);
            return [-(i===3?-.79:1.31)*bend,.23*Math.sin(s*2)+bend*.17,1-.47*bend,0];
        },
        stats(){
            const s=e.geometryStats();
            textAt('src',fmt.format(s.sourceTriangles));
            textAt('shown',fmt.format(s.triangles));
            textAt('mem',(s.gpuBytes/1048576).toFixed(2)+' MiB');
            textAt('pages',s.resident+' / '+fmt.format(s.budget.pages));
            progress(s.resident/s.budget.pages);
            $('reload').title=s.lastError||fmt.format(s.received)+' archive bytes read in '+s.reads+' reads';
        }
    };
}
