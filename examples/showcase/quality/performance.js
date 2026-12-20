// All data comes from the same benchmark snapshot as the evidence links.
const showPerformance=(()=>{
  const routes=@@TIMINGS@@;
  const panel=one('#performance'), slider=one('.perf-graph input');
  const clocks=all('[data-clock]'), marker=one('.perf-cursor');
  const fmt=(n,decimals=2)=>n.toFixed(decimals);
  const number=n=>n.toLocaleString('en-US');
  const element=(tag,text='')=>{
    const node=document.createElement(tag);node.textContent=text;return node;
  };
  let route='street',mode='raf',ceiling=150;
  function point(){
    const values=routes[route][mode].samples, i=+slider.value;
    const label=mode==='queued'?'Frames '+i*8+'–'+(i*8+7):'Frame '+i;
    const text=label+' · '+fmt(values[i])+' ms'+(mode==='queued'?' mean':'');
    marker.style.left=100*i/(values.length-1)+'%';
    marker.style.setProperty('--dot',100*(1-values[i]/ceiling)+'%');
    slider.setAttribute('aria-valuetext',text);
    one('#trace-point').textContent=text;
  }
  slider.addEventListener('input',point);
  function trace(){
    const data=routes[route][mode], values=data.samples;
    panel.dataset.mode=mode;
    for(const button of clocks){
      const key=button.dataset.clock;
      button.setAttribute('aria-pressed',String(mode===key));
      button.querySelector('strong').textContent=fmt(routes[route][key].rate);
    }
    const names={raf:'Browser callback gaps',queued:'Time per queued draw',ue:'UnrealGame frame time'};
    one('#trace-title').textContent=(route==='street'?'Street':'Bridge')+' · '+names[mode];
    one('#trace-med').textContent=fmt(data.median);
    one('#trace-p95').textContent=fmt(data.p95);
    one('#trace-max').textContent=fmt(data.worst)+' ms';
    let note;
    if(mode==='queued')note='The detached canvas averaged '+fmt(data.mean)+' ms per draw including queue waits. Each point averages eight frames. Those averages can hide individual stalls.';
    if(mode==='raf')note='The headless browser drew once per animation callback on an attached canvas. '+data.stalls+' of 1,200 gaps exceeded 50 ms. The median alone hides those delays.';
    if(mode==='ue')note=number(data.over)+' of 1,200 frames exceeded the 16.67 ms budget for 60 Hz. The engine frame rate uses the mean frame time reported by the packaged game.';
    one('#trace-comment').textContent=note;
    const interval=data.worst<=60?20:50;
    ceiling=Math.ceil(data.worst/interval)*interval;
    const grid=one('.perf-grid');
    grid.replaceChildren();
    for(let n=0;n<=ceiling;n+=interval){
      const tick=element('div');
      tick.style.bottom=100*n/ceiling+'%';
      tick.append(element('span',n+(n===ceiling?' ms':'')));
      grid.append(tick);
    }
    one('.perf-graph polyline').setAttribute('points',values.map((v,i)=>
      fmt(i*1000/(values.length-1))+','+fmt(100*(1-v/ceiling))).join(' '));
    // Each batch spans eight frames. Label the first frame of its range.
    const spacing=mode==='queued'?8:1;
    all('.perf-x span').forEach((tick,i)=>{
      tick.textContent=number(Math.round((values.length-1)*i/4)*spacing);
    });
    slider.max=values.length-1;
    slider.value=values.indexOf(Math.max(...values));
    point();
  }
  for(const button of clocks)button.onclick=()=>{mode=button.dataset.clock;trace()};
  // The bars use one common ceiling across routes, without stacking scopes.
  const longest=Math.max(...Object.values(routes).flatMap(d=>[...d.webPasses,...d.ueScopes].map(row=>row[2])));
  const scale=Math.ceil(longest/5)*5;
  function bars(selector,rows){
    const table=one(selector);
    table.replaceChildren();
    const header=table.createTHead().insertRow();
    for(const name of ['GPU work','0–'+scale+' ms','Median','P95']){
      const th=element('th',name);th.scope='col';header.append(th);
    }
    const body=table.createTBody();
    for(const [label,median,p95] of rows){
      const row=body.insertRow();
      const title=element('th',label.replace(/([a-z])([A-Z])/g,'$1 $2').replace(/^./,c=>c.toUpperCase()));
      title.scope='row';title.title=label;
      const cell=element('td'), outer=element('span'), fill=element('b');
      cell.className='perf-bar';cell.setAttribute('aria-hidden','true');
      outer.style.setProperty('--width',100*p95/scale+'%');
      fill.style.setProperty('--width',100*median/p95+'%');
      outer.append(fill);cell.append(outer);
      row.append(title,cell,element('td',fmt(median,3)),element('td',fmt(p95,3)));
    }
  }
  function select(name){
    route=name==='bridge'?'bridge':'street';
    const data=routes[route], counts=data.webCounts;
    for(const link of all('.perf-routes a')){
      if(link.dataset.route===route)link.setAttribute('aria-current','page');
      else link.removeAttribute('aria-current');
    }
    for(const link of all('[data-raw]'))link.href=new URL(route+'-'+link.dataset.raw+'.json',link.href);
    trace();
    bars('#web-scopes',data.webPasses);bars('#ue-scopes',data.ueScopes);
    one('#web-counts').textContent=number(counts.render)+' render passes · '+number(counts.compute)+' compute passes';
    one('#ue-clock').textContent=fmt(data.gpuMedian)+' ms median GPU time · 1,200 frames';
    one('#perf-memory').textContent='Available memory fell to '+fmt(data.memory[0])+' GiB during queued draws and '+fmt(data.memory[1])+' GiB during callback testing. These host readings include other applications. Two earlier runs were interrupted and excluded. The memory guard stopped testing below 2.45 GiB available.';
  }
  select(route);
  return select;
})();
