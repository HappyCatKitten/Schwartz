// Run the real SDK against immutable HTTP 206 archive ranges. Each capture is
// the displayed texture plus a separate actor-ID check from the same draw.
import {createHash} from "node:crypto";
import {createServer} from "node:http";
import {readFileSync,mkdirSync,writeFileSync} from "node:fs";
import {resolve} from "node:path";
import {pathToFileURL} from "node:url";
import {parseArgs} from "node:util";
import assert from "node:assert/strict";
import {png} from "../../tests/showcase/rgba.mjs";

const flag={type:"boolean"}, str={type:"string"};
const {values:args}=parseArgs({options:{site:str,out:str,hardware:flag,webgl:flag,rgba:flag}});
assert(args.site&&args.out,"Use --site paired-build --out fresh-directory [--hardware] [--webgl] [--rgba]");
const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const sha=bytes=>createHash("sha256").update(bytes).digest("hex");
const size=[1280,720];
const route=[
    ["sign",1,[-2.08,1.66,2.38],[-1.40,1.86,0.12],44],
    ["wall",2,[0.39,1.41,1.85],[1.22,1.54,0],49],
    ["road",3,[-0.21,1.14,4.80],[-0.18,0.04,2.93],45]
];
async function tour({hardware,backend,forceRGBA,size,route,after}){
    const check=(v,why)=>{if(!v)throw Error(why)};
    const [width,height]=size, PAGE=132*132*4;
    const sleep=()=>new Promise(r=>setTimeout(r,3));
    const pose=(eye,aim,fov)=>{
        const [x,y,z]=aim.map((v,i)=>v-eye[i]);
        return [...eye,Math.atan2(x,-z),Math.atan2(y,Math.hypot(x,z)),fov];
    };
    if(forceRGBA){
        const original=GPUAdapter.prototype.requestDevice;
        GPUAdapter.prototype.requestDevice=function(options){
            return original.call(this,{...options,requiredFeatures:
                (options?.requiredFeatures??[]).filter(f=>f!=="texture-compression-bc")});
        };
    }
    const {createEngine}=await import("/engine.mjs");
    const canvas=Object.assign(document.createElement("canvas"),{width,height});
    document.body.append(canvas);
    const e=await createEngine(canvas,0,{backend}), d=e.device, {gl,gpu}=d, errors=[];
    gpu?.addEventListener("uncapturederror",event=>errors.push(event.error.message));
    const healthy=()=>check(!d.error&&!errors.length&&(!gl||(!gl.isContextLost()&&!gl.getError())),
        String(d.error||errors[0]||"Invalid WebGL draw"));
    const drain=async()=>{if(gpu)await gpu.queue.onSubmittedWorkDone();else gl.finish();healthy()};
    try{
        check(e.backend===backend&&(!hardware||!(/swiftshader|llvmpipe|lavapipe|software raster/i.test(d.name)
            ||gpu?.adapterInfo?.isFallbackAdapter)),"Unexpected adapter "+d.name);
        e.quality=2;e.taa=false;e.setRenderScale?.(100);
        const first=e.textureStats(), meta=first.image;
        check(first.reads===2&&first.resident===1&&first.received===70100&&meta.pages===85,
            "Unexpected archive bootstrap");
        check((meta.materials??0)===(after?3:0),"Unexpected material count");
        const bc=after&&!!gpu?.features.has("texture-compression-bc");
        const fmt=bc?"bc3-rgba-unorm":"rgba8unorm";
        check(!after||(meta.gpuFormat===fmt&&meta.gpuPageBytes===PAGE*(bc?1:4)),
            "Incorrect device format or GPU accounting");
        if(forceRGBA)check(!bc,"Fallback was not exercised");
        // Record actual transfers, independent of the Rust-side counters.
        const writes=[];
        if(gpu){
            const original=GPUQueue.prototype.writeTexture;
            GPUQueue.prototype.writeTexture=function(dst,src,layout,dims){
                if(dst.texture.label==="texture tiles"){
                    check(dst.texture.format===fmt&&layout.bytesPerRow===528,"Wrong atlas format/pitch");
                    writes.push([...dst.origin,src.byteLength]);
                }
                return original.call(this,dst,src,layout,dims);
            };
        }else{
            const original=gl.texSubImage3D;
            gl.texSubImage3D=function(...a){
                if(a[5]===132&&a[6]===132)writes.push([...a.slice(2,5),a[10].byteLength]);
                return original.apply(this,a);
            };
        }
        let frames=0,fallbackFrames=0,groups=0,limitedFrames=0;
        const draw=()=>{
            writes.length=0;
            e.draw(0);frames++;
            const s=e.textureStats(),b=s.budget;
            check(!s.lastError&&!s.totalFaults&&s.resident>=1&&s.resident<=b.slots&&s.bytes===PAGE*s.resident,
                s.lastError||"Missing root, failed tile or resident overflow");
            check(s.uploads<=b.uploads&&s.pending+s.ready<=b.pending&&s.requested*PAGE<=b.transferBytes,
                "Admission budget exceeded");
            if(s.fallbacks)fallbackFrames++;
            if(s.limited)limitedFrames++;
            const planes=after?4:1;
            check(writes.length%planes===0,"Partially uploaded material");
            for(let i=0;i<writes.length;i+=planes){
                const [,,layer]=writes[i];
                for(let j=0;j<planes;j++){
                    const [x,y,z,n]=writes[i+j];
                    check(x===132*(j%2)&&y===132*(j>>1)&&z===layer&&n===(bc?PAGE/4:PAGE),
                        "Split material upload "+JSON.stringify(writes[i+j]));
                }
                groups++;
            }
            healthy();return s;
        };
        async function read(slot){
            const bytes=new Uint8Array(width*height*4);
            if(gl){
                gl.bindFramebuffer(gl.READ_FRAMEBUFFER,slot?d.targets[6].fbo:null);
                gl.readBuffer(slot?gl.COLOR_ATTACHMENT2:gl.BACK);
                gl.readPixels(0,0,width,height,gl.RGBA,gl.UNSIGNED_BYTE,bytes);
                if(slot)gl.readBuffer(gl.COLOR_ATTACHMENT0);
                gl.bindFramebuffer(gl.READ_FRAMEBUFFER,null);
            }else{
                const buffer=gpu.createBuffer({size:bytes.length,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
                try{
                    const encoder=gpu.createCommandEncoder();
                    encoder.copyTextureToBuffer({texture:slot?d.textures[slot].tex:d.context.getCurrentTexture()},
                        {buffer,bytesPerRow:width*4},[width,height]);
                    gpu.queue.submit([encoder.finish()]);
                    await buffer.mapAsync(GPUMapMode.READ);
                    bytes.set(new Uint8Array(buffer.getMappedRange()));
                }finally{buffer.destroy()}
            }
            return bytes;
        }
        let sampled=0,minCoverage=width*height,maxBlack=0,maxBackground=0;
        async function coverage(){
            const [bytes,ids]=await Promise.all([read(0),read(8)]);
            let pixels=0,black=0,background=0;
            for(let i=0;i<ids.length;i+=4){
                const id=ids[i]+256*ids[i+1];
                if(id===0){background++;continue;}
                if(id>3)continue;
                pixels++;
                if(bytes[i]+bytes[i+1]+bytes[i+2]<3)black++;
            }
            sampled++;
            minCoverage=Math.min(minCoverage,pixels);
            maxBlack=Math.max(maxBlack,black);
            maxBackground=Math.max(maxBackground,background);
            check(pixels>width*height*.4&&black<pixels*.01&&background<width*height*.01,
                "Empty area on zoom sample "+sampled+" "+JSON.stringify({pixels,black,background}));
        }
        const captures=[];
        async function capture(name,id,stats){
            const [bytes,ids]=await Promise.all([read(0),read(8)]);
            await drain();
            let pixels=0, min=255,max=0,dark=0;
            for(let i=0;i<ids.length;i+=4){
                if((ids[i]+256*ids[i+1])!==id)continue;
                pixels++;
                const l=(bytes[i]+2*bytes[i+1]+bytes[i+2])/4;
                min=Math.min(min,l);max=Math.max(max,l);if(l<1)dark++;
            }
            check(pixels>width*height*.08&&max-min>9&&dark<pixels*.02,
                "Missing or blank "+name+" "+JSON.stringify({pixels,min,max,dark}));
            const rgba=new Uint8Array(bytes.length),stride=width*4;
            for(let y=0;y<height;y++){
                const row=gl?height-1-y:y;
                rgba.set(bytes.subarray(row*stride,(row+1)*stride),y*stride);
            }
            if(!gl&&d.format.startsWith("bgra")){
                for(let i=0;i<rgba.length;i+=4){
                    const b=rgba[i];rgba[i]=rgba[i+2];rgba[i+2]=b;
                }
            }
            const chunks=[];
            for(let i=0;i<rgba.length;i+=32768)chunks.push(String.fromCharCode(...rgba.subarray(i,i+32768)));
            const hash=await window.save(name,btoa(chunks.join("")));
            captures.push({name,id,pixels,dark,min,max,sha256:hash,camera:e.camera.slice(),
                resident:stats.resident,received:stats.received,fallbacks:stats.fallbacks});
        }
        e.camera=pose(...route[0].slice(2));
        e.setTextureBudget({slots:1});
        const root=draw();
        check(root.fallbacks&&root.resident===1&&!root.pending,"Failed root-only test");
        await capture("root-sign",1,root);
        // Cross material boundaries under pressure, then wait for a stable
        // full-residency capture at each endpoint. Keep a single live engine.
        let eye=[-1.6,1.43,5.1],aim=[-0.8,1.67,0.2];
        for(const [name,id,target,focus,fov] of route){
            e.setTextureBudget({slots:7,uploads:2,pending:4,transferBytes:2*PAGE});
            for(let i=1;i<=12;i++){
                const lerp=(a,b)=>a.map((v,j)=>v+(b[j]-v)*i/12);
                e.camera=pose(lerp(eye,target),lerp(aim,focus),fov);
                draw();await coverage();await drain();await sleep();
            }
            eye=target;aim=focus;
            e.camera=pose(eye,aim,fov);
            e.setTextureBudget({slots:96,uploads:3,pending:6,transferBytes:3*PAGE});
            let ready;
            const deadline=performance.now()+25000;
            do{
                check(performance.now()<deadline,"Resolution did not converge for "+name);
                await sleep();ready=draw();
            }while(ready.fallbacks||ready.pending||ready.ready);
            const stable=draw();
            check(!stable.requested&&!stable.fallbacks&&stable.received===ready.received,
                "Unstable settled material");
            await capture(name,id,stable);
        }
        const final=e.textureStats();
        check(groups>4&&fallbackFrames&&limitedFrames&&final.totalEvictions,
            "No atlas uploads or budget pressure observed");
        return {backend,adapter:d.name,format:fmt,frames,groups,fallbackFrames,limitedFrames,
            zoom:{sampled,minCoverage,maxBlack,maxBackground},
            evictions:final.totalEvictions,requests:final.totalRequests,faults:final.totalFaults,
            received:final.received,meta,captures};
    }finally{e.dispose()}
}

mkdirSync(args.out,{recursive:true});
async function run(variant,phase){
    const sdk=readFileSync(resolve(args.site,phase+".mjs"));
    const data=readFileSync(resolve(args.site,phase+".sctex"));
    const digest=sha(data),tag='"'+digest+'"';
    let ranges=0;
    const unmatched=[];
    const server=createServer((req,res)=>{
        if(req.url==="/engine.mjs"){
            res.writeHead(200,{"Content-Type":"text/javascript"});return res.end(sdk);
        }
        if(req.url==="/"){
            res.writeHead(200,{"Content-Type":"text/html"});return res.end('<!doctype html><link rel="icon" href="data:,"><body>');
        }
        const match=/^bytes=(\d+)-(\d+)$/.exec(req.headers.range??"");
        if(!match||req.url!=="/texture-"+digest.slice(0,20)+".sctex"){
            unmatched.push(req.url);res.writeHead(404);return res.end();
        }
        const [start,end]=match.slice(1).map(Number);
        if(start>end||end>=data.length){res.writeHead(416);return res.end()}
        ranges++;
        res.writeHead(206,{"Accept-Ranges":"bytes","Content-Type":"application/octet-stream",
            "Content-Length":end-start+1,"Content-Range":"bytes "+start+"-"+end+"/"+data.length,"ETag":tag});
        res.end(data.subarray(start,end+1));
    });
    await new Promise(r=>server.listen(0,"127.0.0.1",r));
    let browser;
    try{
        browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
            args:["--enable-gpu","--enable-unsafe-webgpu","--ignore-gpu-blocklist",
                "--enable-features=Vulkan","--disable-dev-shm-usage","--disable-gpu-shader-disk-cache",
                ...(args.hardware?["--use-angle=vulkan","--use-vulkan=native"]:
                    ["--use-angle=swiftshader","--use-vulkan=swiftshader","--enable-unsafe-swiftshader"])]});
        const errors=[],page=await browser.newPage({viewport:{width:size[0],height:size[1]}});
        page.on("pageerror",error=>errors.push(error.message));
        page.on("console",msg=>{if(msg.type()==="error")console.error(msg.text().slice(0,1500))});
        await page.exposeFunction("save",(name,b64)=>{
            const bytes=png(Buffer.from(b64,"base64"),...size);
            if(variant==="webgpu")writeFileSync(resolve(args.out,[variant,phase,name].join("-")+".png"),bytes,{flag:"wx"});
            return sha(bytes);
        });
        await page.goto("http://127.0.0.1:"+server.address().port+"/");
        const result=await page.evaluate(tour,{backend:variant==="rgba"?"webgpu":variant,
            hardware:!!args.hardware,forceRGBA:variant==="rgba",size,route,after:phase==="after"});
        assert.deepEqual(errors,[]);
        assert.deepEqual(unmatched,[]);
        assert(ranges>=3);
        console.log(variant,phase,result.format,result.groups+" synchronized uploads",result.received+" bytes");
        return {...result,ranges,sdkSha256:sha(sdk),archiveSha256:digest};
    }finally{await browser?.close();server.closeAllConnections();server.close()}
}
const report={schema:1,size,hardware:!!args.hardware,variants:{}};
for(const variant of ["webgpu",...(args.webgl?["webgl2"]:[]),...(args.rgba?["rgba"]:[])]){
    const before=await run(variant,"before"),after=await run(variant,"after");
    assert.equal(before.meta.bytes,after.meta.bytes);
    assert.equal(before.adapter,after.adapter);
    for(const [i,a] of after.captures.entries()){
        const b=before.captures[i];
        assert.deepEqual(a.camera,b.camera);assert.equal(a.pixels,b.pixels);
        assert.notEqual(a.sha256,b.sha256,"Unchanged "+a.name);
    }
    report.variants[variant]={before,after};
}
writeFileSync(resolve(args.out,"zoom.json"),JSON.stringify(report,null,2)+"\n",{flag:"wx"});
