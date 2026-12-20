#!/usr/bin/env node
// Read an unmodified, trusted Lower Sector deployment at its native pixel grid.
import assert from "node:assert/strict";
import {spawn} from "node:child_process";
import {createHash} from "node:crypto";
import {readFileSync, writeFileSync, mkdirSync} from "node:fs";
import {join, resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";
import {parseArgs} from "node:util";
import {gzipSync} from "node:zlib";

const {values:arg}=parseArgs({options:{
    site:{type:"string",default:"dist/site/scenes/lower-sector"},
    out:{type:"string",default:"dist/lower-buffers"},
    root:{type:"string",default:fileURLToPath(new URL("../../",import.meta.url))},
    stable:{type:"boolean"}, repeat:{type:"boolean"}
}});
const {CHROME_BIN,SCHWARTZ_PLAYWRIGHT}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const host=resolve(arg.root,"tools/serve.py");
const reader=resolve(arg.root,"tests/webgpu_web.mjs");
const {png}=await import(pathToFileURL(resolve(arg.root,"tests/showcase/rgba.mjs")).href);
const hash=data=>createHash("sha256").update(data).digest("hex");
const indexHash=hash(readFileSync(join(arg.site,"index.html")));
const [width,height]=[1920,1080], draws=32;
const options=["--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-gpu",
    "--use-angle=vulkan","--enable-features=Vulkan","--disable-dev-shm-usage",
    "--use-vulkan=native","--disable-gpu-shader-disk-cache"];

// Copy the actual frame prefix and sampled words rather than re-rendering the
// scene with debug shading. depth24plus has no portable direct CPU copy format.
async function capture({width,height,draws,stable}){
    const check=(ok,message)=>{if(!ok)throw Error(message)};
    const {readFrame}=await import("/gpu-read.mjs");
    const {film}=window, {e}=film, d=e.device, gpu=d.gpu;
    check(film.mode===1&&e.quality===3&&e.backend==="webgpu","Unexpected quality, camera or API");
    check(gpu&&!/swiftshader|llvmpipe|lavapipe|software raster/i.test(d.name)
        &&!gpu.adapterInfo?.isFallbackAdapter,"Hardware WebGPU required");
    check(new Uint8Array(new Uint32Array([1]).buffer)[0]===1,"Expected a little-endian browser");
    e.canvas.width=width;e.canvas.height=height;
    if(stable)e.taa=false;
    film.seek(0);
    const pose=e.camera.slice();
    e.api.rewind_effects();
    e.reset=true;
    for(let i=1;i<=draws;i++){
        film.draw(0);
        if(i%4===0&&i!==draws)await gpu.queue.onSubmittedWorkDone();
    }
    const display=await readFrame(e);
    const ls=e.lightingStats();
    check([ls.width,ls.height,ls.outputWidth,ls.outputHeight].join()=== [width,height,width,height].join(),
        "Expected a native 1080p internal and output grid");
    check(film.time===0&&e.camera.every((x,i)=>x===pose[i])&&e.debug===0&&e.taa===!stable,
        "Expected an unchanged zero-time, final colour pose");
    const expected=["rgba8unorm","rgba8unorm","rgba8unorm","depth24plus"];
    const targets=d.textures.slice(6,10);
    targets.forEach(({tex},i)=>check(tex.width===width&&tex.height===height&&
        tex.format===expected[i],"Unexpected attachment "+i));
    const code=`
struct Head {values:array<vec4f,21>}
@group(0) @binding(0) var<uniform> head: Head;
@group(0) @binding(1) var base: texture_2d<f32>;
@group(0) @binding(2) var norm: texture_2d<f32>;
@group(0) @binding(3) var gMeta: texture_2d<f32>;
@group(0) @binding(4) var depth: texture_depth_2d;
@group(0) @binding(5) var<storage,read_write> words:array<u32>;
@compute @workgroup_size(8,8) fn main(@builtin(global_invocation_id) id:vec3u){
    let dims=textureDimensions(depth);
    if(any(id.xy>=dims)){return;}
    let i=id.x+id.y*dims.x;
    if(i<21u){
        for(var c=0u;c<4u;c++){words[i*4u+c]=bitcast<u32>(head.values[i][c]);}
    }
    let count=dims.x*dims.y;
    let p=vec2i(id.xy);
    words[84u+i]=pack4x8unorm(textureLoad(base,p,0));
    words[84u+count+i]=pack4x8unorm(textureLoad(norm,p,0));
    words[84u+count*2u+i]=pack4x8unorm(textureLoad(gMeta,p,0));
    words[84u+count*3u+i]=bitcast<u32>(textureLoad(depth,p,0));
}`;
    const module=gpu.createShaderModule({code});
    const {messages}=await module.getCompilationInfo();
    for(const entry of messages)check(entry.type!=="error",entry.message);
    const pipeline=await gpu.createComputePipelineAsync({layout:"auto",
        compute:{module,entryPoint:"main"}});
    const size=84*4+width*height*16;
    const out=gpu.createBuffer({size,usage:GPUBufferUsage.STORAGE|GPUBufferUsage.COPY_SRC});
    const staging=gpu.createBuffer({size,usage:GPUBufferUsage.MAP_READ|GPUBufferUsage.COPY_DST});
    try{
        const resources=[{buffer:d.globals},...targets.map(t=>t.view),{buffer:out}];
        const group=gpu.createBindGroup({layout:pipeline.getBindGroupLayout(0),
            entries:resources.map((resource,binding)=>({binding,resource}))});
        const enc=gpu.createCommandEncoder(),pass=enc.beginComputePass();
        pass.setPipeline(pipeline);pass.setBindGroup(0,group);
        pass.dispatchWorkgroups(Math.ceil(width/8),Math.ceil(height/8));pass.end();
        enc.copyBufferToBuffer(out,0,staging,0,size);gpu.queue.submit([enc.finish()]);
        await staging.mapAsync(GPUMapMode.READ);
        const frame=staging.getMappedRange();
        const header=new Float32Array(frame,0,84);
        check(!d.error,String(d.error));
        window.parityReadback=[display,new Uint8Array(frame.slice(84*4))];
        return {position:pose,engineEye:[...header.slice(80,83)],clip:[...header.slice(0,16)],
            world:[...header.slice(16,32)],backend:e.backend,device:d.name,quality:e.quality,taa:e.taa,
            formats:expected,width,height,draws,time:film.time,cards:ls.surfaceCache?.cards};
    }finally{
        staging.destroy();out.destroy();
    }
}
async function plane(p,id,bytes){
    const block=2*1024*1024;
    const all=Buffer.alloc(bytes);
    for(let start=0;start<bytes;start+=block){
        const part=await p.evaluate(({id,start,block})=>{
            const v=window.parityReadback[id].subarray(start,start+block);
            let text="";
            for(let i=0;i<v.length;i+=16384)text+=String.fromCharCode(...v.subarray(i,i+16384));
            return btoa(text);
        },{id,start,block});
        const raw=Buffer.from(part,"base64");
        assert.equal(raw.length,Math.min(block,bytes-start));
        raw.copy(all,start);
    }
    return all;
}

const server=spawn(process.env.PYTHON||"python3",[host,resolve(arg.site),"--port","0"],
    {stdio:["ignore","pipe","inherit"]});
let browser;
try{
    const base=await new Promise((ok,no)=>{
        server.stdout.once("data",b=>ok(new URL(String(b).match(/http:\/\/[^\s]+/)[0])));
        server.once("exit",()=>no(Error("Scene server stopped.")));
        server.once("error",no);
    });
    assert.equal(base.hostname,"127.0.0.1");
    const out=resolve(arg.out);
    mkdirSync(out,{recursive:true});
    browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,args:options});
    for(const [name,camera] of [["street",1],["bridge",2]]){
        const p=await browser.newPage({viewport:{width,height},reducedMotion:"reduce"}),errors=[];
        p.on("pageerror",err=>errors.push(String(err)));
        p.setDefaultTimeout(90000);
        const url=new URL(base);
        url.search=new URLSearchParams({capture:"",backend:"webgpu",quality:"full",camera,light:"day"});
        await p.route("**/*",route=>{
            const req=new URL(route.request().url());
            if(req.origin===base.origin&&req.pathname==="/gpu-read.mjs")
                return route.fulfill({path:reader,contentType:"text/javascript"});
            return req.origin===base.origin||["data:","blob:"].includes(req.protocol)?
                route.continue():route.abort();
        });
        await p.goto(url.href,{waitUntil:"domcontentloaded"});
        await p.waitForFunction(()=>window.film||document.querySelector("#progress")?.hidden);
        assert.deepEqual(errors,[]);
        const meta={name,camera,query:url.search,indexHash,browser:browser.version()};
        for(let i=0;i<(arg.repeat?2:1);i++){
            const result=await p.evaluate(capture,{width,height,draws,stable:!!arg.stable});
            const display=await plane(p,0,width*height*4);
            const gBuffer=await plane(p,1,width*height*16);
            await p.evaluate(()=>{delete window.parityReadback});
            assert.deepEqual(errors,[]);
            const hashes={rgba:hash(display),planes:hash(gBuffer)};
            if(i===0){
                Object.assign(meta,result,{hashes});
                writeFileSync(join(out,name+"-final.png"),png(display,width,height),{flag:"wx"});
                writeFileSync(join(out,name+"-planes.gz"),gzipSync(gBuffer),{flag:"wx"});
            }else{
                assert.deepEqual(result.position,meta.position);
                assert.deepEqual(result.clip,meta.clip);
                assert.equal(hashes.planes,meta.hashes.planes,"G-buffer repeat diverged");
                meta.repeat=hashes;
            }
        }
        await p.close();
        writeFileSync(join(out,name+".json"),JSON.stringify(meta,null,2)+"\n",{flag:"wx"});
        console.log(name,meta.device,meta.position,meta.hashes);
    }
}finally{server.kill();await browser?.close()}
