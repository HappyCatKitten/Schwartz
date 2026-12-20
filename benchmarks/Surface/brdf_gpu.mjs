#!/usr/bin/env node
// Run production GGX functions on two backends. Inputs and scoring live in brdf.py.
import {execFileSync, spawnSync} from "node:child_process";
import {existsSync, mkdirSync, readFileSync, writeFileSync} from "node:fs";
import {join, resolve} from "node:path";
import {fileURLToPath, pathToFileURL} from "node:url";
import {parseArgs} from "node:util";

const {values: opts} = parseArgs({options: {
    root:{type:"string"},out:{type:"string"},baseline:{type:"boolean"},hardware:{type:"boolean"},
    "shaders-only":{type:"boolean"} }});
if (!opts.out) throw Error("Supply --out with a new directory");
const root = opts.root ? resolve(opts.root) : fileURLToPath(new URL("../../", import.meta.url));
const out = resolve(opts.out);
if (existsSync(out)) throw Error("Use a new --out directory");
mkdirSync(out,{recursive:true});
const {SCHWARTZ_PLAYWRIGHT, CHROME_BIN, PYTHON="python3"}=process.env;
const read = file=>readFileSync(join(root,file),"utf8");
const ref = fileURLToPath(new URL("brdf.py", import.meta.url));
const rows = JSON.parse(execFileSync(PYTHON,[ref],{encoding:"utf8",maxBuffer:4<<20}));

function cut(src,a,b) {
    const i=src.indexOf(a), j=src.indexOf(b,i);
    if(i<0||j<=i) throw Error("Cannot locate shader block "+a+" .. "+b);
    return src.slice(i,j).trim();
}
function line(src,key){
    const value=src.split("\n").find(s=>s.trim().startsWith(key));
    if(!value)throw Error("Missing "+key);
    return value;
}
const env=read("shaders/environment.glsl"), gl=read("shaders/lighting.frag");
const frame=read("shaders/frame.glsl"), gpu=read("web/gpu/lighting.wgsl");
const legacy=!env.includes("ggxDirectional(");
if (legacy !== !gpu.includes("ggxDirectional(") || legacy !== !!opts.baseline)
    throw Error("Both shader versions must match the requested baseline mode");
const glEnv=cut(env,legacy?"struct GGXEnergy":"vec2 ggxDirectional","float glossyOcclusion");
// The uncoated furnace uses the same branch as a build without material_layers.
// Extracted direct-light blocks contain a single non-nested feature switch.
function uncoated(source){
    return source.replace(/\/\/ @if material_layers\n[\s\S]*?\/\/ @else\n([\s\S]*?)\/\/ @end/g,"$1");
}
const glDirect=uncoated(cut(gl,"vec3 direct(","// @if canopy"));
const glMip=cut(read("web/surfaces.js"),"float variance=max(","result=vec4(");
const wgEnv=cut(gpu,legacy?"struct GGXEnergy":"fn ggxDirectional","fn glossyOcclusion");
const wgDirect=uncoated(cut(gpu,"struct Surface","// @if rect_lights"));
const wgMip=cut(read("web/gpu/surface_mips.wgsl"),"let variance =","return vec4f(0.5");
const vs=`#version 300 es
layout(location=0) in vec4 params;
layout(location=1) in vec4 base;
layout(location=2) in vec4 moment;
flat out vec4 a;
flat out vec4 b;
flat out float spread;
uniform vec2 size;
void main(){
    a=params;
    b=base;
    spread=moment.x;
    vec2 p=vec2(gl_VertexID%int(size.x),gl_VertexID/int(size.x));
    gl_Position=vec4(2.*((p+.5)/size)-1.,0.,1.);
    gl_PointSize=1.;
}`;
const fs=`#version 300 es
precision highp float;
precision highp int;
flat in vec4 a;
flat in vec4 b;
flat in float spread;
layout(location=0) out vec4 sunlight;
layout(location=1) out vec4 sky;
${["const float PI","float sq(","float sat(","float pow5(","vec3 unit("].map(s=>line(frame,s)).join("\n")}
${glEnv}
${glDirect}
void main(){
    float rough=a.x,metal=a.y,nv=a.z,nl=a.w;
    vec3 n=vec3(0.,0.,1.),view=vec3(sqrt(max(0.,1.-nv*nv)),0.,nv);
    float radius=sqrt(max(0.,1.-nl*nl));
    vec3 l=vec3(radius*b.w,radius*sqrt(max(0.,1.-b.w*b.w)),nl);
    vec3 base=b.xyz;
    ${line(gl,"vec3 f0=mix(")}
    ${line(gl,"GGXEnergy energy=")}
    ${line(gl,"vec3 diffuse=base")}
    ${line(gl,"float a2=sq(sq(")}
    vec3 lit=direct(n,view,l,diffuse,f0,${legacy?"energy.gain":"energy"},a2,nv,false);
    vec3 normal=vec3(0.,0.,sqrt(1.-spread));
    float width2=sq(sq(rough));
    ${glMip}
    sunlight=vec4(lit,r);
    sky=vec4(energy.spec,diffuse.r);
}`;
const wgsl=`${["const PI","fn square(","fn fifthPower("].map(s=>line(gpu,s)).join("\n")}
${cut(read("web/gpu/frame.wgsl"),"fn safeUnit(","fn nonzeroSign(")}
${wgEnv}
${wgDirect}
@group(0) @binding(0) var<storage,read> params: array<vec4f>;
@group(0) @binding(1) var<storage,read_write> samples: array<vec4f>;
@compute @workgroup_size(64)
fn probe(@builtin(global_invocation_id) id: vec3u) {
    let i=id.x;
    if 2u*i>=arrayLength(&samples) { return; }
    let a=params[3u*i];
    let b=params[3u*i+1u];
    let spread=params[3u*i+2u].x;
    let roughness=a.x;
    let metal=a.y;
    let nv=a.z;
    let nl=a.w;
    let n=vec3f(0,0,1);
    let view=vec3f(sqrt(max(0.0,1.0-nv*nv)),0,nv);
    let radius=sqrt(max(0.0,1.0-nl*nl));
    let l=vec3f(radius*b.w,radius*sqrt(max(0.0,1.0-b.w*b.w)),nl);
    let color=b.xyz;
    ${line(gpu,"let f0 = mix(")}
    ${line(gpu,"let energy = ggxEnergy")}
    ${line(gpu,"let diffuse = color *")}
    let m=Surface(n,view,diffuse,f0,energy,square(square(max(0.08,roughness))),nv,false);
    let lit=directLight(m,l);
    let normal=vec3f(0,0,sqrt(1.0-spread));
    let width2=square(square(roughness));
    ${wgMip}
    samples[2u*i] = vec4f(lit,r);
    samples[2u*i+1u] = vec4f(energy.spec,diffuse.r);
}`;
for(const [file,text] of Object.entries({"probe.vert":vs,"probe.frag":fs,"probe.wgsl":wgsl}))
    writeFileSync(join(out,file),text+"\n");
if(opts["shaders-only"])process.exit(0);

async function render({vs,fs,wgsl,rows}){
    const fail=msg=>{throw Error(msg);};
    const bytes=arr=>{
        const src=new Uint8Array(arr.buffer,arr.byteOffset,arr.byteLength);
        let value="";
        for(let i=0;i<src.length;i+=65536)value+=String.fromCharCode(...src.subarray(i,i+65536));
        return btoa(value);
    };
    // Trace an orthographic sphere in each swatch. All illumination comes from
    // the same shader functions used by the floating-point calibration rows.
    const steps=[.08,.14,.23,.33,.45,.6,.78,1], metals=[0,.25,.5,.75,1];
    const tile=128, w=steps.length*tile, h=metals.length*tile, width=512;
    const count=rows.length+w*h;
    const height=Math.ceil(count/width);
    const input=new Float32Array(count*12);
    rows.forEach((v,i)=>input.set(v,i*12));
    const key=[-.55,.58,Math.sqrt(1-.55*.55-.58*.58)];
    for(let i=0;i<w*h;i++){
        const x=i%w,y=Math.floor(i/w),px=(x%tile+.5-tile*.5)/55,py=(tile*.5-y%tile-.5)/55;
        const z=1-px*px-py*py;
        const offset=(rows.length+i)*12;
        if(z<=0){input.set([1,0,1,1],offset);continue;}
        const nv=Math.sqrt(z);
        const nl=Math.max(0,px*key[0]+py*key[1]+nv*key[2]);
        const cos=(key[2]-nv*nl)/Math.sqrt(Math.max(1e-14,(1-z)*(1-nl*nl)));
        input.set([steps[Math.floor(x/tile)],metals[Math.floor(y/tile)],Math.max(.023,nv),nl,
                   .946,.573,.221,Math.max(-1,Math.min(1,cos))],offset);
    }
    function result(name,data) {
        const c=document.createElement("canvas");
        c.width=w+92;c.height=h+86;
        const ctx=c.getContext("2d");
        ctx.fillStyle="#10151c";ctx.fillRect(0,0,c.width,c.height);
        ctx.font="500 17px sans-serif";ctx.fillStyle="#c1ccdc";
        ctx.fillText("GGX    /    Perceptual roughness",22,29);
        ctx.fillStyle="#889ab1";ctx.font="14px sans-serif";
        ctx.fillText("White light     ·     0.35 sky radiance     ·     2.8 directional irradiance",620,28);
        ctx.fillText("Metal",22,64);
        ctx.font="15px monospace";ctx.textAlign="center";ctx.fillStyle="#c1ccdc";
        for(let i=0;i<steps.length;i++)ctx.fillText(steps[i].toFixed(2),80+tile*(i+.5),64);
        for(let j=0;j<metals.length;j++)ctx.fillText(metals[j].toFixed(2),40,80+tile*(j+.5));
        const img=ctx.getImageData(80,76,w,h);
        let peak=0;
        for(let i=0;i<w*h;i++){
            const t=rows.length+i;
            if(input[t*12+4]===0)continue;
            for(let channel=0;channel<3;channel++){
                const spec=data[8*t+4+channel],diffuse=input[t*12+4+channel]*(1-input[t*12+1])*(1-spec);
                const hdr=.35*(spec+diffuse)+2.8*data[8*t+channel];
                if(!Number.isFinite(hdr)||hdr< -1e-5)fail("Invalid sample in "+name);
                peak=Math.max(peak,hdr);
                // One fixed Reinhard curve and sRGB transfer. No auto-exposure.
                const value=Math.max(0,hdr)/(1+Math.max(0,hdr));
                img.data[i*4+channel]=255*(value<=.0031308?12.92*value:1.055*value**(1/2.4)-.055);
            }
        }
        ctx.putImageData(img,80,76);
        return {name,peak,values:bytes(data.subarray(0,8*rows.length)),chart:c.toDataURL().split(",")[1]};
    }
    function webgl(){
        const gl=document.createElement("canvas").getContext("webgl2");
        if(!gl?.getExtension("EXT_color_buffer_float"))fail("Need WebGL2 RGBA32F attachments");
        const debug=gl.getExtension("WEBGL_debug_renderer_info");
        const renderer=gl.getParameter(debug?.UNMASKED_RENDERER_WEBGL??gl.RENDERER);
        gl.bindFramebuffer(gl.FRAMEBUFFER,gl.createFramebuffer());
        const program=gl.createProgram();
        for(const [type,src] of [[gl.VERTEX_SHADER,vs],[gl.FRAGMENT_SHADER,fs]]){
            const shader=gl.createShader(type);
            gl.shaderSource(shader,src);gl.compileShader(shader);
            if(!gl.getShaderParameter(shader,gl.COMPILE_STATUS))fail(gl.getShaderInfoLog(shader));
            gl.attachShader(program,shader);
        }
        gl.linkProgram(program);
        if(!gl.getProgramParameter(program,gl.LINK_STATUS))fail(gl.getProgramInfoLog(program));
        gl.useProgram(program);
        gl.uniform2f(gl.getUniformLocation(program,"size"),width,height);
        gl.bindBuffer(gl.ARRAY_BUFFER,gl.createBuffer());
        gl.bufferData(gl.ARRAY_BUFFER,input,gl.STATIC_DRAW);
        for(let j=0;j<3;j++){
            gl.vertexAttribPointer(j,4,gl.FLOAT,false,48,j*16);gl.enableVertexAttribArray(j);
        }
        const targets=[gl.COLOR_ATTACHMENT0,gl.COLOR_ATTACHMENT1];
        for(const slot of targets){
            const texture=gl.createTexture();
            gl.bindTexture(gl.TEXTURE_2D,texture);
            gl.texStorage2D(gl.TEXTURE_2D,1,gl.RGBA32F,width,height);
            gl.framebufferTexture2D(gl.FRAMEBUFFER,slot,gl.TEXTURE_2D,texture,0);
        }
        gl.drawBuffers(targets);
        if(gl.checkFramebufferStatus(gl.FRAMEBUFFER)!==gl.FRAMEBUFFER_COMPLETE)fail("MRT unavailable");
        gl.viewport(0,0,width,height);
        gl.drawArrays(gl.POINTS,0,count);
        const plane=new Float32Array(width*height*4), data=new Float32Array(count*8);
        for(let j=0;j<2;j++){
            gl.readBuffer(targets[j]);gl.readPixels(0,0,width,height,gl.RGBA,gl.FLOAT,plane);
            for(let i=0;i<count;i++)for(let k=0;k<4;k++)data[i*8+4*j+k]=plane[i*4+k];
        }
        if(gl.getError()!==gl.NO_ERROR)fail("WebGL probe error");
        return result(renderer,data);
    }
    async function webgpu(){
        const adapter=await navigator.gpu?.requestAdapter({powerPreference:"high-performance"});
        if(!adapter)fail("No WebGPU adapter");
        const hardware=adapter.info;
        const device=await adapter.requestDevice();
        device.pushErrorScope("validation");
        const m=device.createShaderModule({code:wgsl});
        const errors=(await m.getCompilationInfo()).messages.filter(m=>m.type==="error");
        if(errors.length)fail(errors.map(m=>m.lineNum+": "+m.message).join("\n"));
        const pipeline=await device.createComputePipelineAsync({layout:"auto",compute:{module:m,entryPoint:"probe"}});
        const buffer=(size,usage)=>device.createBuffer({size,usage});
        const U=GPUBufferUsage,n=count*32;
        const source=buffer(input.byteLength,U.STORAGE|U.COPY_DST);
        const store=buffer(n,U.STORAGE|U.COPY_SRC),download=buffer(n,U.COPY_DST|U.MAP_READ);
        device.queue.writeBuffer(source,0,input);
        const bindings=device.createBindGroup({layout:pipeline.getBindGroupLayout(0),entries:
            [source,store].map((buffer,binding)=>({binding,resource:{buffer}}))});
        const enc=device.createCommandEncoder();
        const pass=enc.beginComputePass();
        pass.setPipeline(pipeline);pass.setBindGroup(0,bindings);pass.dispatchWorkgroups(Math.ceil(count/64));
        pass.end();enc.copyBufferToBuffer(store,0,download,0,n);
        device.queue.submit([enc.finish()]);
        const problem=await device.popErrorScope();
        if(problem)fail(problem.message);
        await download.mapAsync(GPUMapMode.READ);
        const output=result([hardware.vendor,hardware.architecture,hardware.description].join(" ").trim(),
                            new Float32Array(download.getMappedRange()));
        output.fallback=hardware.isFallbackAdapter;
        device.destroy();
        return output;
    }
    return {webgl:webgl(), webgpu:await webgpu()};
}

const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href : "playwright");
const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
    args:["--ignore-gpu-blocklist","--enable-gpu","--use-angle=vulkan","--disable-vulkan-surface",
          "--enable-features=Vulkan","--enable-unsafe-webgpu",...(opts.hardware ? ["--use-vulkan=native"] :
              ["--use-vulkan=swiftshader","--enable-unsafe-swiftshader","--use-webgpu-adapter=swiftshader"])]});
let adapters;
try {
    const page=await browser.newPage();
    await page.route("http://localhost/**",r=>r.fulfill({contentType:"text/html",body:"<!doctype html>"}));
    await page.goto("http://localhost/");
    const output=await page.evaluate(render,{vs,fs,wgsl,rows});
    adapters={};
    for (const [api,{name,peak,fallback,values,chart}] of Object.entries(output)){
        if(opts.hardware && (!name||fallback||/swiftshader|llvmpipe|software/i.test(name)))
            throw Error("Hardware requested, received "+api+" "+name);
        adapters[api]={name,peak,fallback};
        writeFileSync(join(out,api+".f32"),Buffer.from(values,"base64"));
        writeFileSync(join(out,api+".png"),Buffer.from(chart,"base64"));
    }
} finally { await browser.close(); }
const check=spawnSync(PYTHON,[ref,"--readback",out,...(legacy?["--baseline"]:[])],{encoding:"utf8"});
if(check.stderr)process.stderr.write(check.stderr);
if(!check.stdout)throw check.error??Error("No reference output");
const report=JSON.parse(check.stdout);
const json=JSON.stringify({...report,adapters},null,2)+"\n";
writeFileSync(join(out,"brdf.json"),json);
console.log(json);
if(check.status!==0)process.exitCode=1;
