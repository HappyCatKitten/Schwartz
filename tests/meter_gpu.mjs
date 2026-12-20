// Run node tests/meter_gpu.mjs [--vulkan] using tests/showcase/README.md's
// Playwright and Chromium environment. No assets, SDK or server are needed.
import assert from "node:assert/strict";
import {execFileSync} from "node:child_process";
import {resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";

const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT ?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href : "playwright");
const root=fileURLToPath(new URL("../",import.meta.url));
const shaders=JSON.parse(execFileSync(PYTHON || "python3",["-c",`
from pathlib import Path
import json
from build import specialize
print(json.dumps([specialize(Path("shaders") / name, {"exposure"}) for name in
                  ("screen.vert", "frame.glsl", "meter.frag", "adapt.frag")]))
`],{cwd:root,encoding:"utf8"}));

function measure([vertex,frame,meterSource,adaptSource]) {
    const gl=document.createElement("canvas").getContext("webgl2");
    if(!gl)throw Error("Requires WebGL 2");
    const header="#version 300 es\nprecision highp float;\nprecision highp int;\nprecision highp sampler2D;\n";
    function program(fragment) {
        const p=gl.createProgram();
        for(const [type,body] of [[gl.VERTEX_SHADER,vertex],[gl.FRAGMENT_SHADER,frame+fragment]]){
            const s=gl.createShader(type);
            gl.shaderSource(s,header+body);
            gl.compileShader(s);
            if(!gl.getShaderParameter(s,gl.COMPILE_STATUS))throw Error(gl.getShaderInfoLog(s));
            gl.attachShader(p,s);
        }
        gl.linkProgram(p);
        if(!gl.getProgramParameter(p,gl.LINK_STATUS))throw Error(gl.getProgramInfoLog(p));
        gl.useProgram(p);
        gl.uniform1i(gl.getUniformLocation(p,"t30"),0);
        gl.uniform1i(gl.getUniformLocation(p,"t46"),1);
        return p;
    }
    const meter=program(meterSource),adapt=program(adaptSource);
    const block=gl.getUniformBlockIndex(adapt,"Globals");
    const buffer=gl.createBuffer();
    gl.bindBuffer(gl.UNIFORM_BUFFER,buffer);
    gl.bufferData(gl.UNIFORM_BUFFER,gl.getActiveUniformBlockParameter(adapt,block,
        gl.UNIFORM_BLOCK_DATA_SIZE),gl.DYNAMIC_DRAW);
    gl.bindBufferBase(gl.UNIFORM_BUFFER,0,buffer);
    const uniforms=gl.getUniformIndices(adapt,["uMeter","uAdapt"]);
    const [meterOffset,adaptOffset]=gl.getActiveUniforms(adapt,uniforms,gl.UNIFORM_OFFSET);

    function texture(format,w,h) {
        const handle=gl.createTexture();
        gl.bindTexture(gl.TEXTURE_2D,handle);
        gl.texStorage2D(gl.TEXTURE_2D,1,format,w,h);
        gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,gl.NEAREST);
        gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MAG_FILTER,gl.NEAREST);
        return handle;
    }
    function bind(unit,handle) {
        gl.activeTexture(gl.TEXTURE0+unit);
        gl.bindTexture(gl.TEXTURE_2D,handle);
    }
    gl.bindFramebuffer(gl.FRAMEBUFFER,gl.createFramebuffer());
    function draw(shader,target,w,h) {
        gl.framebufferTexture2D(gl.FRAMEBUFFER,gl.COLOR_ATTACHMENT0,gl.TEXTURE_2D,target,0);
        gl.viewport(0,0,w,h);
        gl.useProgram(shader);
        gl.drawArrays(gl.TRIANGLES,0,3);
    }
    const input=texture(gl.RGBA32F,128,72);
    const pixels=new Float32Array(128*72*4);
    function run(format) {
        const tiles=texture(format,32,18);
        let previous=texture(format,1,1),next=texture(format,1,1);
        function scene(sample) {
            for(let y=0;y<72;y++)for(let x=0;x<128;x++) {
                const c=typeof sample==="function"?sample(x,y):sample;
                pixels.set(Array.isArray(c)?c:[c,c,c,1],(y*128+x)*4);
            }
            bind(1,null);bind(0,input);
            gl.texSubImage2D(gl.TEXTURE_2D,0,0,0,128,72,gl.RGBA,gl.FLOAT,pixels);
            draw(meter,tiles,32,18);
            bind(1,tiles);
        }
        function step(dt=0,cut=1,config=[.25,-8,8,1]) {
            gl.bufferSubData(gl.UNIFORM_BUFFER,meterOffset,new Float32Array(config));
            gl.bufferSubData(gl.UNIFORM_BUFFER,adaptOffset,new Float32Array([1.5,3,dt,cut]));
            bind(0,previous);
            draw(adapt,next,1,1);
            [previous,next]=[next,previous];
        }
        function read() {
            const bytes=format===gl.RGBA8;
            const data=bytes?new Uint8Array(4):new Float32Array(4);
            gl.readPixels(0,0,1,1,gl.RGBA,bytes?gl.UNSIGNED_BYTE:gl.FLOAT,data);
            const error=gl.getError();
            if(error||gl.isContextLost())throw Error("Meter draw failed "+error);
            const normalized=Array.from(data,x=>bytes?x/255:x);
            return [0,2].map(i=>(Math.round(normalized[i]*255)+normalized[i+1])*16/255-8);
        }
        function snap(sample,config) {
            scene(sample);step(0,1,config);
            return read();
        }
        const results={
            gray:snap(.18,[.18,-8,8,1]),
            blue:snap([0,0,.25/.0722,.1]),
            black:snap(0),
            sparse:snap((x,y)=>x===70&&y===36?1000:0),
            border:snap((x,y)=>x<13||y<21||y>50?0:1),
            checker:snap((x,y)=>(x+y)%2?2:.03125),
            spikes:snap((x,y)=>y%4?.25:x%4===0?1024:x%4===1?.0001:.25),
            tails:snap((x,y)=>y<4?512:y>67?.0001:.25),
            center:snap(x=>x>=56&&x<72?4:.25),
            edges:snap(x=>x<8||x>=120?4:.25),
            min:snap(64,[.25,-1.5,2.5,.4]),
            max:snap(.0001,[.25,-1.5,2.5,.4]),
            disabled:snap(16,[.25,-8,8,0]),
            low:snap(1024),high:snap(.0001)
        };
        snap(.25);
        scene(.03125);step(.2,0);results.brighten=read();
        scene(2);step(0,0);results.freeze=read();
        step(.25,0);results.darken=read();
        step(0,1);results.cut=read();
        for(const fps of [30,60,120]) {
            snap(.25);scene(.03125);
            for(let i=0;i<fps;i++)step(1/fps,0);
            results[fps]=read();
        }
        // Pan a one-pixel highlight across an exactly repeating pattern
        // with the same period as the sampling grid. Radiance stays fixed.
        const bars=texture(gl.RGBA32F,640,72),data=new Float32Array(640*72*4);
        results.pan=[];
        for(let shift=0;shift<5;shift++) {
            for(let i=0;i<640*72;i++)data.fill(i%5===shift?1:.25,4*i,4*i+4);
            bind(1,null);bind(0,bars);
            gl.texSubImage2D(gl.TEXTURE_2D,0,0,0,640,72,gl.RGBA,gl.FLOAT,data);
            draw(meter,tiles,32,18);
            bind(1,tiles);
            step();
            results.pan.push(read()[1]);
        }
        return results;
    }
    const out={rgba8:run(gl.RGBA8)};
    if(gl.getExtension("EXT_color_buffer_float"))out.rgba16f=run(gl.RGBA16F);
    return out;
}

const args=process.argv.includes("--vulkan") ?
    ["--enable-gpu","--use-angle=vulkan","--enable-features=Vulkan","--disable-vulkan-surface"] :
    ["--use-angle=swiftshader","--enable-unsafe-swiftshader"];
const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,args});
try {
    const data=await (await browser.newPage()).evaluate(measure,shaders);
    for(const [format,r] of Object.entries(data)) {
        function expect(name,value,target=value,error=.002) {
            const [ev,goal]=r[name];
            assert.ok(Math.abs(ev-value)<error&&Math.abs(goal-target)<.002,
                format+" "+name+" expected "+[value,target]+" got "+r[name]);
        }
        for(const name of ["gray","blue","black","sparse","checker","spikes","tails","disabled"])expect(name,0);
        expect("border",-2);
        expect("min",-.6);expect("max",1);
        expect("low",-8);expect("high",8);
        assert.ok(r.center[0]<r.edges[0]-.05&&r.edges[0]<0,format+" centre weighting");
        const brighter=3*(1-Math.exp(-1.5*.2));
        expect("brighten",brighter,3);
        expect("freeze",brighter,-3);
        expect("darken",-3+(3+brighter)*Math.exp(-3*.25),-3);
        expect("cut",-3);
        for(const fps of [30,60,120])expect(fps,3*(1-Math.exp(-1.5)),3,.008);
        assert.ok(Math.max(...r.pan)-Math.min(...r.pan)<.05,format+" exposure banding on pan "+r.pan);
        console.log(format,"meter, outliers, limits, rate, cuts and 30/60/120 Hz histories passed.");
    }
} finally {
    await browser.close();
}
