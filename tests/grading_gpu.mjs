// Run node tests/grading_gpu.mjs with the Playwright environment from
// tests/showcase/README.md. No scene assets or prebuilt SDK required.
import assert from "node:assert/strict";
import {execFileSync} from "node:child_process";
import {fileURLToPath,pathToFileURL} from "node:url";
import {resolve} from "node:path";

const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT ?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href : "playwright");
const code=JSON.parse(execFileSync(PYTHON || "python3",["-c",`
from pathlib import Path
import json
from build import specialize
def shader(name, features):
    return "".join(specialize(Path("shaders") / file, features)
                   for file in ("frame.glsl", name+".frag"))
print(json.dumps(dict(
    legacy=shader("present", set()),
    film=shader("present", {"exposure"}),
    cinema=shader("present", {"exposure","cinematic","upscale","taa","bloom"}),
    bloom=shader("bloom", {"bloom"}))))
`],{cwd:fileURLToPath(new URL("../",import.meta.url)),encoding:"utf8"}));

function measure(shaders) {
    const gl=document.createElement("canvas").getContext("webgl2");
    if(!gl?.getExtension("EXT_color_buffer_float") || !gl.getExtension("OES_texture_float_linear"))
        throw Error("Requires WebGL 2 floating-point targets and filtering");
    const prefix="#version 300 es\nprecision highp float;\nprecision highp int;\nprecision highp sampler2D;\n";
    function compile(source) {
        const program=gl.createProgram();
        function attach(type,code) {
            const shader=gl.createShader(type);
            gl.shaderSource(shader,prefix+code);
            gl.compileShader(shader);
            if(!gl.getShaderParameter(shader,gl.COMPILE_STATUS))throw Error(gl.getShaderInfoLog(shader));
            gl.attachShader(program,shader);
        }
        attach(gl.VERTEX_SHADER,`out vec2 uv;
        void main(){
            uv=vec2(gl_VertexID==1?2.:0.,gl_VertexID==2?2.:0.);
            gl_Position=vec4(uv*2.-1.,0.,1.);
        }`);
        attach(gl.FRAGMENT_SHADER,source);
        gl.linkProgram(program);
        if(!gl.getProgramParameter(program,gl.LINK_STATUS))throw Error(gl.getProgramInfoLog(program));
        return program;
    }
    const film=compile(shaders.film),legacy=compile(shaders.legacy),bloom=compile(shaders.bloom);
    const streak=compile("#define main fullPass\n"+shaders.cinema+
        "\n#undef main\nvoid main(){fragColor=vec4(streak(uv),1.);}");
    function image(width,pixels=null) {
        const t=gl.createTexture();
        gl.bindTexture(gl.TEXTURE_2D,t);
        gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA32F,width,1,0,gl.RGBA,gl.FLOAT,pixels);
        gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,gl.LINEAR);
        gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MAG_FILTER,gl.LINEAR);
        gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_WRAP_S,gl.CLAMP_TO_EDGE);
        gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_WRAP_T,gl.CLAMP_TO_EDGE);
        return {t,width};
    }
    const buffer=gl.createBuffer();
    gl.bindBuffer(gl.UNIFORM_BUFFER,buffer);
    gl.bufferData(gl.UNIFORM_BUFFER,gl.getParameter(gl.MAX_UNIFORM_BLOCK_SIZE),gl.DYNAMIC_DRAW);
    gl.bindBufferBase(gl.UNIFORM_BUFFER,0,buffer);
    gl.bindFramebuffer(gl.FRAMEBUFFER,gl.createFramebuffer());
    function state(ev) {
        const v=255*(.5+ev/16);
        return image(1,new Float32Array([Math.floor(v)/255,v%1,0,0]));
    }
    const positive=state(1),negative=state(-1);
    function draw(program,out,inputs,pass,globals={}) {
        gl.useProgram(program);
        gl.framebufferTexture2D(gl.FRAMEBUFFER,gl.COLOR_ATTACHMENT0,gl.TEXTURE_2D,out.t,0);
        gl.viewport(0,0,out.width,1);
        gl.uniform4f(gl.getUniformLocation(program,"uPass"),0,pass,0,0);
        for(const [name,value] of Object.entries(globals)) {
            const index=gl.getUniformIndices(program,[name]);
            const [offset]=gl.getActiveUniforms(program,index,gl.UNIFORM_OFFSET);
            gl.bufferSubData(gl.UNIFORM_BUFFER,offset,new Float32Array(value));
        }
        for(const [unit,[name,input]] of Object.entries(inputs).entries()) {
            gl.activeTexture(gl.TEXTURE0+unit);
            gl.bindTexture(gl.TEXTURE_2D,input.t);
            gl.uniform1i(gl.getUniformLocation(program,name),unit);
        }
        gl.drawArrays(gl.TRIANGLES,0,3);
        const row=new Float32Array(out.width*4);
        gl.readPixels(0,0,out.width,1,gl.RGBA,gl.FLOAT,row);
        if(gl.getError()!==gl.NO_ERROR || !row.every(Number.isFinite))throw Error("Invalid GPU result");
        return Array.from(row);
    }
    const one=image(1);
    function grade(rgb,{ev=0,look=[1,0,0,0],slot=0,meter=0,saturation=1,classic=false,debug=0,bands={}}={}) {
        const src=image(1,new Float32Array([...rgb,.25]));
        const uniforms={uGrade:[ev,1.15,saturation,0],uSize:[1,1,1,1],uDebug:[debug,0,0,0]};
        if(!classic)Object.assign(uniforms,{uFilm:look,uMeter:[.18,-8,8,meter],
            uShadows:[0,0,0],uMidtones:[0,0,0],uHighlights:[0,0,0]},bands);
        const data=draw(classic?legacy:film,one,{t30:src,t47:positive,t48:negative},slot,uniforms);
        gl.deleteTexture(src.t);
        return data.slice(0,3);
    }
    const grey=[.18,.18,.18], tint=[.42,.15,.035];
    const red=grade(tint,{look:[0,0,0,0]});
    const result={red,legacy:grade(tint,{classic:true}),neutral:grade(grey),
        manual:grade(grey,{ev:1}),auto:grade(grey,{slot:47,meter:.25}),
        cancel:grade(grey,{ev:1,slot:48,meter:.5}),off:grade(grey,{slot:47,meter:0}),
        warm:grade(grey,{look:[1,1,0,0]}),pink:grade(grey,{look:[1,0,1,0]}),
        mono:grade(tint,{saturation:0}),dither:grade([0,0,0],{debug:1})[0],
        toe:[-1,0,1].map(t=>grade([.025,.025,.025],{look:[1,0,0,t]})[0]),
        hues:[.025,.15,.4,2,12].map(x=>grade([x,x/2,x/4])),
        ramp:[0,.001,.005,.01,.04,.18,.3,1,2,8,64,2048,65504].map(x=>grade([x,x,x])[0]),
        hot:grade([65504,512,0],{ev:8,look:[1,1,-1,1],saturation:1.75})};
    const bands={uShadows:[1,0,0],uMidtones:[0,1,0],uHighlights:[0,0,1]};
    result.balance=[.018,.18,1.3].map(x=>grade([x,x,x],{bands}));
    // An isolated white LED occupies one texel after the 4:1 reduction.
    // Test the actual bright pass, Gaussian and horizontal convolution.
    result.profiles=[];
    for(const width of [321,481,961]){
        const mid=width>>1;
        const pixels=new Float32Array(width*16);
        pixels.fill(10,mid*16,(mid+1)*16);
        const source=image(width*4,pixels),high=image(width),blur=image(width),beam=image(width);
        draw(bloom,high,{t30:source},0);
        const row=draw(bloom,blur,{t30:high},1);
        const integrated=draw(streak,beam,{t15:blur},0);
        result.profiles.push([row,integrated].map(a=>a.filter((_,i)=>!(i%4))));
    }
    return result;
}

const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
    args:["--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
try {
    const r=await (await browser.newPage()).evaluate(measure,code);
    const equal=(a,b)=>a.forEach((v,i)=>assert.ok(Math.abs(v-b[i])<.0002,"Mismatched tone "+a+" vs "+b));
    equal(r.red,r.legacy);
    equal(r.neutral,r.cancel);
    equal(r.neutral,r.off);
    equal(r.auto,r.manual);
    for (const [i,rgb] of r.balance.entries())
        assert.ok(rgb[i]>Math.max(rgb[(i+1)%3],rgb[(i+2)%3])+.015,"Incorrect tonal band "+i);
    assert.ok(r.manual[0]>r.neutral[0],"Missing exposure offset");
    for(const sample of [r.neutral,r.mono,r.hot])equal(sample,sample.map(()=>sample[0]));
    assert.ok(r.warm[0]>r.warm[1] && r.warm[1]>r.warm[2],"Warmth");
    assert.ok(r.pink[0]>r.pink[1] && r.pink[2]>r.pink[1],"Tint");
    for(const ramp of [r.ramp,r.toe])for(let i=1;i<ramp.length;i++)assert.ok(ramp[i]>ramp[i-1],"Non-monotone ramp");
    assert.ok(r.ramp[0]<.07 && r.ramp.at(-1)>.99,"Missing toe or shoulder");
    for(const sample of r.hues) {
        const [red,green,blue]=sample.map(v=>(v-r.dither)**2.2);
        assert.ok(Math.abs((green-blue)/(red-blue)-1/3)<.001,"Hue drift");
    }
    for(const [blur,beam] of r.profiles) {
        assert.ok(Math.abs(blur.reduce((a,b)=>a+b)-8.89)<.01,"Unnormalized Gaussian");
        for(const row of [blur,beam]){
            const center=row.length>>1;
            assert.ok(row[center]>.01,"Missing LED");
            for(let i=1;i<=center;i++){
                assert.ok(row[center+i]<=row[center+i-1]+.00001,"Repeated LED image");
                // Linear-filter sample coordinates lose some subtexel precision at 4K.
                assert.ok(Math.abs(row[center+i]-row[center-i])<.00025*row[center],"Asymmetric glare");
            }
        }
        assert.ok(beam[(beam.length>>1)+10]>.001,"Missing wide shoulder");
    }
    console.log("Exposure, tone response, hue and glare checks passed.");
}finally{
    await browser.close();
}
