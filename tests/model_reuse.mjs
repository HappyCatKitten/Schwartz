// Use a single asset-free streaming SDK for arbitrary static SCMESH/SCWORLD pairs.
// node tests/model_reuse.mjs SDK.mjs OUTPUT PREFIX [PREFIX ...]
import assert from "node:assert/strict";
import {execFileSync} from "node:child_process";
import {createHash} from "node:crypto";
import {mkdirSync,readFileSync,writeFileSync} from "node:fs";
import {basename,join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";
const {CHROME_BIN,SCHWARTZ_PLAYWRIGHT}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const [sdk,output,...models]=process.argv.slice(2);
assert(output&&models.length,"Expected SDK, new output directory and at least one asset prefix");
assert.equal(new Set(models.map(s=>basename(s))).size,models.length,"Unique basenames required");
const out=resolve(output),width=768,height=432;
mkdirSync(out,{recursive:false});
const sha=data=>createHash("sha256").update(data).digest("hex");
const program=readFileSync(resolve(sdk)),read=fileURLToPath(new URL("./webgpu_web.mjs",import.meta.url));
const results={sdkSha256:sha(program),sdkBytes:program.length,width,height,models:[]};
async function run({backend,width,height}){
    const check=(v,m)=>{if(!v)throw new Error(m)};
    const {createEngine}=await import("/sdk.mjs"),{readFrame}=await import("/read.mjs");
    const canvas=Object.assign(document.createElement("canvas"),{width,height});
    const e=await createEngine(canvas,0,{backend}),gpu=e.device.gpu;
    try{
        check(backend===e.backend&&!gpu?.adapterInfo?.isFallbackAdapter&&!/swiftshader|llvmpipe|lavapipe|software raster/i.test(e.device.name),
            "Hardware "+backend+" required");
        e.loadLevel(new Uint8Array(await (await fetch("/proxy.scw")).arrayBuffer()));
        check(e.actors.length===1&&e.actors[0][1]===100,"Expected cluster_bench proxy");
        e.quality=2;e.taa=false;
        e.setGeometryBudget({pages:512,bytes:64<<20,triangles:1<<20,errorPx:0,uploads:16,transferBytes:4<<20});
        e.setStreamingBudget("quality");
        if(gpu)e.setGpuGeometry(true);
        e.setGeometryMode(true,false);
        const info=await e.mountGeometry(0,"/model.scmesh");
        const health=()=>{
            const c=e.geometryStats();
            check(!e.device.error&&!c.lastError&&!c.faults,e.device.error?.message||c.lastError||"Page fault");
            check(c.resident<=c.budget.pages&&c.gpuBytes<=c.budget.bytes,"Mesh cache exceeded limit");
            return c;
        };
        function encode(bytes){
            // Transfer the bytes used in the test. A second canvas conversion
            // can introduce single-code differences unrelated to the renderer.
            let data="";
            for(let i=0;i<bytes.length;i+=32768)data+=String.fromCharCode(...bytes.subarray(i,i+32768));
            return btoa(data);
        }
        // Every model uses the generated proxy camera and the same residency rules.
        e.setGeometryBudget({pages:1});
        e.api.rewind_effects();e.reset=true;e.draw(0);
        const [root,start]=await Promise.all([readFrame(e),gpu?e.readGpuGeometry():health()]);
        check(start.triangles>0&&health().resident===1,"No visible root "+JSON.stringify(health()));
        e.setGeometryBudget({pages:512});
        let stable=0,steps=0;
        for(;steps<300;steps++){
            e.draw(0);
            const c=health();
            stable=c.pending||c.requested||c.uploads||c.fallbacks?0:stable+1;
            if(stable>=3)break;
            await gpu?.queue.onSubmittedWorkDone();
            await new Promise(resolve=>setTimeout(resolve,1));
        }
        check(stable>=3,"No convergence "+JSON.stringify(health()));
        const resident=health(),runs=[],refs=[];
        let detail;
        for(const retained of gpu?[false,true]:[false]){
            if(gpu)e.setGeometryResidency(retained);
            e.api.rewind_effects();e.reset=true;
            const view=e.camera.slice();
            const row={retained,triangles:[],uploadBytes:0,hits:0,pixelDifferences:0};
            for(let i=0;i<8;i++){
                e.camera[3]=view[3]+Math.sin(Math.PI*i/7)*0.015;
                e.draw(0);
                const [rgba,g]=await Promise.all([readFrame(e),gpu?e.readGpuGeometry():health()]);
                if(!retained){
                    refs.push(rgba);
                    if(!i)detail=encode(rgba);
                }else{
                    const a=refs[i];
                    for(let k=0;k<a.length;k+=4)
                        row.pixelDifferences+=+(a[k]!==rgba[k]||a[k+1]!==rgba[k+1]||a[k+2]!==rgba[k+2]||a[k+3]!==rgba[k+3]);
                }
                check(g.triangles>0,"Model disappeared");
                row.triangles.push(g.triangles);
                if(gpu){
                    check(g.active&&g.residency.enabled===retained,"GPU path inactive");
                    row.uploadBytes+=g.uploadBytes;
                    row.hits+=+g.residency.reused;
                }
                health();
            }
            e.camera=view;runs.push(row);
        }
        const draws=health();
        check(draws.received===resident.received,"Demand changed during held sequence");
        if(gpu){
            check(!runs[1].pixelDifferences&&String(runs[0].triangles)===String(runs[1].triangles),"Retention changed the image or geometry");
            check(runs[1].hits>0&&runs[1].uploadBytes<runs[0].uploadBytes,"No table reuse");
        }
        return {device:e.device.name,camera:[...e.camera],source:info.triangles,root:start.triangles,initialBytes:info.initialBytes,
            pages:info.pages,resident:resident.resident,meshGpuBytes:resident.gpuBytes,received:draws.received,
            archiveBytes:info.bytes,runs,rootImage:encode(root),detailImage:detail};
    }finally{e.dispose()}
}
const browser=await chromium.launch({executablePath:CHROME_BIN,args:["--enable-unsafe-webgpu","--ignore-gpu-blocklist",
    "--use-angle=vulkan","--enable-gpu","--enable-features=Vulkan","--use-vulkan=native"]});
try{
    results.browser=browser.version();
    for(const prefix of models){
        const name=basename(prefix),archive=readFileSync(prefix+".scmesh"),proxy=readFileSync(prefix+".scw");
        const row={name,archiveSha256:sha(archive),levelSha256:sha(proxy)};
        results.models.push(row);
        for(const backend of ["webgpu","webgl2"]){
            const p=await browser.newPage({viewport:{width,height}}),errors=[];
            p.on("pageerror",e=>errors.push(String(e)));
            await p.route("**/*",route=>{
                const {origin,pathname}=new URL(route.request().url());
                if(origin!=="http://127.0.0.1")return route.abort();
                if(pathname==="/")return route.fulfill({contentType:"text/html",body:"<!doctype html>"});
                if(pathname==="/read.mjs")return route.fulfill({contentType:"text/javascript",path:read});
                if(pathname==="/sdk.mjs")return route.fulfill({contentType:"text/javascript",body:program});
                if(pathname==="/proxy.scw")return route.fulfill({contentType:"application/octet-stream",body:proxy});
                if(pathname!=="/model.scmesh")return route.fulfill({status:404});
                const m=/^bytes=(\d+)-(\d+)$/.exec(route.request().headers().range);
                if(!m||+m[1]>+m[2]||+m[2]>=archive.length)return route.fulfill({status:416});
                const body=archive.subarray(+m[1],+m[2]+1);
                return route.fulfill({status:206,contentType:"application/octet-stream",headers:{
                    "content-range":"bytes "+m[1]+"-"+m[2]+"/"+archive.length,"accept-ranges":"bytes"},body});
            });
            await p.goto("http://127.0.0.1/");
            const {rootImage,detailImage,...data}=await p.evaluate(run,{backend,width,height});
            row[backend]=data;
            for(const [key,base64] of Object.entries({rootImage,detailImage})){
                const bytes=Buffer.from(base64,"base64");
                assert.equal(bytes.length,width*height*4);
                execFileSync("ffmpeg",["-nostdin","-v","error","-f","rawvideo","-s",width+"x"+height,
                    "-pix_fmt","rgba","-i","pipe:0","-frames:v","1","-threads","1",
                    join(out,name+"-"+backend+"-"+key+".png")],{input:bytes});
                data[key+"RgbaSha256"]=sha(bytes);
            }
            assert.deepEqual(errors,[]);
            assert.equal(archive.length,data.archiveBytes);
            console.log(name,backend,data.root,data.runs[0].triangles[0],data.runs.map(r=>r.uploadBytes));
            await p.close();
            writeFileSync(join(out,"models.json"),JSON.stringify(results,null,2)+"\n");
        }
        assert.deepEqual(row.webgpu.camera,row.webgl2.camera);
        assert.equal(row.webgpu.source,row.webgl2.source);
    }
}finally{await browser.close()}
