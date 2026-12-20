// Run node tests/glass_gpu.mjs in the browser environment from
// tests/showcase/README.md. No scene assets or prebuilt SDK required.
import assert from "node:assert/strict";
import {execFileSync} from "node:child_process";
import {fileURLToPath,pathToFileURL} from "node:url";
import {resolve} from "node:path";

const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT ?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href : "playwright");
const code=execFileSync(PYTHON || "python3",["-c",`
from pathlib import Path
from build import specialize
for name in ("frame.glsl", "environment.glsl", "glass.frag"):
    print(specialize(Path("shaders") / name, {"transmission"}))
`],{cwd:fileURLToPath(new URL("../",import.meta.url)),encoding:"utf8"});

function run(shader) {
    const gl=document.createElement("canvas").getContext("webgl2");
    if(!gl?.getExtension("EXT_color_buffer_float"))throw Error("Requires WebGL 2 floating-point targets");
    const program=gl.createProgram();
    function attach(type,source) {
        const part=gl.createShader(type);
        gl.shaderSource(part,source);
        gl.compileShader(part);
        if(!gl.getShaderParameter(part,gl.COMPILE_STATUS))throw Error(gl.getShaderInfoLog(part));
        gl.attachShader(program,part);
    }
    attach(gl.VERTEX_SHADER,`#version 300 es
    uniform vec4 testSurface, testTint, testNormal;
    out vec3 worldPos, geometricNormal;
    flat out vec4 surface, colorId;
    void main(){
        gl_Position=vec4(gl_VertexID==1?3.:-1.,gl_VertexID==2?3.:-1.,0.,1.);
        worldPos=vec3(gl_Position.xy*2.,-2.);
        geometricNormal=testNormal.xyz;
        colorId=testTint;
        surface=testSurface;
    }`);
    attach(gl.FRAGMENT_SHADER,`#version 300 es
    precision highp float;
    precision highp int;
    precision highp sampler2D;
    #define main resolveGlass
    ${shader}
    #undef main
    void main(){
        if(uPass.x==0.){resolveGlass();return;}
        GlassSlab s=glassSlab(vec3(0.,0.,-1.),geometricNormal,colorId.rgb,
                              surface.y,surface.z,surface.w);
        fragColor=uPass.x==1.?vec4(s.transmit,s.path):vec4(s.reflectance,s.inside.x);
    }`);
    gl.linkProgram(program);
    if(!gl.getProgramParameter(program,gl.LINK_STATUS))throw Error(gl.getProgramInfoLog(program));
    gl.useProgram(program);
    const block=gl.getUniformBlockIndex(program,"Globals");
    const buffer=gl.createBuffer();
    gl.bindBuffer(gl.UNIFORM_BUFFER,buffer);
    gl.bufferData(gl.UNIFORM_BUFFER,gl.getActiveUniformBlockParameter(program,block,
        gl.UNIFORM_BLOCK_DATA_SIZE),gl.DYNAMIC_DRAW);
    gl.bindBufferBase(gl.UNIFORM_BUFFER,0,buffer);
    function uniform(name,values) {
        const index=gl.getUniformIndices(program,[name]);
        const [offset]=gl.getActiveUniforms(program,index,gl.UNIFORM_OFFSET);
        gl.bufferSubData(gl.UNIFORM_BUFFER,offset,new Float32Array(values));
    }
    const w=257,h=129,x=w>>1,y=h>>1;
    uniform("uClip",[1,0,0,0,0,1,0,0,0,0,-1,-1,0,0,-2,0]);
    uniform("uWorld",[1,0,0,0,0,1,0,0,0,0,0,-.5,0,0,-1,.5]);
    uniform("uSize",[w,h,1/w,1/h]);
    uniform("uSun",[0,0,1,0]);
    const output=gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D,output);
    gl.texStorage2D(gl.TEXTURE_2D,1,gl.RGBA32F,w,h);
    gl.bindFramebuffer(gl.FRAMEBUFFER,gl.createFramebuffer());
    gl.framebufferTexture2D(gl.FRAMEBUFFER,gl.COLOR_ATTACHMENT0,gl.TEXTURE_2D,output,0);
    gl.viewport(0,0,w,h);
    const depth=new Float32Array(w*h),color=new Float32Array(w*h*4);
    for(const [unit,name] of ["t9","t45"].entries()) {
        gl.activeTexture(gl.TEXTURE0+unit);
        gl.bindTexture(gl.TEXTURE_2D,gl.createTexture());
        gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,gl.NEAREST);
        gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MAG_FILTER,gl.NEAREST);
        gl.uniform1i(gl.getUniformLocation(program,name),unit);
    }
    function scene(mode) {
        for(let i=0;i<w*h;i++) {
            const j=i%w,left=j<x;
            depth[i]=mode==="opaque" || (mode==="edge" && left) ? .25 : .75;
            const distance=mode==="water" || (mode==="layer" && left) ? 1 : 4;
            const rgb=mode==="ramp" ? [(j+.5)/w,0,1] :
                mode==="line" ? [Number(j===x),0,1] : left ? [24,0,0] : [0,0,1];
            color.set([...rgb,Math.log2(1+distance)/13],4*i);
        }
        gl.activeTexture(gl.TEXTURE0);
        gl.texImage2D(gl.TEXTURE_2D,0,gl.R32F,w,h,0,gl.RED,gl.FLOAT,depth);
        gl.activeTexture(gl.TEXTURE1);
        gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA32F,w,h,0,gl.RGBA,gl.FLOAT,color);
    }
    const set=(name,values)=>gl.uniform4fv(gl.getUniformLocation(program,name),values);
    function read({angle=0,rough=0,ior=1.52,thickness=.005508,tint=[1,1,1],opacity=0,
                   probe=0,side=1}={}) {
        const a=angle*Math.PI/180;
        set("testSurface",[rough,opacity,ior,thickness]);
        set("testTint",[...tint,0]);
        set("testNormal",[side*Math.sin(a),0,side*Math.cos(a),0]);
        set("uPass",[probe,0,0,0]);
        gl.clearBufferfv(gl.COLOR,0,new Float32Array([-1,-1,-1,-1]));
        gl.drawArrays(gl.TRIANGLES,0,3);
        const pixel=new Float32Array(4);
        gl.readPixels(x,y,1,1,gl.RGBA,gl.FLOAT,pixel);
        if(gl.getError()!==gl.NO_ERROR)throw Error("Glass readback failed");
        return [...pixel];
    }
    scene("ramp");
    const optics=[];
    for(const angle of [0,35,60,78,88])for(const opacity of [0,.6]){
        const options={angle,opacity,tint:[.103,.27,.318]};
        optics.push({...options,transmit:read({...options,probe:1}),reflect:read({...options,probe:2})});
    }
    const oblique={angle:60,thickness:.4};
    const normal=read(),reverse=read({side:-1}),shift=read(oblique);
    uniform("uAir",[.3,1,.6,0]);
    const fog=read({ior:1});
    uniform("uAir",[0,0,0,0]);
    scene("line");
    const sharp=read(),blur=read({rough:.68});
    scene("edge");
    const edge=read(oblique);
    scene("layer");
    const layer=read(oblique);
    scene("opaque");
    const opaque=read();
    scene("water");
    const water=read();
    scene("ramp");
    uniform("uSun",[0,0,1,1]);
    uniform("uSunColor",[1,1,1,0]);
    const sun=read({rough:.5});
    return {optics,normal,reverse,shift,fog,sharp,blur,edge,layer,opaque,water,sun};
}

const close=(v,target,label)=>assert.ok(Math.abs(v-target)<.0001,label+" "+v+" vs "+target);
const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
    args:["--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
try {
    const r=await (await browser.newPage()).evaluate(run,code);
    const ior=1.52;
    for(const {angle,opacity,tint,transmit,reflect} of r.optics){
        const a=angle*Math.PI/180,b=Math.asin(Math.sin(a)/ior);
        const f=angle===0?((1-ior)/(1+ior))**2:
            .5*((Math.sin(a-b)/Math.sin(a+b))**2+(Math.tan(a-b)/Math.tan(a+b))**2);
        const path=.005508/Math.cos(b);
        close(transmit[3],path,"path");
        close(reflect[3],-Math.sin(a-b),"Snell");
        for(let i=0;i<3;i++){
            const absorption=(1-opacity*(1-tint[i]))**(path/.005);
            const t=absorption*(1-f)**2/(1-(f*absorption)**2);
            close(transmit[i],t,"transmission");
            close(reflect[i],f*(1+absorption*t),"reflection");
            assert.ok(transmit[i]+reflect[i]<=1.00001,"Created energy");
        }
    }
    assert.deepEqual(r.normal,r.reverse,"Winding dependence");
    close(r.normal[3],Math.log2(3)/13,"TAA depth");
    const a=Math.PI/3,b=Math.asin(Math.sin(a)/ior);
    close(r.shift[0]/r.shift[2],.5-.4*Math.sin(a-b)/Math.cos(b)/8,"projected exit");
    close(r.fog[0],.5,"repeated fog");
    close(r.fog[2],1,"clear pane");
    close(r.sun[1],((ior-1)/(ior+1))**2/(4*Math.PI*.5**4),"sun highlight");
    assert.ok(r.sharp[0]>.9 && r.blur[0]<.5,"roughness response");
    for(const key of ["edge","layer"]) {
        close(r[key][0],0,key+" contaminated the glass");
        assert.ok(r[key][2]>.5,"Expected visible background");
    }
    for(const key of ["opaque","water"])assert.equal(r[key][0],-1,key+" should hide the pane");
    console.log("Glass interface, energy, refraction, filtering and depth checks passed.");
}finally{
    await browser.close();
}
