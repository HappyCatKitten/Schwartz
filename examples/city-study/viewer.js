// Colour the renderer's depth attachment for inspection. The standard
// diagnostic saturates at the distances used by the aerial cameras.
// Both backends map the same optical-axis distances and use identical stops.
function makeDepthPlot(engine){
 const [near,far]=studyCamera.range
 const definition=(n)=>Number(n).toFixed(4)
 const edge0=definition(near),edge1=definition(far)
 const shader=`
 fn grade(d: f32) -> vec4f {
    if (d>=0.9999999) {return vec4f(0.20,0.20,0.20,1.);}
    let metres=0.115*4150.0/(4150.0 - d*(4150.0-0.115));
    let t=clamp(log(metres/${edge0})/log(${edge1}/${edge0}),0.,1.);
    let wall=mix(vec3f(1.,.814,.538),vec3f(.99,.382,.231),smoothstep(.0,.32,t));
    let middle=mix(wall,vec3f(.423,.316,.60),smoothstep(.25,.68,t));
    let distant=mix(middle,vec3f(.04,.081,.19),smoothstep(.58,1.,t));
    return vec4f(distant,1.);
 }`
 const dev=engine.device
 if(engine.backend==='webgpu'){
   const gpu=dev.gpu
   const m=gpu.createShaderModule({label:'Schwartz calibrated depth scale',code:shader+`
    @group(0) @binding(0) var zImage: texture_depth_2d;
    @vertex fn vs(@builtin(vertex_index) n:u32)-> @builtin(position) vec4f{
      let i=vec2f(f32((n<<1u)&2u),f32(n&2u));
      return vec4f(i*2.-vec2f(1.),0.,1.);
    }
    @fragment fn fs(@builtin(position) p:vec4f) -> @location(0) vec4f{
      return grade(textureLoad(zImage,vec2i(p.xy),0));
    }`})
   const pass=gpu.createRenderPipeline({label:'Depth legend',layout:'auto',vertex:{module:m,entryPoint:'vs'},fragment:{module:m,entryPoint:'fs',targets:[{format:dev.format}]}})
   return ()=>{
     const group=gpu.createBindGroup({layout:pass.getBindGroupLayout(0),entries:[{binding:0,resource:dev.targets[6].depth}]})
     const enc=gpu.createCommandEncoder()
     const draw=enc.beginRenderPass({colorAttachments:[{view:dev.context.getCurrentTexture().createView(),loadOp:'clear',storeOp:'store',clearValue:[0,0,0,1]}]})
     draw.setPipeline(pass);draw.setBindGroup(0,group);draw.draw(3);draw.end()
     gpu.queue.submit([enc.finish()])
   }
 }
 const gl=dev.gl
 const create=(type,code)=>{
   const m=gl.createShader(type)
   gl.shaderSource(m,code)
   gl.compileShader(m)
   if(!gl.getShaderParameter(m,gl.COMPILE_STATUS))throw Error(gl.getShaderInfoLog(m))
   return m
 }
 const vs=create(gl.VERTEX_SHADER,`#version 300 es
 void main(){
   vec2 xy=vec2((gl_VertexID<<1)&2,gl_VertexID&2);
   gl_Position=vec4(xy*2.-1.,0.,1.);
 }`)
 const fs=create(gl.FRAGMENT_SHADER,`#version 300 es
 precision highp float;
 uniform highp sampler2D zImage;
 out vec4 colour;
 `+shader.replace("fn grade(d: f32) -> vec4f","vec4 grade(float d)").replaceAll("vec4f","vec4").replaceAll("vec3f","vec3").replace("let metres","float metres").replace("let t=","float t=").replaceAll("let ","vec3 ")+`
 void main(){colour=grade(texelFetch(zImage,ivec2(gl_FragCoord.xy),0).r);}`)
 const p=gl.createProgram()
 gl.attachShader(p,vs);gl.attachShader(p,fs);gl.linkProgram(p)
 gl.deleteShader(vs);gl.deleteShader(fs)
 if(!gl.getProgramParameter(p,gl.LINK_STATUS))throw Error(gl.getProgramInfoLog(p))
 const unit=gl.getUniformLocation(p,'zImage')
 return ()=>{
    const last=gl.getParameter(gl.CURRENT_PROGRAM),active=gl.getParameter(gl.ACTIVE_TEXTURE)
    gl.activeTexture(gl.TEXTURE0)
    const previous=gl.getParameter(gl.TEXTURE_BINDING_2D)
    gl.useProgram(p);gl.uniform1i(unit,0)
    gl.bindTexture(gl.TEXTURE_2D,dev.textures[9])
    gl.drawArrays(gl.TRIANGLES,0,3)
    gl.bindTexture(gl.TEXTURE_2D,previous);gl.activeTexture(active)
    gl.useProgram(last)
 }
}

const get=sel=>document.querySelector(sel)
const screen=get('#screen'),canvas=get('canvas'),offset=get('#pan'),sun=get('#sun')
const modes=Array.from(document.querySelectorAll('[data-index]'))
const [w,h]=studyCamera.size, street=w===h, extent=street?1.8:38, extentY=street ? .6:15
const selector=new URLSearchParams(location.search).get('backend')
const backend=['webgpu','webgl2'].includes(selector)?selector:'auto'
const engine=await createEngine(canvas,0,{backend})
get('#loadText').textContent='Loading '+pack.layers.length+' measured surfaces…'
function bytes(k){
 const src=images[k]
 if(!src)throw new Error('Surface input missing')
 if(Uint8Array.fromBase64)return Uint8Array.fromBase64(src)
 const raw=atob(src),out=new Uint8Array(raw.length)
 for(let i=0;i<raw.length;i++)out[i]=raw.charCodeAt(i)
 return out
}
await engine.mountSurfaces(pack,bytes)
canvas.width=w;canvas.height=h
engine.setRenderScale(100);engine.quality=2;engine.taa=false;engine.debug=1
const home=engine.camera.slice()
const vertical=studyCamera.up, horizontal=studyCamera.right
const initialSun=engine.settings[2]
const forward=studyCamera.target.map(v=>v/10)
const maxForward=street?2.5:50
let travel=0,yaw=0,pitch=0,paintDepth
const note='Drag to move. Right-drag to look. Use WASD to move in 3D and R to reset. Grey gaps mark unseen surfaces.'
get('#hint').textContent=note
const clamp=(v,lo,hi)=>Math.max(lo,Math.min(v,hi))
const moveStep=street ? .1:2
const units=x=>Math.abs(x)<.005?'0 m':(x>0?'+':'−')+Math.abs(x).toFixed(street?2:1)+' m'
let x=0,y=0,z=1,pending=false,drag=null,stopped=false
function render(){
  pending=false
  if(stopped)return
  const p=home.slice()
  for(let i=0;i<3;i++)p[i]+=horizontal[i]*x+vertical[i]*y+forward[i]*travel
  p[3]+=yaw
  p[4]+=pitch
  p[5]=2*Math.atan(Math.tan(home[5]*Math.PI/360)/z)*180/Math.PI
  engine.camera=p
  engine.reset=true
  engine.draw(1/60)
  if(engine.debug===5){
    paintDepth??=makeDepthPlot(engine)
    paintDepth()
  }
  get('#triangles').textContent=engine.stats[4].toLocaleString('en-US')+' triangles'
  get('#delta').textContent=units(x)
  get('#scale').textContent=z.toFixed(1)+'×'
  get('#pose').textContent=(!x&&!y&&!travel&&!yaw&&!pitch&&z===1)?'Test camera':(street?Math.hypot(x,y,travel).toFixed(2):Math.hypot(x,y,travel).toFixed(1))+' m offset · '+p[5].toFixed(1)+'°'
  get('#minus').disabled=z<=1
  get('#plus').disabled=z>=3
  offset.value=Math.round(x/extent*100)
  offset.setAttribute('aria-valuetext',units(x))
  canvas.dataset.pose=JSON.stringify(p)
  canvas.dataset.triangles=engine.stats[4]
  canvas.dataset.mode=engine.debug
  canvas.dataset.backend=engine.backend
}
function request(){
 if(pending||stopped)return
 pending=true
 requestAnimationFrame(render)
}
function step(dx=0,dy=0,dz=0){
 x=clamp(x+dx,-extent,extent)
 y=clamp(y+dy,-extentY,extentY)
 z=clamp(Math.round((z+dz)*10)/10,1,3)
 request()
}
function adjustLight(){
 engine.settings[2]=+sun.value
 engine.updateSettings()
 get('#angle').textContent=sun.value+'°'
 request()
}
function reset(){
 x=0;y=0;z=1;travel=0;yaw=0;pitch=0
 sun.value=initialSun
 adjustLight()
}
function mode(btn){
 engine.debug=+btn.dataset.index
 for(const button of modes)button.setAttribute('aria-pressed',String(btn===button))
 get('.sun').hidden=engine.debug!==0
 const notes={
   1:note,
   2:'Colours show the direction each surface faces. Thin objects and depth boundaries can break up.',
   5:'Camera depth runs from warm yellow ('+studyCamera.range[0]+' m) to dark blue ('+studyCamera.range[1]+' m). Grey marks missing geometry.',
   0:'Experimental lighting adds Schwartz sunlight over captured colour. The original lighting remains in the textures.'
 }
 get('#hint').textContent=notes[engine.debug]
 request()
}
const full=get('.full')
async function fullscreen(){
 if(!document.fullscreenEnabled)return
 try{
  if(document.fullscreenElement)await document.exitFullscreen()
  else await screen.requestFullscreen()
 }catch{get('#hint').textContent='This browser did not allow full screen.'}
}
full.hidden=!document.fullscreenEnabled
full.onclick=fullscreen
document.onfullscreenchange=()=>{
 full.title=full.ariaLabel=document.fullscreenElement?'Exit full screen (F)':'Full screen (F)'
 request()
}
get('#api').textContent=engine.backend==='webgpu'?'WebGPU':'WebGL 2'
sun.value=initialSun
for(const button of modes)button.onclick=()=>mode(button)
offset.oninput=()=>{x=extent*Number(offset.value)/100;request()}
sun.oninput=adjustLight
get('#minus').onclick=()=>step(0,0,-.2)
get('#plus').onclick=()=>step(0,0,.2)
get('#reset').onclick=reset
canvas.addEventListener('pointerdown',e=>{
 if((e.button!==0&&e.button!==2)||drag)return
 canvas.setPointerCapture(e.pointerId)
 drag={x,y,yaw,pitch,look:e.button===2||e.shiftKey,mx:e.clientX,my:e.clientY,id:e.pointerId}
})
canvas.addEventListener('pointermove',e=>{
 if(!drag||drag.id!==e.pointerId)return
 if(drag.look){
    const limit=street ? .27:.115
    yaw=clamp(drag.yaw+(e.clientX-drag.mx)/canvas.clientWidth*limit*2/z,-limit,limit)
    pitch=clamp(drag.pitch+(drag.my-e.clientY)/canvas.clientHeight*limit*1.6/z,-.7*limit,.7*limit)
    request();return
 }
 x=clamp(drag.x+(drag.mx-e.clientX)/canvas.clientWidth*extent*2/z,-extent,extent)
 y=clamp(drag.y+(e.clientY-drag.my)/canvas.clientHeight*extentY*2/z,-extentY,extentY)
 request()
})
canvas.addEventListener('contextmenu',e=>e.preventDefault())
canvas.addEventListener('lostpointercapture',()=>{drag=null})
canvas.addEventListener('wheel',e=>{
 if(e.ctrlKey||e.metaKey||!e.deltaY)return
 if((z<=1&&e.deltaY>0)||(z>=3&&e.deltaY<0))return
 e.preventDefault()
 step(0,0,e.deltaY>0?-.1:.1)
},{passive:false})
document.addEventListener('keydown',e=>{
 if(e.ctrlKey||e.metaKey||e.altKey||e.target instanceof HTMLInputElement)return
 const k=e.key.toLowerCase(), speed=moveStep*(e.shiftKey?2:1)
 if(k==='r')reset()
 else if(k==='f'&&!e.repeat)fullscreen()
 else if(k==='arrowleft'||k==='a')step(-speed)
 else if(k==='arrowright'||k==='d')step(speed)
 else if(k==='arrowup'||k==='e')step(0,speed/2)
 else if(k==='arrowdown'||k==='q')step(0,-speed/2)
 else if(k==='w'||k==='s'){travel=clamp(travel+(k==='w'?1:-1)*speed,-maxForward,maxForward);request()}
 else if(k==='='||k==='+')step(0,0,.2)
 else if(k==='-')step(0,0,-.2)
 else if(/^[1-4]$/.test(k))mode(modes[+k-1])
 else return
 e.preventDefault()
})
document.addEventListener('visibilitychange',()=>{if(!document.hidden)request()})
window.addEventListener('resize',request)
window.addEventListener('pagehide',e=>{if(!e.persisted){stopped=true;engine.dispose()}})
window.addEventListener('pageshow',request)
canvas.addEventListener('webglcontextlost',()=>{get('#hint').textContent='Graphics context lost. Reload the page to try again.'})
if(engine.backend==='webgpu')engine.device.gpu.lost.then(()=>{
 if(!stopped)get('#hint').textContent='Graphics device lost. Reload the page to try again.'
})
render()
if(engine.backend==='webgpu')await engine.device.gpu.queue.onSubmittedWorkDone()
if(engine.stats[4]<=0)throw new Error('No visible triangles.')
document.body.classList.add('ready')
get('#loading').hidden=true
request()
