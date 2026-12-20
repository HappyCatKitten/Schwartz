// Run node tests/reflections_gpu.mjs using the browser environment in
// tests/showcase/README.md. No scene assets or prebuilt SDK required.
import assert from "node:assert/strict";
import {execFileSync} from "node:child_process";
import {resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";

const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT ?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href : "playwright");
const root=fileURLToPath(new URL("../",import.meta.url));
const shader=execFileSync(PYTHON || "python3",["-c",`
from pathlib import Path
from build import specialize
for name in ("frame.glsl", "environment.glsl", "composite.frag"):
    print(specialize(Path("shaders") / name, {"reflections"}))
`],{cwd:root,encoding:"utf8"});

function run(code) {
    const gl=document.createElement("canvas").getContext("webgl2");
    if(!gl?.getExtension("EXT_color_buffer_float"))throw Error("Requires WebGL 2 floating-point targets");
    const program=gl.createProgram();
    function attach(type,source) {
        const shader=gl.createShader(type);
        gl.shaderSource(shader,source);
        gl.compileShader(shader);
        if(!gl.getShaderParameter(shader,gl.COMPILE_STATUS))throw Error(gl.getShaderInfoLog(shader));
        gl.attachShader(program,shader);
    }
    attach(gl.VERTEX_SHADER,`#version 300 es
    out vec2 uv;
    void main(){
        gl_Position=vec4(gl_VertexID==1?3.:-1.,gl_VertexID==2?3.:-1.,0.,1.);
        uv=vec2(.25,.5);
    }`);
    attach(gl.FRAGMENT_SHADER,`#version 300 es
    precision highp float;
    precision highp int;
    precision highp sampler2D;
    #define main compositeMain
    ${code}
    #undef main
    void main(){
        if(uPass.x<.5){
            vec2 axis; float travel;
            vec4 hit=traceReflection(.5,unit(vec3(uPass.y,0.,-1.)),uPass.z,axis,travel);
            fragColor=vec4(hit.xy,travel,hit.w);
        }else{
            vec4 hit=vec4(uPass.y*uSize.z,.5,.75,1.);
            fragColor=reflectionGather(hit,vec2(.896,.444),vec3(0.,0.,-4.),vec3(0,0,1),1.,uPass.z);
        }
    }`);
    gl.linkProgram(program);
    if(!gl.getProgramParameter(program,gl.LINK_STATUS))throw Error(gl.getProgramInfoLog(program));
    gl.useProgram(program);
    const block=gl.getUniformBlockIndex(program,"Globals");
    const bytes=gl.getActiveUniformBlockParameter(program,block,gl.UNIFORM_BLOCK_DATA_SIZE);
    const buffer=gl.createBuffer();
    gl.bindBuffer(gl.UNIFORM_BUFFER,buffer);
    gl.bufferData(gl.UNIFORM_BUFFER,bytes,gl.DYNAMIC_DRAW);
    gl.bindBufferBase(gl.UNIFORM_BUFFER,0,buffer);
    function uniform(name,values) {
        const index=gl.getUniformIndices(program,[name]);
        const [offset]=gl.getActiveUniforms(program,index,gl.UNIFORM_OFFSET);
        gl.bufferSubData(gl.UNIFORM_BUFFER,offset,new Float32Array(values));
    }
    // Perspective with near=1, far=infinity. Hardware depth = 1 - 1/w.
    uniform("uClip",[1,0,0,0,0,1,0,0,0,0,-1,-1,0,0,-2,0]);
    uniform("uWorld",[1,0,0,0,0,1,0,0,0,0,0,-.5,0,0,-1,.5]);
    uniform("uSize",[256,128,1/256,1/128]);
    uniform("uLens",[0,0,.9,0]);
    const output=gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D,output);
    gl.texStorage2D(gl.TEXTURE_2D,1,gl.RGBA32F,1,1);
    gl.bindFramebuffer(gl.FRAMEBUFFER,gl.createFramebuffer());
    gl.framebufferTexture2D(gl.FRAMEBUFFER,gl.COLOR_ATTACHMENT0,gl.TEXTURE_2D,output,0);
    gl.viewport(0,0,1,1);
    const pass=gl.getUniformLocation(program,"uPass");
    const maps=[7,9,11].map((id,unit)=>{
        gl.activeTexture(gl.TEXTURE0+unit);
        gl.bindTexture(gl.TEXTURE_2D,gl.createTexture());
        gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,gl.NEAREST);
        gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MAG_FILTER,gl.NEAREST);
        gl.uniform1i(gl.getUniformLocation(program,"t"+id),unit);
        return new Float32Array(256*128*4);
    });
    function scene(mode) {
        for(let i=0;i<256*128;i++){
            const x=i%256,right=x>=128;
            const back=mode==="back" || mode==="crease" && right;
            const red=mode==="stripe"?x===127:right;
            maps[0].set(back?[1,1,0,0]:[.5,.5,0,0],4*i);
            maps[1][4*i]=mode==="sky" ? 1 : mode==="step" && right ? .1 : .75;
            maps[2].set(red?[8,0,0,1]:[0,0,1,1],4*i);
        }
        maps.forEach((map,unit)=>{
            gl.activeTexture(gl.TEXTURE0+unit);
            gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA32F,256,128,0,gl.RGBA,gl.FLOAT,map);
        });
    }
    function read(mode,y,rough=.35,phase=0) {
        uniform("uOptions",[3,0,0,phase]);
        gl.uniform4f(pass,mode,y,rough,0);
        gl.drawArrays(gl.TRIANGLES,0,3);
        const pixel=new Float32Array(4);
        gl.readPixels(0,0,1,1,gl.RGBA,gl.FLOAT,pixel);
        if(gl.getError()!==gl.NO_ERROR)throw Error("SSR readback failed");
        return [...pixel];
    }
    scene("flat");
    const cycle=Array.from({length:8},(_,phase)=>read(0,1,.35,phase));
    const border=read(0,2.47);
    scene("step");
    const jump=read(0,1),depth=read(1,127.875);
    scene("crease");
    const crease=read(1,127.875);
    scene("stripe");
    const polished=read(1,127.5,.05),rough=read(1,127.5,.45);
    scene("sky");
    const sky=read(0,1);
    scene("back");
    return {cycle,border,jump,depth,crease,polished,rough,sky,back:read(0,1)};
}

const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
    args:["--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
try {
    const result=await (await browser.newPage()).evaluate(run,shader);
    assert.ok(Object.values(result).flat(2).every(Number.isFinite));
    for(const [x,y,t,w] of result.cycle) {
        assert.ok(Math.abs(x-.625)<.001 && Math.abs(y-.5)<.001,"Unexpected projected hit");
        assert.ok(Math.abs(t-Math.sqrt(8))<.01 && w>.99,"Unstable reflection path");
    }
    assert.ok(result.border[3]<.4,"Expected edge fade");
    for(const key of ["jump","back","sky"])assert.equal(result[key][3],0,key+" leaked");
    for(const key of ["depth","crease"]){
        const [red,,blue,confidence]=result[key];
        assert.ok(red<.0001 && blue>.999 && confidence>.2,key+" contaminated the reflection");
    }
    assert.ok(result.polished[0]>7.9 && result.rough[0]<4,"Missing roughness response");
    console.log("SSR projection, edge rejection and footprint checks passed.");
}finally{
    await browser.close();
}
