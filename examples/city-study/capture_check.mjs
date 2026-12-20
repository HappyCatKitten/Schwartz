import { readFileSync, writeFileSync, mkdirSync, existsSync } from 'node:fs'
import { join } from 'node:path'
import {pathToFileURL} from 'node:url'
const {D,SCHWARTZ_PLAYWRIGHT,CHROME_BIN,CP}=process.env
const {chromium}=await import(pathToFileURL(SCHWARTZ_PLAYWRIGHT))
const {gpuFlags}=await import(pathToFileURL(join(CP,'runner/play.mjs')))
const b=await chromium.launch({executablePath:CHROME_BIN,headless:false,chromiumSandbox:true,args:[...gpuFlags,'--window-size=1990,1210']})
try{
for(const key of process.argv.slice(2)){
  const base=join(D,'cooked',key)
  const out=join(D,'shots',key)
  const spec=JSON.parse(readFileSync(join(D,'prepared',key+'.json')))
  mkdirSync(out,{recursive:true})
  const [width,height]=spec.size
  const p=await b.newPage({viewport:{width,height},deviceScaleFactor:1})
  const errs=[]
  p.on('console',m=>{if(['warning','error'].includes(m.type())){console.log(m.type(),m.text().slice(0,200));if(m.type()==='error')errs.push(m.text().slice(0,320))}})
  p.on('pageerror',e=>{console.log('Page error',String(e).slice(0,250));errs.push(String(e))})
  await p.route('**/*',r=>{
    const url=new URL(r.request().url()), name=url.pathname.slice(1)
    if(url.origin!=='http://127.0.0.1')return r.abort()
    if(!name)return r.fulfill({body:'<!doctype html><meta charset="utf-8"><style>*{margin:0}canvas{display:block;width:100vw;height:100vh}</style><canvas></canvas>',contentType:'text/html'})
    if(name==='favicon.ico')return r.fulfill({status:204})
    if(/^(?:game\.mjs|pack\.json|layer-\d+-[abc]\.webp)$/.test(name))return r.fulfill({path:join(base,name),contentType:name.endsWith('mjs')?'text/javascript':name.endsWith('json')?'application/json':'image/webp'})
    return r.abort()
  })
  await p.goto('http://127.0.0.1/')
  const init=await p.evaluate(async ({width,height,backend})=>{
    const t=performance.now()
    const {createEngine,modules}=await import('/game.mjs')
    const canvas=document.querySelector('canvas')
    canvas.width=width;canvas.height=height
    const engine=await createEngine(canvas,0,{backend})
    const pack=await (await fetch('/pack.json')).json()
    const data={}
    for(const layer of pack.layers)for(const path of Object.values(layer)){
      data[path]=new Uint8Array(await (await fetch('/'+path)).arrayBuffer())
    }
    await engine.mountSurfaces(pack,k=>data[k])
    engine.setRenderScale(100);engine.quality=2;engine.taa=false;engine.debug=1
    window.e=engine
    window.home=e.camera.slice()
    const a=await navigator.gpu?.requestAdapter()
    return {backend:engine.backend,modules,cam:e.camera,elapsed:performance.now()-t,width:canvas.width,height:canvas.height,
      adapter:a?[a.info.vendor,a.info.architecture,a.info.isFallbackAdapter]:null,reason:engine.fallbackReason}
  },{width,height,backend:process.env.API||'webgpu'})
  console.log(key,JSON.stringify(init))
  const outputs={}
  for(const [name,mode,s] of [['color',1,0],['normals',2,0],['relight',0,0],['shift',1,width>1200?18:1.75],['depth',5,0]]){
   const rec=await p.evaluate(async ({mode,shift})=>{
     const start=performance.now()
     e.camera=home.slice()
     const yaw=home[3]
     e.camera[0]+=Math.cos(yaw)*shift
     e.camera[2]+=Math.sin(yaw)*shift
     e.debug=mode;e.reset=true
     for(let i=0;i<3;i++){await new Promise(f=>requestAnimationFrame(f));e.draw(1/60)}
     if(e.backend==='webgpu')await e.device.gpu.queue.onSubmittedWorkDone()
     return {elapsed:performance.now()-start,triangles:e.stats[4],visible:e.stats[2],draws:e.stats[0],backend:e.backend,camera:e.camera.slice(),mode}
   },{mode,shift:s})
   await p.waitForTimeout(120)
   const png=await p.screenshot({path:join(out,name+'.png'),timeout:22000})
   outputs[name]={...rec,bytes:png.length}
   console.log(key,name,rec.triangles,rec.draws,png.length)
  }
  writeFileSync(join(out,'run.json'),JSON.stringify({init,outputs,errs},null,2))
  const meta=await p.evaluate(async()=>{
    const device=e.device.gpu
    if(e.backend!=='webgpu')throw Error('The depth probe requires WebGPU.')
    e.debug=1;e.reset=true;e.draw(1/60)
    await device.queue.onSubmittedWorkDone()
    const {width:w,height:h,depth}=e.device.targets[6],size=4*w*h
    const copy=device.createBuffer({label:'depth readback',size,usage:GPUBufferUsage.MAP_READ|GPUBufferUsage.COPY_DST})
    const dest=device.createBuffer({label:'depth snapshot',size,usage:GPUBufferUsage.STORAGE|GPUBufferUsage.COPY_SRC})
    const shader=device.createShaderModule({label:'Inspect unmodified G-buffer after drawing',code:
    '@group(0) @binding(0) var z: texture_depth_2d;\n'+
    '@group(0) @binding(1) var<storage,read_write> depths: array<f32>;\n'+
    '@compute @workgroup_size(8,8,1) fn read_z(@builtin(global_invocation_id) id: vec3u){\n'+
    '  let wh=textureDimensions(z);\n'+
    '  if(all(id.xy<wh)){depths[id.y*wh.x+id.x]=textureLoad(z, vec2i(id.xy),0);}\n'+
    '}'})
    const kernel=await device.createComputePipelineAsync({layout:'auto',compute:{module:shader,entryPoint:'read_z'}})
    const group=device.createBindGroup({layout:kernel.getBindGroupLayout(0),entries:[
      {binding:0,resource:depth},{binding:1,resource:{buffer:dest}}
    ]})
    const cmd=device.createCommandEncoder()
    const comp=cmd.beginComputePass()
    comp.setPipeline(kernel)
    comp.setBindGroup(0,group)
    comp.dispatchWorkgroups(Math.ceil(w/8),Math.ceil(h/8),1)
    comp.end()
    cmd.copyBufferToBuffer(dest,0,copy,0,size)
    device.queue.submit([cmd.finish()])
    await copy.mapAsync(GPUMapMode.READ)
    window.raw=new Uint8Array(copy.getMappedRange().slice(0))
    copy.unmap();copy.destroy();dest.destroy()
    return {w,h,size,device:e.device.name,camera:e.camera.slice(),triangles:e.stats[4],near:.115,far:4150}
  })
  if(meta.w!==width||meta.h!==height)throw Error('Unexpected G-buffer size')
  const body=[]
  for(let offset=0;offset<meta.size;offset+=1048576){
    const piece=await p.evaluate(start=>{
        const stop=Math.min(raw.length,start+1048576)
        const block=raw.subarray(start,stop)
        if(block.toBase64)return block.toBase64()
        let value=''
        for(let i=0;i<block.length;i+=0x4000)value+=String.fromCharCode(...block.subarray(i,i+0x4000))
        return btoa(value)
    },offset)
    body.push(Buffer.from(piece,'base64'))
  }
  writeFileSync(join(out,'z.f32'),Buffer.concat(body))
  if(errs.length)throw Error(errs.join(' • ').slice(0,400))
  writeFileSync(join(out,'z.json'),JSON.stringify(meta,null,2))
  console.log('Depth readback',key,meta.triangles,meta.w,meta.h,meta.size)
  const timing=await p.evaluate(async()=>{
    const queue=e.device.gpu.queue
    const warmup=10,batch=4,count=21
    const groups={}
    for(const mode of [1,0]){
      e.debug=mode;e.reset=true
      for(let j=0;j<warmup;j++){
        e.draw(1/60)
        await queue.onSubmittedWorkDone()
      }
      const series=[]
      for(let i=0;i<count;i++){
        const start=performance.now()
        let cpu=0
        for(let k=0;k<batch;k++){
          e.draw(1/60)
          cpu+=e.cpuMs
        }
        await queue.onSubmittedWorkDone()
        const end=performance.now()
        series.push({ms:(end-start)/batch,wasm_ms:cpu/batch})
      }
      const times=series.map(x=>x.ms).sort((a,b)=>a-b)
      groups[mode===1?'captured':'lit']={debug:mode,draws:e.stats[0],triangles:e.stats[4],samples:series,
        median_ms:times[Math.floor(count*.5)],p90_ms:times[Math.ceil(count*.9)-1],
        mean_ms:times.reduce((a,b)=>a+b)/count}
    }
    return {warmup,batch,count,groups,device:e.device.name,backend:e.backend,width:e.canvas.width,height:e.canvas.height}
  })
  if(errs.length)throw Error(errs.join(' • ').slice(0,400))
  console.log('Timing',key,timing.groups.captured.median_ms,timing.groups.lit.median_ms)
  writeFileSync(join(out,'timing.json'),JSON.stringify(timing,null,2))
  await p.evaluate(()=>e.dispose())
  await p.close()
}
}finally{await b.close()}
