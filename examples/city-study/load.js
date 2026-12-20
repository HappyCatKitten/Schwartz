const root="https://raw.githubusercontent.com/HappyCatKitten/Schwartz/72345a5316e2f6e634693dcdfd9f255569b85205/%%VIEW%%/"
const files=%%LIST%%
const list=Object.keys(files)
let done=0
const total=list.reduce((n,k)=>n+files[k][0],0)
const status=document.querySelector('#loadText')
async function loadFile(name){
 const [length,hash]=files[name]
 const res=await fetch(root+name,{credentials:'omit',referrerPolicy:'no-referrer'})
 if(!res.ok)throw Error('Could not fetch '+name+' from GitHub ('+res.status+').')
 const b=new Uint8Array(await res.arrayBuffer())
 if(length!==b.length)throw Error('Incomplete scene download.')
 if(crypto.subtle){
  const digest=Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256',b)),v=>v.toString(16).padStart(2,'0')).join('')
  if(digest!==hash)throw Error('Scene data failed validation.')
 }
 done+=b.length
 status.textContent='Loading '+(done/1e6).toFixed(1)+' of '+(total/1e6).toFixed(1)+' MB'
 if(name==='level.scw.gz.bin')payload.project.data=b
 else images[name]=b
}
status.textContent='Fetching '+(total/1e6).toFixed(1)+' MB of measured geometry and textures…'
await Promise.all(list.map(loadFile))
status.textContent='Preparing the renderer…'
