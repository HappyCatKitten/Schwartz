#!/usr/bin/env node
// Run against a local, six-scan Cove build with geometry_traversal,
// geometry_residency and render_graph. No network assets are fetched.
import assert from "node:assert/strict";
import {createReadStream,readFileSync,statSync,writeFileSync,mkdirSync} from "node:fs";
import {createServer} from "node:http";
import {join,resolve} from "node:path";
import {pathToFileURL} from "node:url";
import {parseArgs} from "node:util";
import {createHash} from "node:crypto";
import {png} from "./rgba.mjs";

const {values:arg}=parseArgs({options:{
    site:{type:"string",default:"dist/site/scenes/smugglers-cove"},
    out:{type:"string"},save:{type:"string"},hardware:{type:"boolean"},width:{type:"string"},
    profile:{type:"string",default:"full"},hz:{type:"string"}
}});
const width=Number(arg.width||(arg.hardware?640:384)),height=Math.round(width*9/16);
const hz=Number(arg.hz||(arg.hardware?4:1));
assert.ok(["compact","full"].includes(arg.profile));
assert.ok(Number.isInteger(width)&&width>=320&&width<=1920);
assert.ok(Number.isInteger(hz)&&hz>=1&&hz<=60);
const site=resolve(arg.site),html=readFileSync(join(site,"index.html"),"utf8");
const {network,meta}=JSON.parse(html.match(/<script id="stage" type="application\/json">(.*?)<\/script>/s)[1]);
const roots=network.geometry.models.length;
assert.equal(roots,6,"Use the six-scan --sand --geometry package");
const server=createServer((req,res)=>{
    const path=req.url.split("?")[0];
    if(path==="/")return res.writeHead(200,{"Content-Type":"text/html; charset=utf-8"}).end(html);
    const script={"/probe.mjs":"./cove_route_probe.mjs","/read.mjs":"../webgpu_web.mjs"}[path];
    if(script)return res.writeHead(200,{"Content-Type":"text/javascript"})
        .end(readFileSync(new URL(script,import.meta.url)));
    const hash=/^\/chunks\/([a-f0-9]{64})\.bin$/.exec(path)?.[1];
    if(!hash)return res.writeHead(404).end();
    const file=join(site,"chunks",hash+".bin");
    try{
        const size=statSync(file).size;
        res.writeHead(200,{"Content-Type":"application/octet-stream","Content-Length":size,"Cache-Control":"no-store"});
        createReadStream(file).on("error",()=>res.destroy()).pipe(res);
    }catch{res.writeHead(404).end()}
});

async function tour({width,height,roots,hz,hardware,save}){
    const {makeProbe,checkCut}=await import("/probe.mjs");
    const {readFrame}=await import("/read.mjs");
    const {e,geometry,duration,step}=window.film;
    const require=(ok,why)=>{if(!ok)throw Error(why)};
    const {gpu}=e.device;
    require(e.backend==="webgpu"&&gpu,"WebGPU unavailable");
    require(!hardware||!(/swiftshader|llvmpipe/i.test(e.device.name)||gpu.adapterInfo?.isFallbackAdapter),
        "Hardware unavailable");
    require(geometry.stats().mounted===roots&&duration===8*step,"Incomplete six-scan tour");
    const failures=[];
    gpu.addEventListener("uncapturederror",event=>failures.push(event.error.message));
    const health=()=>{
        const c=e.geometryStats(),g=e.gpuGeometryStats();
        require(!e.device.error&&!failures.length&&!c.faults&&!c.lastError&&!g.rejected&&
            !g.traversal.error&&!geometry.stats().failures,
            "Renderer error "+JSON.stringify([e.device.error?.message,failures,c.lastError,g.reason,g.traversal.error]));
        return c;
    };
    const budget=health().budget;
    e.canvas.width=width;e.canvas.height=height;e.setRenderScale(100);
    e.setRenderGraph(true);e.setGpuGeometry(true,true);e.setGeometryResidency(true);
    e.setGeometryTraversal(true,true);
    require(e.gpuGeometryStats().traversal.grouped,"Rebuild the hosted SDK with grouped traversal");
    e.setGeometryMode(true,false,true);
    e.setGeometryBudget({pages:roots});
    film.seek(0);
    const probe=await makeProbe(e);
    const data={device:e.device.name,width:probe.width,height:probe.height,layers:probe.attachments,
        duration,step,hz,roots,budget,passes:{}};
    const look=([x,y,z],[a,b,c],fov)=>[x,y,z,Math.atan2(a-x,z-c),Math.atan2(b-y,Math.hypot(a-x,c-z)),fov];
    const poses=[
        look([-260,8,-240],[-263,2,-251],46),look([147,5,-99],[144,1.3,-104],54),
        look([-246,7,-273],[-246,2,-263],51),look([150,6,-85],[152,1.7,-95],53)
    ];
    try{
        for(const pressure of [true,false]){
            const name=pressure?"pressure":"stream";
            const stats=data.passes[name]={frames:0,inspected:0,checkedPixels:0,covered:0,changedPixels:0,
                tourFrames:0,reversed:0,teleports:0,depthFrames:0,parallelFrames:0,instanceFrames:0,
                revealed:0,blockedInstances:0,skippedDepthTests:0,roots:0,occluded:0,selected:0,
                maxResident:0,maxBytes:0,maxDepth:0,maxCandidates:0,tableHits:0,activeShots:Array(8).fill(0),rows:[]};
            let lastHidden=new Set();
            async function sample(tag,draw){
                draw();
                const c=health();
                const [cut,result]=await Promise.all([e.readGpuGeometry(),probe.read()]);
                const g=e.gpuGeometryStats();
                require(!!cut===!!result&&!!cut===g.active,"Missing diagnostic frame at "+tag);
                const tree=checkCut(cut,c,pressure?roots:0);
                stats.frames++;stats.maxResident=Math.max(stats.maxResident,c.resident);
                stats.maxBytes=Math.max(stats.maxBytes,c.gpuBytes);
                stats.maxDepth=Math.max(stats.maxDepth,tree.depth);
                stats.maxCandidates=Math.max(stats.maxCandidates,g.candidates);
                if(cut&&tag.startsWith("tour-"))stats.activeShots[Math.floor(Number(tag.slice(5))/(step*hz))]++;
                const visible=new Set(tree.selected);
                stats.revealed+=[...visible].filter(key=>lastHidden.has(key)).length;
                lastHidden=new Set(tree.blocked.filter(key=>!visible.has(key)));
                const row=[tag,c.resident,c.pending,tree.roots,tree.depth,tree.visible,tree.selected.length,
                    tree.blocked.length,cut?.traversal.blockedInstances??0];
                stats.rows.push(row);
                if(!cut)return;
                require(cut.frame===g.frame&&cut.traversal.grouped,"Stale command readback");
                const changed=result.changed.reduce((a,b)=>a+b,0);
                require(!changed,"Visibility changed at "+name+"/"+tag+" "+JSON.stringify([result,row]));
                stats.inspected++;stats.changedPixels+=changed;
                stats.checkedPixels+=probe.width*probe.height;stats.covered+=result.covered;
                stats.roots+=tree.roots;stats.occluded+=tree.blocked.length;stats.selected+=tree.selected.length;
                stats.depthFrames+=+cut.depthActive;
                stats.parallelFrames+=+cut.traversal.parallelAssembly;
                stats.instanceFrames+=+cut.traversal.instanceDepth;
                stats.blockedInstances+=cut.traversal.blockedInstances;
                stats.skippedDepthTests+=cut.traversal.skippedDepthTests;
                stats.tableHits+=+cut.residency.reused;
                if(cut.traversal.instanceDepth){
                    const prefix=e.renderGraphStats().prefix;
                    const i=prefix.findIndex(n=>n.stage==="instanceDepth");
                    require(i>=0&&prefix.find(n=>n.stage==="occlusion").deps.includes(i),"Missing root depth edge");
                }
            }
            e.setGeometryMode(true,false,true);
            // Restore the exact budget chosen by mesh_pages.js, including
            // separate Compact and Full targets from the hosted metadata.
            e.setGeometryBudget(pressure?{pages:roots}:budget);
            probe.forceRoots=pressure;
            stats.reference=pressure?"all-admitted-roots":"scalar-before-depth";
            const networkStart=geometry.stats();
            e.api.rewind_effects();
            for(let i=0;i<duration*hz;i++){
                await sample("tour-"+i,()=>i?film.draw(1/hz):film.seek(0));
                stats.tourFrames++;
            }
            // Rotate across the beach and reverse without clearing demand.
            // Burst between distant cuts with no settle or preparatory draw.
            for(let i=0;i<=32;i++){
                const turn=1-Math.abs(16-i)/16;
                await sample("pan-"+i,()=>{
                    e.camera=poses[0].slice();e.camera[3]-=1.6*turn;e.camera[4]-=.78*turn;
                    e.draw(0);
                });
                if(i>16)stats.reversed++;
            }
            for(const reset of [false,true])for(const i of [1,2,3,0]){
                await sample((reset?"cut-":"jump-")+i,()=>{
                    e.camera=poses[i].slice();
                    if(reset)e.reset=true;
                    e.draw(0);
                });
                stats.teleports++;
            }
            // External page uploads usually happen between draw calls.
            // Count transfers at the showcase's compressed chunk reader,
            // leaving an explicit pending count if replies are still in flight.
            const networkEnd=geometry.stats();
            stats.pending=health().pending;
            stats.requests=networkEnd.requests-networkStart.requests;
            stats.detailBytes=networkEnd.detailBytes-networkStart.detailBytes;
            stats.ordinaryFrames=stats.frames-stats.inspected;
            stats.attachmentComparisons=stats.checkedPixels*probe.attachments;
            require(stats.inspected>0&&stats.depthFrames>0&&stats.covered>0&&stats.selected>0,
                "Empty visibility test "+name);
            require(pressure?stats.maxResident===roots&&stats.maxDepth===0:stats.maxDepth>0,
                "Unexpected level of detail "+name);
        }
    }finally{probe.dispose()}
    // Produce readable, matched final images as well as the per-frame solid
    // comparison. The root-only cap fixes residency across the two launches.
    data.stills={};
    if(save)for(const [name,time] of [["jetty",5],["lagoon",21]]){
        e.setGeometryMode(true,false,true);e.setGeometryBudget({pages:roots});
        for(const grouped of [false,true]){
            e.setGpuGeometry(true,grouped);e.setGeometryTraversal(true,grouped);
            e.api.rewind_effects();film.seek(time);
            for(let i=0;i<7;i++)film.draw(0);
            const bytes=await readFrame(e);
            health();
            let raw="";
            for(let i=0;i<bytes.length;i+=16384)raw+=String.fromCharCode(...bytes.subarray(i,i+16384));
            data.stills[name+"-"+(grouped?"after":"before")]=btoa(raw);
        }
    }
    data.fields=["pose","resident","pending","roots","maxDepth","selectedOrHidden","selected","occluded","blockedInstances"];
    return data;
}

const {CHROME_BIN,SCHWARTZ_PLAYWRIGHT}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,args:[
    "--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-gpu","--use-angle=vulkan",
    "--enable-features=Vulkan",...(arg.hardware?["--use-vulkan=native"]:
        ["--enable-unsafe-swiftshader","--use-vulkan=swiftshader","--use-webgpu-adapter=swiftshader"])]});
try{
    await new Promise(done=>server.listen(0,"127.0.0.1",done));
    const errors=[];
    const page=await browser.newPage({viewport:{width,height}});
    page.on("pageerror",err=>errors.push(err.message));
    const url=new URL("http://127.0.0.1:"+server.address().port+"/");
    url.search=new URLSearchParams({capture:"1",backend:"webgpu",quality:arg.profile,
        geometry:"stream",raster:"hiz",demand:"traversal"});
    await page.goto(url.href,{waitUntil:"domcontentloaded"});
    await page.waitForFunction(()=>window.film||document.querySelector("#progress")?.hidden,null,{timeout:120000});
    const failure=await page.evaluate(()=>window.film?null:document.querySelector("#state")?.textContent);
    assert.ok(!failure,failure);
    const report=await page.evaluate(tour,{width,height,roots,hz,hardware:arg.hardware,save:!!arg.save});
    assert.deepEqual(errors,[]);
    report.profile=arg.profile;
    const fine=meta.geometryError??1.25;
    assert.equal(report.budget.errorPx,arg.profile==="compact"?2*fine:meta.fullGeometryError??fine,
        "Player failed to apply the hosted geometry target");
    if(arg.save){
        mkdirSync(arg.save,{recursive:true});
        for(const [name,image] of Object.entries(report.stills)){
            const rgba=Buffer.from(image,"base64");
            writeFileSync(join(arg.save,name+".png"),png(rgba,width,height));
            report.stills[name]=createHash("sha256").update(rgba).digest("hex");
        }
        for(const name of ["jetty","lagoon"])
            assert.equal(report.stills[name+"-before"],report.stills[name+"-after"],"Primary colour changed at "+name);
    }
    if(arg.out)writeFileSync(arg.out,JSON.stringify(report,null,2)+"\n");
    for(const pass of Object.values(report.passes))delete pass.rows;
    console.log(JSON.stringify(report));
}finally{await browser.close();server.close()}
