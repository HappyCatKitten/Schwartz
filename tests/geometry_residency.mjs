// Run node tests/geometry_residency.mjs --hardware [--timings | --groups] [--cove path/to/hosted-scene] [SDK.mjs]
import {chooseMode} from "./render_policy.mjs";
import {execFileSync} from "node:child_process";
import {mkdirSync,mkdtempSync,rmSync,writeFileSync} from "node:fs";
import {tmpdir} from "node:os";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";
import {parseArgs} from "node:util";
const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const root=fileURLToPath(new URL("../",import.meta.url));
const {values:arg,positionals}=parseArgs({allowPositionals:true,options:{
    hardware:{type:"boolean"},groups:{type:"boolean"},timings:{type:"boolean"},cove:{type:"string"},full:{type:"boolean"}}});

async function verify({hardware,timings,cove,groups,evidence}){
    const {readFrame}=await import("/frames.mjs");
    const width=640,height=360;
    const e=cove?film.e:await (await import("/sdk.mjs")).createEngine(
        Object.assign(document.createElement("canvas"),{width,height}),0,{backend:"webgpu"});
    e.canvas.width=width;e.canvas.height=height;
    const {gpu,geometryJobs:jobs}=e.device,queue=gpu.queue;
    const report={device:e.device.name,cases:{},bytesCompared:0};
    const check=(ok,message)=>{if(!ok)throw Error(message)};
    check(!hardware||!(/swiftshader|llvmpipe/i.test(report.device)||gpu.adapterInfo?.isFallbackAdapter),
        "Requested hardware, got "+report.device);
    const errors=[];
    gpu.addEventListener("uncapturederror",event=>errors.push(event.error.message));
    const health=()=>{
        const c=e.geometryStats(),g=e.gpuGeometryStats();
        check(!e.device.error&&!errors.length&&!c.faults&&!c.lastError,e.device.error?.message||errors[0]||c.lastError);
        check(c.resident<=c.budget.pages&&c.gpuBytes<=c.budget.bytes,"Over budget");
        check(g.active&&e.renderGraphStats().active,"Unexpected standalone fallback");
        return c;
    };
    const settle=async()=>{
        for(let i=0,stable=0;i<180;i++){
            e.draw(0);
            const c=health();
            stable=c.pending||c.requested||c.fallbacks||c.uploads?0:stable+1;
            if(stable>=3)return;
            await queue.onSubmittedWorkDone();
            await new Promise(resolve=>setTimeout(resolve,cove?6:0));
        }
        throw Error("Page queue failed to settle");
    };
    const write=GPUQueue.prototype.writeBuffer;
    let sent=0;
    async function readTags(){
        const d=e.device,encoder=gpu.createCommandEncoder();
        const images=[d.textures[8].tex];
        if(d.visibility.active)images.push(d.visibility.ids);
        const blocks=images.map(tex=>{
            const bytesPerRow=Math.ceil(tex.width*(tex.format==="rg32uint"?8:4)/256)*256;
            const buffer=gpu.createBuffer({size:bytesPerRow*tex.height,
                usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
            encoder.copyTextureToBuffer({texture:tex},{buffer,bytesPerRow},[tex.width,tex.height]);
            return buffer;
        });
        queue.submit([encoder.finish()]);
        try{
            await Promise.all(blocks.map(b=>b.mapAsync(GPUMapMode.READ)));
            return blocks.map(b=>new Uint8Array(b.getMappedRange()).slice());
        }finally{for(const b of blocks)b.destroy()}
    }
    async function compare(name,move,n=5){
        const refs=[];
        const runs=[];
        const totalRead=e.geometryStats().totalRead;
        try{
            GPUQueue.prototype.writeBuffer=function(buffer,offset,data,...rest){
                if(/^geometry (views|nodes|batches)$/.test(buffer.label))sent+=data.byteLength;
                return write.call(this,buffer,offset,data,...rest);
            };
            for(const enabled of [false,true]){
                e.setGeometryResidency(enabled);
                e.api.rewind_effects();e.reset=true;
                move(0);
                for(let j=0;j<4;j++)e.draw(0);
                const run={upload:0,hits:0};
                for(let i=0;i<n;i++){
                    move(i);
                    sent=0;
                    e.draw(0);
                    const [color,g,tags]=await Promise.all([readFrame(e),e.readGpuGeometry(),readTags()]);
                    health();
                    check(g.uploadBytes===sent,"Upload accounting "+sent+" != "+g.uploadBytes);
                    check(g.residency.enabled===enabled,"Residency toggle");
                    if(g.residency.reused)run.hits++;
                    const draw=JSON.stringify(g.commands),selection=JSON.stringify(g.nodes);
                    if(!enabled)refs.push({color,draw,selection,tags});
                    else{
                        const b=refs[i];
                        check(color.length===b.color.length&&color.every((v,k)=>v===b.color[k]),name+" changed frame "+i);
                        check(draw===b.draw&&selection===b.selection,name+" changed page selection "+i);
                        check(tags.length===b.tags.length,name+" changed visibility mode");
                        for(const [j,bytes] of tags.entries()){
                            check(bytes.length===b.tags[j].length&&bytes.every((v,k)=>v===b.tags[j][k]),
                                name+" changed motion or triangle IDs "+i);
                            report.bytesCompared+=bytes.length;
                        }
                        report.bytesCompared+=color.length;
                    }
                    // Copy only the final checked image outside timed draws.
                    if(evidence&&i===n-1&&["windward","grid","visibility"].includes(name)){
                        const canvas=Object.assign(document.createElement("canvas"),{width,height});
                        const ctx=canvas.getContext("2d"),im=ctx.createImageData(width,height);
                        im.data.set(color);
                        ctx.putImageData(im,0,0);
                        const side=enabled?"after":"before";
                        (report.images??={})[name+"-"+side]=canvas.toDataURL().split(",")[1];
                    }
                    run.upload+=sent;
                    Object.assign(run,{views:g.views,nodes:g.candidates,batches:g.indirectCalls,pages:g.pages,
                        triangles:g.triangles,occluded:g.occluded});
                }
                runs.push(run);
            }
        }finally{GPUQueue.prototype.writeBuffer=write}
        check(e.geometryStats().totalRead===totalRead,"Unexpected refinement during "+name);
        check(runs[1].hits>0&&runs[1].upload<runs[0].upload,"No reuse "+name+JSON.stringify(runs));
        report.cases[name]={frames:n,runs};
    }
    async function bench(name,move){
        if(!timings)return;
        const series=[];
        for(const enabled of [false,true,true,false]){
            e.setGeometryResidency(enabled);
            const frame=i=>{
                move(i);
                e.draw(0);
            };
            for(let i=0;i<12;i++)frame(i);
            await queue.onSubmittedWorkDone();
            const count=48;
            e.startProfile({capacity:count});
            let hits=0,upload=0;
            for(let i=0;i<count;i++){
                frame(i);
                const g=e.gpuGeometryStats();
                hits+=+g.residency.reused;upload+=g.uploadBytes;
                // Keep the diagnostic timestamp ring bounded without a
                // per-frame wait or a map on the production path.
                if(i%4===3)await queue.onSubmittedWorkDone();
            }
            const {cpu_ms,gpu_ms}=e.stopProfile().metrics;
            const c=health();
            check(!c.pending&&!c.requested,"Unsettled timing "+name);
            series.push({enabled,hits,upload,cpu_ms,gpu_ms});
        }
        report.cases[name].timings=series;
    }
    try{
        let refused=false;
        try{e.setGeometryResidency(1)}catch(error){refused=error instanceof TypeError}
        check(refused&&!e.gpuGeometryStats().residency.enabled,"Expected optional API");
        e.setRenderGraph(true);e.setGpuGeometry(true,true);e.setGeometryResidency(true);
        const fixed=()=>{};
        if(cove){
            check(film.geometry.stats().mounted===6,"Expected six scans");
            for(const t of [5,21]){
                film.seek(t);
                await settle();
                const pose=e.camera.slice();
                const move=i=>{e.camera[0]=pose[0]+.001*Math.sin(i*.22)};
                await compare("cove"+t,move);
                if(t===5)await bench("cove"+t,move);
            }
            return report;
        }
        e.quality=2;e.taa=true;e.setRenderScale(100);
        if(groups){
            const {checkGroups}=await import("/probe.mjs");
            report.cases.groups=await checkGroups(e,health);
            return report;
        }
        e.setGeometryBudget({pages:384,errorPx:1.75,uploads:16});
        await settle();
        await compare("windward",fixed);
        await bench("windward",fixed);
        const count=hardware?512:64,columns=hardware?32:8;
        e.camera=[0,100,28,0,0,60];e.actors=[];
        e.setGeometryBudget({pages:hardware?3550:448,errorPx:0,triangles:16777216,bytes:128<<20,uploads:48});
        for(let i=0;i<count;i++){
            const a=e.createActor(101,[(i%columns-(columns-1)/2)*.75,
                99.63+(Math.floor(i/columns)-(count/columns-1)/2)*.75,0]);
            a.splice(9,10,.68,.74,.72,.56,.11,.08,.72,.08,.54,-1);e.addActor(a);
        }
        const wall=e.createActor(0,[6,100,4]);
        wall.splice(9,10,14,14,.2,.08,.26,.45,.72,.08,.54,-1);e.addActor(wall);
        e.updateActors();e.reset=true;
        await settle();
        const move=i=>{e.camera[0]=.12*Math.sin(i*.15)};
        await compare("grid",move,8);
        await bench("grid",move);
        e.setVisibilityBuffer(true);e.setVisibilityBatching(true);
        await settle();
        await compare("visibility",move);
        check(e.visibilityBufferStats().active,"Expected visibility IDs");
        await bench("visibility",move);
        e.setVisibilityBuffer(false);
        e.setGeometryBudget({pages:2});
        e.camera[0]=0;
        await settle();
        await compare("roots",fixed);
        check(e.gpuGeometryStats().uploadBytes===0,"Unchanged views uploaded");
        const actor=e.actors[12];
        actor[3]+=.11;e.updateActors();e.draw(0);
        const partial=e.gpuGeometryStats();
        check(partial.uploadBytes===32&&partial.residency.changedViews===1,
            "Expected one changed view "+JSON.stringify(partial));
        const trace=e.renderGraphStats().prefix;
        const indirect=trace.find(n=>n.stage==="indirect");
        check(indirect.deps.some(i=>trace[i].stage==="viewUpdate"),"Lost graph upload edge");
        const cut=i=>{e.camera=i%2?[0,100,-14,Math.PI,0,60]:[0,100,14,0,0,60]};
        await compare("cuts",cut,6);
        e.setGeometryMode(true,true);e.draw(0);
        check(e.gpuGeometryStats().uploadBytes===count*32,"Debug flag did not refresh views");
        e.setGeometryMode(true,false);e.draw(0);
        const original=jobs.reuse;
        jobs.reuse=()=>0;
        try{
            e.draw(0);health();
            check(!e.gpuGeometryStats().residency.reused,"Rejected table survived");
        }finally{jobs.reuse=original}
        e.draw(0);
        check(e.gpuGeometryStats().residency.reused,"Lost recovery");
        const reserve=jobs.reserve;
        jobs.reserve=()=>{throw Error("Allocation declined")};
        try{
            e.draw(0);
            check(!e.gpuGeometryStats().active&&e.geometryStats().calls===1,"Missing direct fallback");
        }finally{jobs.reserve=reserve}
        e.draw(0);health();
        check(!e.gpuGeometryStats().residency.reused,"Old table survived fallback");
        e.draw(0);
        const old=(await e.readGpuGeometry()).nodes[0].generation;
        await e.mountGeometry(1,new Uint8Array(await(await fetch("/outcrop.scmesh")).arrayBuffer()));
        e.draw(0);
        const fresh=await e.readGpuGeometry();
        check(fresh.nodes[0].generation!==old&&!fresh.residency.reused,"Stale mount");
        e.camera=[0,100,14,0,0,60];
        const rock=e.actors[0];
        rock.splice(3,3,0,99,0);rock.splice(9,3,3,3,3);
        e.actors=[rock];e.updateActors();
        e.setGeometryBudget({pages:256,errorPx:0,triangles:270000,uploads:8,transferBytes:49152});
        for(const mode of ["feedback","traversal"]){
            e.setGeometryMode(true,false,true);
            e.setGeometryFeedback(mode==="feedback");
            e.setGeometryTraversal(mode==="traversal");
            let reads=0;
            for(let i=0;i<120;i++){
                e.draw(0);
                const c=health(),g=e.gpuGeometryStats();
                if(g[mode].active)reads++;
                if(g.feedback.active)check(!g.residency.reused,"Reused a feedback index");
                if(!c.requested&&!c.pending&&!c.fallbacks&&g.candidates>1)break;
                await queue.onSubmittedWorkDone();
                await new Promise(resolve=>setTimeout(resolve,1));
            }
            await settle();
            const cut=await e.readGpuGeometry();
            check(reads&&cut.residency.reused&&cut.pages===128,"Incomplete "+mode+" cut");
            report.cases[mode]={reads,pages:cut.pages,upload:cut.uploadBytes};
        }
        e.actors=[];e.updateActors();e.draw(0);
        check(!e.gpuGeometryStats().active,"Empty scene remained active");
        return report;
    }finally{e.dispose()}
}

if(arg.groups&&(arg.cove||arg.timings))throw Error("--groups is a separate Windward diagnostic");
const scratch=mkdtempSync(join(tmpdir(),"schwartz-resident-"));
try{
    const sdk=positionals.length?resolve(positionals[0]):join(scratch,"engine.mjs");
    if(!arg.cove&&!positionals.length)execFileSync(PYTHON||"python3",["build.py","--game","games/windward/game.toml",
        "--modules","geometry_residency,geometry_traversal,visibility_buffer,visibility_batching,render_graph,levels,profiling,upscale",
        "--sdk-only","--compact","--sdk",sdk],{cwd:root,stdio:"inherit"});
    const args=["--ignore-gpu-blocklist","--enable-gpu","--use-angle=vulkan",
        "--enable-features=Vulkan","--disable-vulkan-surface","--enable-unsafe-webgpu"];
    if(!arg.hardware)args.push("--enable-unsafe-swiftshader","--use-vulkan=swiftshader");
    const browser=await chromium.launch({executablePath:CHROME_BIN,args});
    try{
        const page=await browser.newPage({viewport:{width:640,height:360}});
        await page.route("http://127.0.0.1/**",r=>{
            const name=new URL(r.request().url()).pathname;
            const file=name==="/sdk.mjs"?sdk:name==="/outcrop.scmesh"?join(root,"games/windward/outcrop.scmesh"):
                name==="/frames.mjs"?join(root,"tests/webgpu_web.mjs"):
                name==="/probe.mjs"?join(root,"tests/showcase/cove_route_probe.mjs"):
                arg.cove&&/^\/chunks\/[a-f0-9]{64}\.bin$/.test(name)?join(arg.cove,name):
                arg.cove&&name==="/"?join(arg.cove,"index.html"):null;
            return r.fulfill({...(file?{path:file}:{body:"<html/>"}),
                headers:{"Cross-Origin-Opener-Policy":"same-origin","Cross-Origin-Embedder-Policy":"require-corp"},
                contentType:name==="/"?"text/html":name.endsWith(".mjs")?"text/javascript":"application/octet-stream"});
        });
        const quality=arg.full?"full":"compact";
        await page.goto("http://127.0.0.1/?capture&backend=webgpu&geometry=stream&raster=hiz&quality="+quality);
        if(arg.cove)await page.waitForFunction(()=>window.film,null,{timeout:90000});
        const folder=process.env.SCHWARTZ_GRAPH_EVIDENCE;
        const report=await page.evaluate(verify,{...arg,evidence:!!folder});
        if(folder&&report.images){
            mkdirSync(folder,{recursive:true});
            for(const [name,value] of Object.entries(report.images))
                writeFileSync(join(folder,"residency-"+name+".png"),Buffer.from(value,"base64"));
            delete report.images;
        }
        for(const sample of Object.values(report.cases))if(sample.timings)
            sample.recommendation=chooseMode(sample.timings);
        console.log(JSON.stringify(report));
    }finally{await browser.close()}
}finally{rmSync(scratch,{recursive:true,force:true})}
