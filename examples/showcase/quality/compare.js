const pairs=@@PAIRS@@, pairBox=one('.compare-frame'), split=one('.compare-frame input');
let selected=0,request=0;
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
async function selectPair(id){
  const turn=++request, row=pairs[id];
  selected=id;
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
  if(one('#pair').hidden)return;
  const id=Math.max(0,pairs.findIndex(r=>r.id===location.hash.split('/')[1]));
  if(!request||selected!==id)selectPair(id);
};
window.addEventListener('hashchange',pairVisible);
new MutationObserver(pairVisible).observe(one('#pair'),{attributes:true,attributeFilter:['hidden']});
pairVisible();
