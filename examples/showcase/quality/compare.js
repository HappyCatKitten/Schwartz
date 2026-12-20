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
  all('#views button').forEach((el,k)=>el.setAttribute('aria-pressed',String(k===id)));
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
    if(request===turn)one('#compare-note').textContent='The capture could not load. Select the view again to retry.';
  }
}
for(const [k,row] of pairs.entries()){
  const b=document.createElement('button');b.textContent=row.title;
  b.onclick=()=>selectPair(k);one('#views').append(b);
}
all('#splits button').forEach(el=>el.onclick=()=>divide(+el.dataset.split));
split.addEventListener('input',()=>divide(+split.value));
const pairVisible=()=>{if(!one('#pair').hidden && !request) selectPair(0)};
new MutationObserver(pairVisible).observe(one('#pair'),{attributes:true,attributeFilter:['hidden']});
pairVisible();
