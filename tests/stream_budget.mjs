// See docs/stream_budget.md. Save one telemetry record per simulated frame,
// including camera coordinates. The headless run never produces screenshots.
import assert from "node:assert/strict";
import {createHash} from "node:crypto";
import {readFile,writeFile,mkdir} from "node:fs/promises";
import {createServer} from "node:http";
import {join,resolve} from "node:path";
import {pathToFileURL} from "node:url";
import {parseArgs} from "node:util";
import {tour,view} from "./stream_route.mjs";

async function transitions(sdk,files,slot,width,height){
    const e=await sdk.createEngine({width,height},0,{backend:"webgpu"});
    try{
        for(const invalid of [{gpuBytes:1},{cpuBytes:1},{unrecognized:1},{work:0},
            {priorities:{tiles:0}},{networkBytes:-1},{priorities:{shaders:2}},"high"]){
            assert.throws(()=>e.setStreamingBudget(invalid));
            assert.equal(e.streamingStats(),null);
        }
        e.loadLevel(files.get("/city.scw"));
        e.setStreamingBudget({profile:"constrained",priorities:{lighting:3}});
        await e.mountPartition(files.get("/city.scpart"));
        await e.mountGeometry(slot,files.get("/bezel.scmesh"));
        await e.mountTexture(files.get("/dial.sctex"));
        const limits=[e.partitionStats().budget,e.geometryStats().budget,e.textureStats().budget];
        e.camera=view(47);
        // Keep the event loop busy. Outstanding detail consumes the next
        // frame's network window until the deferred callbacks can run.
        for(let i=0;i<32;i++){
            e.draw(1/60);
            const s=e.streamingStats();
            assert(s.pendingBytes<=s.budget.networkBytes);
            assert(s.peak.work<=s.budget.work);
        }
        const held=e.streamingStats();
        assert(held.pendingBytes>0);
        assert.equal(held.budget.priorities.lighting,3);
        assert.throws(()=>e.setStreamingBudget({networkBytes:0}));
        assert.deepEqual(e.streamingStats(),held);
        await new Promise(resolve=>setImmediate(resolve));
        e.draw(1/60);
        await new Promise(resolve=>setImmediate(resolve));
        const clients=Object.values(held.clients);
        const cpuBytes=clients.reduce((n,c)=>n+c.pinnedCPU,0);
        const gpuBytes=clients.reduce((n,c)=>n+c.pinnedGPU,0);
        const roots={cpuBytes,gpuBytes,work:1,networkBytes:0};
        assert.throws(()=>e.setStreamingBudget({...roots,cpuBytes:cpuBytes-1}));
        assert.throws(()=>e.setStreamingBudget({...roots,gpuBytes:gpuBytes-1}));
        e.setStreamingBudget(roots);
        await assert.rejects(e.mountGeometry(slot+3,files.get("/bezel.scmesh")));
        for(let i=0;i<30;i++){
            e.camera=view(i);
            e.draw(1/60);
            const s=e.streamingStats();
            assert.equal(s.cpuBytes,cpuBytes);
            assert.equal(s.gpuBytes,gpuBytes);
            assert.equal(s.transferBytes,0);
            assert(s.work<=1);
            assert(e.partitionStats().proxies>0&&e.partitionStats().resident===0);
            assert(e.geometryStats().resident===1&&e.geometryStats().calls>0);
            assert.equal(e.textureStats().resident,1);
        }
        e.setStreamingBudget(null);
        assert.equal(e.streamingStats(),null);
        assert.deepEqual([e.partitionStats().budget,e.geometryStats().budget,e.textureStats().budget],limits);
        e.draw(1/60);
        assert(e.partitionStats().pending>0);
    }finally{e.dispose();}
}

const {values:arg}=parseArgs({options:{
    sdk:{type:"string"},dir:{type:"string"},out:{type:"string"},
    width:{type:"string",default:"960"},cpu:{type:"boolean"},hardware:{type:"boolean"}
}});
assert(arg.sdk&&arg.dir&&arg.out,"Supply --sdk, --dir and a fresh --out");
assert(!arg.cpu||!arg.hardware,"Pick headless CPU or real WebGPU");
const width=Number(arg.width),height=width*9/16;
assert(Number.isInteger(height)&&width>=640&&width<=1920);
await mkdir(arg.out);
const slot=Number(await readFile(join(arg.dir,"slot.txt"),"utf8"));
const files=new Map();
for(const name of ["city.scw","city.scpart","bezel.scmesh","dial.sctex"])
    files.set("/"+name,await readFile(join(arg.dir,name)));
for(const name of ["stream_route.mjs","webgpu_web.mjs"])
    files.set("/"+name,await readFile(new URL(name,import.meta.url)));
files.set("/sdk.mjs",await readFile(arg.sdk));
const digest=bytes=>createHash("sha256").update(bytes).digest("hex");
const inputs=Object.fromEntries([...files].map(([name,data])=>[name,digest(data)]));
let ranges=0,bytes=0;
const server=createServer((req,res)=>{
    const data=files.get(req.url);
    const headers={"Cache-Control":"no-store"};
    if(req.url==="/")return res.writeHead(200,{...headers,"Content-Type":"text/html"}).end("<!doctype html>");
    if(!data)return res.writeHead(404).end();
    if(req.url.endsWith(".mjs"))return res.writeHead(200,{...headers,"Content-Type":"text/javascript"}).end(data);
    if(req.url==="/city.scw")return res.writeHead(200,headers).end(data);
    const match=/^bytes=(\d+)-(\d+)$/.exec(req.headers.range??"");
    const start=Number(match?.[1]),end=Number(match?.[2]);
    if(!match||start>end||end>=data.length)return res.writeHead(416).end();
    ranges++;bytes+=end-start+1;
    res.writeHead(206,{...headers,"ETag":'"'+inputs[req.url]+'"',"Accept-Ranges":"bytes",
        "Content-Range":`bytes ${start}-${end}/${data.length}`,"Content-Length":end-start+1});
    res.end(data.subarray(start,end+1));
});
await new Promise(resolve=>server.listen(0,"127.0.0.1",resolve));
const url=`http://127.0.0.1:${server.address().port}/`;

let browser,sdk;
const results={};
try{
    if(arg.cpu){
        globalThis.devicePixelRatio=1;
        sdk=await import(pathToFileURL(resolve(arg.sdk)).href);
        // Keep the entire shipping Rust + host path. Only GPU imports are
        // inert. Record actual atlas dimensions requested by the renderer.
        sdk.Schwartz.prototype.chooseDevice=async function(){
            const d={linkPrograms(){},loadTextures(){},dispose(){}};
            d.imports=new Proxy({
                target(id,w,h){if(id===27)d.atlas=w*h*4;},
                tile_field(w,h,n){d.array=w*h*n*4;}
            },{get:(obj,key)=>obj[key]??(()=>0)});
            this.backend="headless";
            this.device=d;
        };
    }else{
        const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN}=process.env;
        const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
        browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,args:[
            "--ignore-gpu-blocklist","--enable-gpu","--use-angle=vulkan","--disable-vulkan-surface",
            "--enable-features=Vulkan","--enable-unsafe-webgpu",...(arg.hardware?
            ["--use-vulkan=native"]:["--use-vulkan=swiftshader","--enable-unsafe-swiftshader","--use-webgpu-adapter=swiftshader"])
        ]});
    }
    if(arg.cpu)await transitions(sdk,files,slot,width,height);
    for(const profile of arg.cpu?[null,"quality","constrained"]:["quality","constrained"]){
        ranges=0;bytes=0;
        const options={url,profile,width,height,slot};
        const name=profile??"independent";
        let result;
        if(arg.cpu){
            result=await tour(sdk,options);
        }else{
            const page=await browser.newPage({viewport:{width,height}});
            const errors=[];
            page.on("pageerror",e=>errors.push(e.message));
            await page.goto(url);
            result=await page.evaluate(async opts=>{
                const {tour}=await import("/stream_route.mjs");
                const {readFrame}=await import("/webgpu_web.mjs");
                return tour(await import("/sdk.mjs"),opts,readFrame);
            },options);
            await page.close();
            assert.deepEqual(errors,[]);
            if(arg.hardware)assert(!/swiftshader|llvmpipe|software/i.test(result.device),"Software adapter");
        }
        assert.equal(result.received,bytes+files.get("/city.scw").length,"Reader vs HTTP accounting");
        result.ranges=ranges;
        result.photos={};
        for(const [frame,base64] of Object.entries(result.images)){
            const image=Buffer.from(base64,"base64"),file=name+"-"+frame+".png";
            result.photos[file]=digest(image);
            await writeFile(join(arg.out,file),image);
        }
        delete result.images;
        results[name]=result;
        console.log(name,result.device,result.received,result.stats?.peak,result.first);
    }
    const {independent,quality,constrained}=results;
    if(independent){
        assert.deepEqual(independent.frames.map(f=>f.state),quality.frames.map(f=>f.state));
        assert.equal(independent.received,quality.received);
    }
    assert.deepEqual(quality.frames.map(f=>f.camera),constrained.frames.map(f=>f.camera));
    assert(constrained.stats.peak.gpuBytes<quality.stats.peak.gpuBytes);
    assert(constrained.stats.peak.transferBytes<quality.stats.peak.transferBytes);
    const report={width,height,slot,inputs,mode:arg.cpu?"headless":browser.version(),
        columns:{state:["mainTriangles","cells","proxies","fallbackCells","pages","triangles",
        "tiles","fallbackTiles","lightUpdates","drawnShadows","shadowPages"],
        usage:["cpuBytes","gpuBytes","pendingBytes","transferBytes","work"]},results};
    await writeFile(join(arg.out,"results.json"),JSON.stringify(report,null,2)+"\n");
}finally{
    await browser?.close();
    server.close();
    server.closeAllConnections();
}
