// Standalone numerical checks. Run node tests/rect_lights_gpu.mjs with the
// Playwright and Chromium environment described in tests/showcase/README.md.
import assert from "node:assert/strict";
import {execFileSync} from "node:child_process";
import {readFileSync} from "node:fs";
import {resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";

const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT ?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href : "playwright");
const root=new URL("../",import.meta.url);
const frame=execFileSync(PYTHON || "python3",["-c",
    'from build import specialize, Path; print(specialize(Path("shaders/frame.glsl"), {"spotlights","shadows","rect_lights"}))'
],{cwd:fileURLToPath(root),encoding:"utf8"});
const panel=readFileSync(new URL("shaders/rect_lights.glsl",root),"utf8");

const fs=`#version 300 es
precision highp float;
precision highp int;
precision highp sampler2D;
${frame}
${panel}
out vec4 result;
void main(){
    int x=int(gl_FragCoord.x), row=int(gl_FragCoord.y);
    // Compare diffuse to numerical quadrature. Put a mirror reflection
    // inside the long side, outside the short side and below the horizon.
    vec3 n=vec3(0,0,1),p=vec3(0.,0.,x==3?24.:3.);
    vec3 u=vec3(1.5,0,0),v=vec3(0,.12,0);
    if(x==1)p.x=1.;
    if(x==2)p.y=1.;
    if(x==4){p=vec3(1.,0.,-.25);u=vec3(.1,0.,-.6);}
    vec3 front=-unit(cross(u,v));
    PointLight lamp=PointLight(vec4(p,60.),vec4(1.),vec4(front,-1.),vec4(u,0.),vec4(v,0.));
    PanelLobe lobe=panelLobe(n,n,1.,row==0?.11:.58);
    vec3 lit=panelLight(lamp,p,n,lobe,vec3(1,0,0),vec3(0,1,0),1.);
    lamp.cone.xyz=-front;
    float back=panelLight(lamp,p,n,lobe,vec3(1.),vec3(1.),1.).r;

    // One row per shadow tile. Sample the full horizontal or vertical axis.
    vec2 q=vec2(gl_FragCoord.x/256.-.5,0.);
    if(row==2)q=q.yx;
    float z=row==3?4./(1.-.1*8.*q.x):4.;
    n=row==3?unit(vec3(.1,0.,1.)):n;
    vec3 l=vec3(-q*8.,1.)*z;
    vec2 halfSize=vec2(.8,.08);
    lamp=PointLight(vec4(l,10.),vec4(1.),vec4(0.,0.,-1.,-1.),
                    vec4(halfSize.x,0.,0.,float(row+5)),vec4(0.,halfSize.y,0.,0.));
    result=vec4(lit.rg,back,panelShadow(lamp,l,halfSize,n,z));
}`;

function measure(source) {
    const gl=document.createElement("canvas").getContext("webgl2");
    if(!gl?.getExtension("EXT_color_buffer_float"))throw Error("Requires WebGL 2 floating-point targets");
    const program=gl.createProgram();
    function attach(type,code) {
        const shader=gl.createShader(type);
        gl.shaderSource(shader,code);
        gl.compileShader(shader);
        if(!gl.getShaderParameter(shader,gl.COMPILE_STATUS))throw Error(gl.getShaderInfoLog(shader));
        gl.attachShader(program,shader);
    }
    attach(gl.VERTEX_SHADER,`#version 300 es
    void main(){gl_Position=vec4(gl_VertexID==1?3.:-1.,gl_VertexID==2?3.:-1.,0.,1.);}`);
    attach(gl.FRAGMENT_SHADER,source);
    gl.linkProgram(program);
    if(!gl.getProgramParameter(program,gl.LINK_STATUS))throw Error(gl.getProgramInfoLog(program));
    gl.useProgram(program);
    const block=gl.getUniformBlockIndex(program,"Globals");
    if(block!==gl.INVALID_INDEX) {
        const globals=gl.createBuffer();
        gl.bindBuffer(gl.UNIFORM_BUFFER,globals);
        gl.bufferData(gl.UNIFORM_BUFFER,gl.getActiveUniformBlockParameter(program,block,
            gl.UNIFORM_BLOCK_DATA_SIZE),gl.STATIC_DRAW);
        gl.bindBufferBase(gl.UNIFORM_BUFFER,0,globals);
    }
    gl.bindTexture(gl.TEXTURE_2D,gl.createTexture());
    gl.texStorage2D(gl.TEXTURE_2D,1,gl.RGBA32F,256,6);
    gl.bindFramebuffer(gl.FRAMEBUFFER,gl.createFramebuffer());
    gl.framebufferTexture2D(gl.FRAMEBUFFER,gl.COLOR_ATTACHMENT0,gl.TEXTURE_2D,
        gl.getParameter(gl.TEXTURE_BINDING_2D),0);
    const depth=new Uint32Array(1024**2);
    // Unused tiles are fully blocked. Light leaking between neighbouring
    // tiles would darken the empty map or brighten the filled one.
    for(let i=0;i<256;i++)for(let j=0;j<256;j++)for(let k=0;k<6;k++) {
        const slot=k+4,x=i+(slot%4)*256,y=j+(slot>>2)*256;
        let inv=.1;
        if(k===0 && i<128)inv=1/3.96;
        if(k===1 && i<128 || k===2 && j<128)inv=1/1.75;
        if(k===3)inv=(1-.1*((i+.5)/256-.5)*8)/4;
        if(k===5)inv=1;
        depth[y*1024+x]=Math.round(0xffffffff*(80-inv)/(80-.1));
    }
    gl.bindTexture(gl.TEXTURE_2D,gl.createTexture());
    gl.texImage2D(gl.TEXTURE_2D,0,gl.DEPTH_COMPONENT24,1024,1024,0,gl.DEPTH_COMPONENT,gl.UNSIGNED_INT,depth);
    gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MAG_FILTER,gl.NEAREST);
    gl.viewport(0,0,256,6);
    gl.drawArrays(gl.TRIANGLES,0,3);
    const rgba=new Float32Array(256*6*4);
    gl.readPixels(0,0,256,6,gl.RGBA,gl.FLOAT,rgba);
    if(gl.getError()!==gl.NO_ERROR)throw Error("Panel draw or readback failed");
    return [...rgba];
}

function reference(index) {
    const steps=128;
    let sum=0;
    for(let x=0;x<steps;x++)for(let y=0;y<steps;y++) {
        const u=(x+.5)*2/steps-1,v=(y+.5)*2/steps-1;
        const a=index===4?1+.1*u:1.5*u+Number(index===1);
        const b=.12*v+Number(index===2);
        const z=index===4?-.25-.6*u:index===3?24:3;
        const toward=index===4?(.6*a+.1*z)/Math.hypot(.6,.1):z;
        sum+=Math.max(z,0)*toward/(Math.PI*(a*a+b*b+z*z)**2);
    }
    return sum/(steps*steps);
}

const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
    args:["--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
try {
    const page=await browser.newPage();
    const data=await page.evaluate(measure,fs);
    const read=(x,y,c)=>data[(y*256+x)*4+c];
    assert.ok(data.every(Number.isFinite));
    for(let i=0;i<5;i++){
        const expected=reference(i);
        assert.ok(Math.abs(read(i,0,0)-expected)<.002*expected,"Diffuse panel integral "+i);
        assert.equal(read(i,0,2),0,"Backface emission");
    }
    assert.ok(read(1,0,1)>100*read(2,0,1),"Polished highlights must follow panel aspect");
    assert.ok(read(2,1,1)>read(2,0,1),"A rougher highlight must spread");
    const core=y=>Array.from({length:64},(_,i)=>read(i+96,y,3));
    const width=y=>core(y).filter(v=>v>.001 && v<.999).length;
    assert.ok(width(0)>0 && width(1)>3*width(0),"Penumbra should widen away from contact");
    assert.ok(width(1)>3*width(2),"Penumbra should reflect panel aspect");
    assert.ok(core(3).every(v=>v===1),"Tilted receiver self-shadow");
    assert.ok(Array.from({length:256},(_,x)=>read(x,4,3)).every(v=>v===1),"Tile leakage");
    assert.ok(core(5).every(v=>v===0),"Missing blocker");
    console.log("Panel integrals and atlas passed. Transition widths in pixels",width(0),width(1),width(2));
}finally{
    await browser.close();
}
