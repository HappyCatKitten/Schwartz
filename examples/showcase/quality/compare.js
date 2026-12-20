const pairs=@@PAIRS@@, pairBox=one('.compare-frame'), split=one('.compare-frame input');
const [methods,credit]=all('#pair .links a:not(#download-reel)');
const stillHelp=one('#pair > .hint');
const defaultLinks={methods:methods.href,credit:credit.href,author:credit.textContent,help:stillHelp.textContent};
let selected=0,request=0;
const reel=one('#reel'), movie=one('.stereo video'), seek=one('#seek');
const filmRate=60;
let filmFrames=1200;
let currentReel=null, watchId=0;
function reelLayout(mode){
  one('.stereo').dataset.mode=mode;
  all('#reel-modes button').forEach(b=>b.setAttribute('aria-pressed',String(b.dataset.mode===mode)));
}
function displayFrame(stamp){
  const n=Math.max(0,Math.min(filmFrames-1,Math.floor(stamp*filmRate+1e-4)));
  seek.value=String(n);
  one('#ticker').textContent=(n/filmRate).toFixed(2).padStart(5,'0')+' s';
  one('#frame').textContent='Frame '+n;
}
function tickReel(){
  displayFrame(movie.currentTime);
  if(!movie.paused)watchId=requestAnimationFrame(tickReel);
}
function stopReel(){
  cancelAnimationFrame(watchId);
  movie.pause();
  one('#transport').textContent='Play';
  one('#overlay').hidden=movie.currentTime>0;
}
function changeReel(row){
  stopReel();
  reel.hidden=!row.film;
  pairBox.hidden=one('#splits').hidden=!!row.film;
  one('#download-reel').hidden=!row.film;
  one('#pair > .hint').hidden=!!row.film;
  currentReel=row.film||null;
  if(!currentReel){
    if(movie.hasAttribute('src')){movie.removeAttribute('src');movie.load()}
    return;
  }
  one('#reel-status').textContent='';
  one('#overlay').hidden=false;
  seek.disabled=true;
  filmFrames=row.frames??1200;
  seek.max=String(filmFrames-1);
  const a=row.left||'UnrealGame',b=row.right||'Schwartz';
  for(const [k,label] of [a,b].entries()){
    all('.stereo > span')[k].textContent=label;
    one('#reel-modes [data-mode="'+(k?'right':'left')+'"]').textContent=label;
  }
  displayFrame(0);
  movie.src='../films/'+currentReel+'.mp4';
  movie.setAttribute('aria-label',row.title+' · '+a+' on the left, '+b+' on the right');
  one('#compare-note').textContent=row.note;
  one('#pair .head a').href=row.run;
  one('#download-reel').href=movie.src;
  const cut=one('[data-jump="cut"]'),lamp=one('[data-jump="lamp"]');
  cut.textContent=row.cutLabel||'Camera cut';
  lamp.textContent=row.lampLabel||'Lamp on';
  if(row.cut<row.lamp)lamp.before(cut);else cut.before(lamp);
}
async function toggleReel(){
  if(!movie.paused){stopReel();return}
  const choice=currentReel;
  try{
    if(movie.ended)movie.currentTime=0;
    await movie.play();
  }catch(error){
    if(currentReel===choice&&error.name!=='AbortError')one('#reel-status').textContent='Unable to play the comparison. Try the MP4 link below.';
  }
}
function jumpReel(value){
  if(seek.disabled)return;
  stopReel();
  const next=Math.min(filmFrames-1,Math.max(0,value));
  movie.currentTime=(next+0.25)/filmRate;
  one('#overlay').hidden=true;
  displayFrame(movie.currentTime);
}
seek.oninput=()=>jumpReel(+seek.value);
movie.onloadedmetadata=()=>{
  if(currentReel){
    seek.disabled=false;
    one('#reel-status').textContent='';
  }
};
movie.onerror=()=>{
  if(currentReel)one('#reel-status').textContent='This browser could not load the comparison. Try the MP4 link below.';
};
movie.onplay=()=>{
  one('#transport').textContent='Pause';
  one('#overlay').hidden=true;
  cancelAnimationFrame(watchId);tickReel();
};
movie.onpause=()=>{if(movie.paused)stopReel()};
movie.onended=()=>displayFrame(movie.duration);
one('#transport').onclick=movie.onclick=one('#overlay').onclick=toggleReel;
all('#reel-modes button').forEach(b=>b.onclick=()=>reelLayout(b.dataset.mode));
all('[data-step]').forEach(b=>b.onclick=()=>jumpReel(+seek.value+(+b.dataset.step)));
all('[data-jump]').forEach(b=>b.onclick=()=>jumpReel(pairs[selected][b.dataset.jump]));
one('#expand').hidden=!document.fullscreenEnabled||!reel.requestFullscreen;
one('#expand').onclick=async()=>{
  try{
    if(document.fullscreenElement)await document.exitFullscreen();
    else await reel.requestFullscreen();
  }catch{one('#reel-status').textContent='Full screen is unavailable in this window.'}
};
document.addEventListener('visibilitychange',()=>{if(document.hidden)stopReel()});
reelLayout(matchMedia('(max-width:650px)').matches?'left':'both');
// Clip the left viewport, not its scaled contents. Both captures always
// project the same source pixel to the same point on the divider.
function setupDetails(parts){
  const menu=one('#look');
  const pictures=[one('#left'),one('#right')];
  menu.replaceChildren();
  menu.hidden=!parts?.length;
  function show(button,x=50,y=50,k=1){
    const edge=50/k;
    const clamp=v=>Math.min(100-edge,Math.max(edge,v));
    const transform=k===1?'none':
      'translate(50%,50%) scale('+k+') translate(-'+clamp(x)+'%,-'+clamp(y)+'%)';
    for(const img of pictures)img.style.transform=transform;
    for(const b of menu.children)b.setAttribute('aria-pressed',String(b===button));
  }
  show(null);
  if(menu.hidden)return;
  for(const [label,x,y,scale] of [['Full frame',50,50,1],...parts]){
    const b=document.createElement('button');
    b.textContent=label+(scale===1?'':' ×'+scale);
    b.onclick=()=>show(b,x,y,scale);
    b.setAttribute('aria-pressed',String(scale===1));
    menu.append(b);
  }
}
function divide(pos){
  const pair=pairs[selected];
  split.value=String(pos);
  pairBox.style.setProperty('--cut',pos+'%');
  one('#caption-left').hidden=pos<23;
  one('#caption-right').hidden=pos>77;
  one('.divider').hidden=(pos===0||pos===100);
  all('#splits button').forEach(b=>b.setAttribute('aria-pressed',String(+b.dataset.split===pos)));
  split.setAttribute('aria-valuetext',pos+' percent '+pair.left);
}
function showMeasurements(row){
  const box=one('#pair-stats');
  box.replaceChildren();
  box.hidden=!row.stats?.length;
  for(const metric of row.stats||[]){
    const block=document.createElement('section');
    const title=document.createElement('h3');
    title.textContent=metric.name;
    block.append(title);
    const max=Math.max(...metric.values);
    const fmt=new Intl.NumberFormat('en-GB',{minimumFractionDigits:metric.digits||0,maximumFractionDigits:metric.digits||0});
    for(const [k,value] of metric.values.entries()){
      const line=document.createElement('div'), label=document.createElement('span');
      const reading=document.createElement('b'), bar=document.createElement('i');
      line.className='pair-reading';
      label.textContent=k?row.right:row.left;
      reading.textContent=fmt.format(value)+(metric.unit?' '+metric.unit:'');
      bar.setAttribute('aria-hidden','true');
      bar.style.setProperty('--n',(max?100*value/max:0)+'%');
      line.append(label,reading,bar);
      block.append(line);
    }
    box.append(block);
  }
}
function showScale(rows){
  const box=one('#fleet'),bars=one('#fleet-bars'),data=one('#fleet-data');
  box.hidden=!rows;
  bars.replaceChildren();data.replaceChildren();
  if(box.hidden)return;
  const set=one('#fleet-set'),tier=one('#fleet-tier'),metric=one('#fleet-value');
  for(const menu of [set,tier,metric])menu.selectedIndex=0;
  const number=v=>v.toLocaleString('en-GB');
  const bytes=v=>(v/1048576).toFixed(2)+' MiB';
  const time=v=>v.toFixed(2)+' ms';
  function format(key,v){
    if(['meshGPU','rangeBytes','traversalBytes'].includes(key))return bytes(v);
    if(key.endsWith('Ms'))return time(v);
    return number(v);
  }
  let index=null;
  function refresh(){
    const row=rows.find(r=>r.seriesName===set.value&&r.profile===tier.value);
    const {points,refused}=row,field=metric.value;
    const copies=set.value==='repeated',last=points.at(-1),count=copies?'copies':'models';
    const note=copies?'This stress test reuses one mesh for every instance.':
      'Each balloon has its own mesh. The 575-cell city streams around the camera.';
    const cap=refused?' The next mesh exceeded the budget at '+number(refused.at)+' models.':
      ' All '+number(last.count)+' '+count+' fitted in the test.';
    one('#fleet-note').textContent=note+cap;
    let peak=Math.max(...points.map(p=>p[field]));
    bars.replaceChildren();
    bars.style.setProperty('--steps',points.length);
    function inspect(i){
      index=i;
      const p=points[i];
      for(const [j,el] of [...bars.children].entries())el.setAttribute('aria-pressed',String(i===j));
      one('#fleet-read').textContent=number(p.count)+' '+(p.count===1?(copies?'copy':'model'):count)+' · '+
        metric.selectedOptions[0].textContent+' '+format(field,p[field]);
      data.replaceChildren();
      for(const [title,key] of [
        ['Visible instances','visible'],['Unique meshes','uniqueMeshes'],
        ['Source triangles','sourceTriangles'],['Drawn model triangles','drawn'],
        ['Mesh pages','pages'],['Mesh data','meshGPU'],['Range transfers','rangeBytes'],
        ['Traversal memory','traversalBytes'],['Median frame','medianMs'],['95th percentile','p95Ms'],
        ['Slowest warm frame','worstMs'],['Slowest loading frame','loadWorstMs']
      ]){
        const div=document.createElement('div'),term=document.createElement('dt'),value=document.createElement('dd');
        term.textContent=title;value.textContent=format(key,p[key]);
        div.append(term,value);data.append(div);
      }
    }
    for(const [i,p] of points.entries()){
      const button=document.createElement('button'),bar=document.createElement('i'),label=document.createElement('b');
      button.type='button';
      label.textContent=String(p.count);
      bar.style.height=(peak?100*p[field]/peak:0)+'%';
      button.setAttribute('aria-label',number(p.count)+' · '+format(field,p[field]));
      button.append(bar,label);button.onclick=()=>inspect(i);
      bars.append(button);
    }
    inspect(index===null?points.length-1:Math.min(index,points.length-1));
  }
  for(const menu of [set,tier])menu.onchange=()=>{index=null;refresh()};
  metric.onchange=refresh;
  refresh();
}
function showTravel(rows){
  const box=one('#travel-plot'),bars=one('#travel-bars'),mode=one('#space-mode');
  box.hidden=!rows;
  bars.replaceChildren();
  if(box.hidden)return;
  mode.selectedIndex=0;
  const max=Math.max(...rows.flat(2));
  let step=rows[0].findIndex(([,far])=>far===max);
  if(step<0)step=0;
  function display(){
    const [near,far]=rows[mode.selectedIndex][step];
    for(const [i,el] of [...bars.children].entries())el.setAttribute('aria-pressed',String(i===step));
    one('#travel-read').textContent='Step '+(step+1)+' · Near '+near.toFixed(3)+' · Far '+(far?far.toFixed(3):'0.000 (frozen)');
  }
  function refresh(){
    bars.replaceChildren();
    rows[mode.selectedIndex].forEach((values,i)=>{
      const b=document.createElement('button');
      b.type='button';
      b.setAttribute('aria-label','Step '+(i+1)+', near '+values[0].toFixed(3)+', far '+values[1].toFixed(3));
      for(const value of values){
        const bar=document.createElement('i');
        bar.style.height=(max?100*value/max:0)+'%';
        b.append(bar);
      }
      const x=document.createElement('span');
      x.textContent=String(i+1);
      b.append(x);
      b.onclick=()=>{step=i;display()};
      bars.append(b);
    });
    display();
  }
  mode.onchange=refresh;
  refresh();
}
function showGaps(row){
  const panel=one('#gaps'),bars=one('#bars'),control=one('#moment');
  panel.hidden=!row.intervals;
  bars.replaceChildren();
  if(panel.hidden)return;
  const timelines=row.intervals.map(gaps=>{
    let ms=0;
    return gaps.map((gap,i)=>({gap,i,end:ms+=gap}));
  });
  const longest=Math.max(...row.intervals.flat());
  const span=Math.ceil(Math.max(...timelines.map(t=>t.at(-1).end)));
  control.max=span;
  one('#scale span:last-child').textContent=span+' ms';
  const outputs=[];
  for(const [k,run] of timelines.entries()){
    const header=document.createElement('div'),reading=document.createElement('b');
    outputs.push(reading);
    header.append(k?row.right:row.left,reading);
    const chart=document.createElement('div');
    chart.className='intervals';
    chart.setAttribute('aria-hidden','true');
    for(const {gap,end} of run){
      const bar=document.createElement('i');
      bar.style.left=(end-gap)/span*100+'%';
      bar.style.width=gap/span*100+'%';
      bar.style.height=gap/longest*100+'%';
      chart.append(bar);
    }
    bars.append(header,chart);
  }
  const select=()=>{
    const time=control.valueAsNumber,readings=[];
    bars.style.setProperty('--time',Math.min(time/span*100,100)+'%');
    for(const [k,run] of timelines.entries()){
      const interval=run.find(sample=>sample.end>time);
      const label=interval?'Draw '+(interval.i+2)+' · '+interval.gap.toFixed(1)+' ms':'Run ended';
      outputs[k].textContent=label;
      readings.push((k?row.right:row.left)+' '+label);
    }
    one('#scale output').textContent=time+' ms';
    control.setAttribute('aria-valuetext',time+' ms. '+readings.join('. '));
  };
  control.oninput=select;
  const scrub=event=>{
    const rect=bars.getBoundingClientRect();
    control.value=String((event.clientX-rect.left)/rect.width*span);
    select();
  };
  bars.onpointerdown=event=>{
    if(event.button!==0)return;
    bars.setPointerCapture(event.pointerId);
    scrub(event);
  };
  bars.onpointermove=event=>{if(bars.hasPointerCapture(event.pointerId))scrub(event)};
  const peak=timelines[0].reduce((a,b)=>a.gap>=b.gap?a:b);
  const jump=()=>{control.value=String(peak.end-peak.gap/2);select()};
  one('#worst-gap').onclick=jump;
  jump();
}
function showZoom(scans){
  const box=one('#zoom-plot'),menu=one('#scan'),control=one('#zoom-position');
  box.hidden=!scans;
  menu.replaceChildren();
  if(box.hidden)return;
  for(const key of Object.keys(scans)){
    const name=key==='46'?'Sand 04':key==='44'?'Sand 01':'Scan · slot '+key;
    menu.add(new Option(name,key));
  }
  menu.value='46';
  const labels=all('.zoom-row span');
  const inspect=()=>{
    const frame=control.valueAsNumber,readings=[];
    one('#cut-line').setAttribute('transform','translate('+frame+' 0)');
    one('#zoom-read').textContent='Frame '+frame;
    for(const [k,run] of scans[menu.value].entries()){
      const [peak,count,exact]=run[frame];
      const label=(exact?'Exact mesh':peak.toFixed(3)+' px')+' · '+count.toLocaleString('en-GB')+' triangles';
      labels[k].textContent=label;
      readings.push((k?'Bounded ':'Original ')+label);
    }
    control.setAttribute('aria-valuetext','Frame '+frame+'. '+readings.join('. '));
  };
  const worst=()=>{
    const original=scans[menu.value][0];
    control.value=String(original.reduce((best,row,i)=>row[0]>original[best][0]?i:best,0));
    inspect();
  };
  const trace=()=>{
    for(const [k,run] of scans[menu.value].entries()){
      const points=run.map(([peak],i)=>i+' '+(119.5-49.75*peak).toFixed(2));
      one(k?'#new-cut':'#old-cut').setAttribute('d','M'+points.join(' L'));
    }
    worst();
  };
  const graph=one('#zoom-runs');
  const scrub=event=>{
    const rect=graph.getBoundingClientRect();
    control.value=String(240*(event.clientX-rect.left)/rect.width);
    inspect();
  };
  graph.onpointerdown=event=>{
    if(event.button!==0)return;
    graph.setPointerCapture(event.pointerId);
    scrub(event);
  };
  graph.onpointermove=event=>{if(graph.hasPointerCapture(event.pointerId))scrub(event)};
  menu.onchange=trace;
  control.oninput=inspect;
  one('#peak-frame').onclick=worst;
  trace();
}
function showRaster(rows){
  const box=one('#raster-table'),body=box.querySelector('tbody');
  box.hidden=!rows;
  body.replaceChildren();
  if(!rows)return;
  const names={windward:'Windward','tiny-outcrops':'Tiny outcrops','tiny-headlands':'Headlands',
    'plain-16':'Plain × 16','front-16':'Front first × 16'};
  for(const [scene,selected,...times] of rows){
    const row=document.createElement('tr'),heading=document.createElement('th');
    const [kind,layers]=scene.split('-');
    heading.textContent=names[scene]||((kind==='foliage'?'Foliage':'Texture')+' × '+layers);
    heading.scope='row';
    row.append(heading);
    for(const [i,t] of times.entries()){
      const cell=document.createElement('td');
      cell.textContent=t===null?'—':t.toFixed(3);
      if(i===selected){
        cell.className='chosen';
        cell.setAttribute('aria-label',cell.textContent+' ms, selected');
      }
      row.append(cell);
    }
    body.append(row);
  }
}
function showTrace(stages){
  const box=one('#trace'),nodes=one('#nodes'),status=one('#node');
  box.hidden=!stages;
  box.open=false;
  nodes.replaceChildren();
  status.replaceChildren();
  if(!stages)return;
  const title=i=>String(i+1).padStart(2,'0')+' '+stages[i].stage;
  const slots=items=>items.map(({slot,version})=>(typeof slot==='number'?'t':'')+slot+' v'+version).join(', ')||'none';
  function choose(i){
    const stage=stages[i];
    [...nodes.children].forEach((el,k)=>{
      el.classList.toggle('dep',stage.deps.includes(k));
      el.setAttribute('aria-pressed',String(i===k));
      el.setAttribute('aria-label',title(k)+(stage.deps.includes(k)?' (input)':''));
    });
    status.replaceChildren();
    for(const [tag,value] of [
      ['strong',title(i)],['b','Depends on '+(stage.deps.map(title).join(', ')||'no earlier stages')],
      ['span','Reads '+slots(stage.inputs)],['span','Writes '+slots(stage.outputs)]
    ]){
      const el=document.createElement(tag);el.textContent=value;
      status.append(el,document.createElement('br'));
    }
  }
  stages.forEach((stage,i)=>{
    const b=document.createElement('button');
    b.title=title(i);
    b.textContent=String(i+1).padStart(2,'0');
    b.onclick=()=>choose(i);
    nodes.append(b);
  });
  choose(stages.length-1);
}
async function selectPair(id){
  const turn=++request, row=pairs[id];
  selected=id;
  showMeasurements(row);
  showScale(row.scaleTest);
  showTravel(row.travel);
  showGaps(row);
  showZoom(row.zoom);
  showRaster(row.raster);
  showTrace(row.trace);
  methods.href=row.methods||defaultLinks.methods;
  credit.href=row.credit||defaultLinks.credit;
  credit.textContent=row.author||defaultLinks.author;
  stillHelp.textContent=row.help||defaultLinks.help;
  one('#pair .head a').textContent=row.linkLabel||'Run scene ↗';
  all('#views button').forEach((el,k)=>{
    el.hidden=pairs[k].group!==row.group;
    el.setAttribute('aria-pressed',String(k===id));
  });
  all('#groups button').forEach(el=>el.setAttribute('aria-pressed',String(el.textContent===row.group)));
  one('#pair .intro').textContent=row.description||({
    Reference:'Standalone UnrealGame 5.9 High and Schwartz Full on WebGPU. The two cameras use the original lens and position. Lighting, exposure and shading still differ. The live player has since received material fixes.',
    'Surface tests':'Isolate one property at a time. Both renderers use a fixed camera without temporal jitter. Measurements come from full-resolution buffer data.',
    Motion:'The same route runs twice in Schwartz. The control disables the animated lamp. Both passes use identical camera motion, simulation time and temporal jitter.'
  })[row.group]||'Drag the divider across the same shot to compare the original frame and the change.';
  one('#pair h2').textContent=row.scene||'Lower Sector · 1080p';
  setupDetails(row.details);
  changeReel(row);
  if(row.film)return;
  pairBox.setAttribute('aria-busy','true');
  one('#compare-note').textContent='Loading '+row.title+'…';
  let imgs=[one('#left'),one('#right')];
  for(const [k,img] of imgs.entries()){
    img.src='../media/'+(k===0?row.a:row.b)+'.webp';
    img.alt=row.title+' · '+(k===0?row.left:row.right);
  }
  try{
    await Promise.all(imgs.map(el=>el.decode()));
    if(request!==turn)return;
    one('#caption-left').textContent=one('[data-split="100"]').textContent=row.left;
    one('#caption-right').textContent=one('[data-split="0"]').textContent=row.right;
    one('#compare-note').textContent=row.note;
    divide(+split.value);
    pairBox.setAttribute('aria-busy','false');
    one('#pair .head a').href=row.run||'https://happycatkitten.github.io/Schwartz/#run/lower-sector/full/'+(id===1?'2':'1')+'/day';
  }catch{
    if(request===turn){
      pairBox.setAttribute('aria-busy','false');
      one('#compare-note').textContent='The capture could not load. Select the view again to retry.';
    }
  }
}
function goPair(id){
  history.replaceState(null,'','#pair/'+pairs[id].id);
  selectPair(id);
}
for(const group of new Set(pairs.map(r=>r.group))){
  const b=document.createElement('button');b.textContent=group;
  b.onclick=()=>goPair(pairs.findIndex(r=>r.group===group));one('#groups').append(b);
}
for(const [k,row] of pairs.entries()){
  const b=document.createElement('button');b.textContent=row.title;
  b.onclick=()=>goPair(k);one('#views').append(b);
}
all('#splits button').forEach(el=>el.onclick=()=>divide(+el.dataset.split));
split.addEventListener('input',()=>divide(+split.value));
const pairVisible=()=>{
  if(one('#pair').hidden){stopReel();return}
  const id=Math.max(0,pairs.findIndex(r=>r.id===location.hash.split('/')[1]));
  if(!request||selected!==id)selectPair(id);
};
window.addEventListener('hashchange',pairVisible);
new MutationObserver(pairVisible).observe(one('#pair'),{attributes:true,attributeFilter:['hidden']});
pairVisible();
