#!/usr/bin/env node
// Compare an unchanged full near tier to streamed cuts at identical poses.
// Serve only the supplied local artifact. Files in the site are never edited.
import assert from "node:assert/strict";
import {createHash} from "node:crypto";
import {createReadStream,readFileSync,statSync,writeFileSync,mkdirSync} from "node:fs";
import {createServer} from "node:http";
import {join,resolve} from "node:path";
import {pathToFileURL} from "node:url";
import {parseArgs} from "node:util";
import {deflateRawSync,inflateRawSync,gzipSync} from "node:zlib";
import {png} from "./rgba.mjs";
import {views} from "./cove_views.mjs";
import {comparePixels,compareEdges,pageDelta} from "./shore_metrics.mjs";

const {values:arg}=parseArgs({options:{
    site:{type:"string",default:"dist/site/scenes/smugglers-cove"},
    out:{type:"string"},save:{type:"string"},hardware:{type:"boolean"},
    width:{type:"string"},samples:{type:"string"},steps:{type:"string"},
    travel:{type:"string"},target:{type:"string"},"control-target":{type:"string"},
    wasm:{type:"string"},control:{type:"string"},diagnose:{type:"boolean"},views:{type:"string"},cases:{type:"string"}
}});
const width=Number(arg.width||(arg.hardware?864:384)),height=Math.round(width*9/16);
const samples=Number(arg.samples||(arg.hardware?16:3)),steps=Number(arg.steps??(arg.diagnose?0:12));
for(const [v,min,max] of [[width,320,1920],[samples,1,64],[steps,0,64]])assert.ok(Number.isInteger(v)&&v>=min&&v<=max);
const travel=Number(arg.travel??1),target=arg.target==null?undefined:Number(arg.target);
assert.ok(travel>0&&travel<=12);
const baseTarget=arg["control-target"]==null?undefined:Number(arg["control-target"]);
for(const value of [baseTarget,target])if(value!==undefined)assert.ok(value>=0&&value<=1);
const names=arg.views?.split(",")??(arg.diagnose?["lagoon"]:views.map(v=>v.name));
const poses=names.map(name=>{const p=views.find(v=>v.name===name);assert.ok(p,"Unknown view "+name);return p;});
const site=resolve(arg.site),html=readFileSync(join(site,"index.html"),"utf8");
const manifest=html.match(/<script id="stage" type="application\/json">(.*?)<\/script>/s)[1];
const {network}=JSON.parse(manifest),slots=network.geometry.models.map(m=>m.slot);
assert.deepEqual(slots,[9,12,15,24,44,46]);
const wasm=arg.wasm?readFileSync(arg.wasm):null;
const control=arg.control?readFileSync(arg.control):null;
for(const item of [wasm,control])if(item)assert.equal(item.readUInt32LE(0),0x6d736100);
const digest=b=>createHash("sha256").update(b).digest("hex");
const cases={
    resident:{resident:true},baseline:{},repeat:{},
    fixed:{candidate:true,...(target===undefined?{}:{budget:{errorPx:target}})},
    half:{candidate:true,budget:{errorPx:.5}},quarter:{candidate:true,budget:{errorPx:.25}},
    root:{budget:{pages:slots.length}},
    zero:{budget:{errorPx:0}},large:{budget:{pages:1024,bytes:128<<20,triangles:6000000}},
    maximum:{budget:{pages:1024,bytes:128<<20,triangles:6000000,errorPx:0}},
    bytes:{budget:{bytes:128<<20}},triangles:{budget:{triangles:6000000}},
    pages:{budget:{pages:1024}},cpu:{cpu:true},
    noSunRef:{resident:true,noSun:true},noSun:{noSun:true},noSunFixed:{noSun:true,candidate:true},
    cliffs:{slots:slots.slice(0,4)},sand:{slots:slots.slice(4)}
};
for(const slot of slots)cases["slot"+slot]={slots:[slot]};
const selected=arg.cases?.split(",")??(arg.diagnose?
    ["resident","baseline","zero","large","maximum","noSunRef","noSun",...slots.map(slot=>"slot"+slot)]:
    ["resident","baseline",...(wasm?["fixed"]:[])]);
assert.equal(selected[0],"resident");
for(const name of selected){
    assert.ok(Object.hasOwn(cases,name),name);
    if(cases[name].candidate)assert.ok(wasm,"Supply --wasm for "+name);
}

function instrument(options){
    let source=html;
    if(options.slots){
        // Keep the five control meshes on their conventional near tier.
        // The extra shared file requests are deliberately unscored.
        const config=JSON.parse(manifest),g=config.network.geometry;
        config.network.full.chunks.push(...g.resident);
        g.models=g.models.filter(row=>options.slots.includes(row.slot));
        for(const row of config.meta.detail)if(row.residentOnly&&!options.slots.includes(row.first))
            row.residentOnly=false;
        source=source.replace(manifest,()=>JSON.stringify(config).replaceAll("<","\\u003c"));
    }
    if(options.candidate||control){
        const marker="payload.wasm = buffers[network.sdk.wasm];";
        assert.ok(source.includes(marker));
        const path=options.candidate?"/candidate.bin":"/control.bin";
        source=source.replace(marker,'payload.wasm = new Uint8Array(await (await fetch("'+path+'")).arrayBuffer());');
    }
    return source;
}

const server=createServer((req,res)=>{
    const url=new URL(req.url,"http://127.0.0.1");
    if(url.pathname==="/"&&selected.includes(url.searchParams.get("trial")))
        return res.writeHead(200,{"Content-Type":"text/html; charset=utf-8"}).end(instrument(cases[url.searchParams.get("trial")]));
    if(url.pathname==="/read.mjs")return res.writeHead(200,{"Content-Type":"text/javascript"})
        .end(readFileSync(new URL("../webgpu_web.mjs",import.meta.url)));
    if(control&&url.pathname==="/control.bin")
        return res.writeHead(200,{"Content-Type":"application/octet-stream"}).end(gzipSync(control));
    if(wasm&&url.pathname==="/candidate.bin")
        return res.writeHead(200,{"Content-Type":"application/octet-stream"}).end(gzipSync(wasm));
    const hash=/^\/chunks\/([a-f0-9]{64})\.bin$/.exec(url.pathname)?.[1];
    if(!hash)return res.writeHead(404).end();
    const file=join(site,"chunks",hash+".bin"),size=statSync(file).size;
    res.writeHead(200,{"Content-Type":"application/octet-stream","Content-Length":size,"Cache-Control":"no-store"});
    createReadStream(file).pipe(res);
});

// Only these two diagnostic arms replace the final direct sun visibility
// with unity. Both retain geometry, light direction, ambient and water.
function suppressSun(){
    const create=GPUDevice.prototype.createShaderModule;
    globalThis.shoreOverride=0;
    GPUDevice.prototype.createShaderModule=function(desc){
        const pattern=/(fn shadowVisibility\([^}]+?[\s\S]*?)return visibility;/;
        if(pattern.test(desc.code)){
            desc={...desc,code:desc.code.replace(pattern,"$1return 1.0 + visibility * 0.0;")};
            globalThis.shoreOverride++;
        }
        return create.call(this,desc);
    };
}

async function setup({width,height,options,travel,baseTarget}){
    if(!window.film)throw Error(document.querySelector("#state").textContent);
    const {e,geometry}=film;
    if(e.backend!=="webgpu")throw Error("A real WebGPU adapter is required");
    if(options.noSun&&globalThis.shoreOverride!==1)throw Error("Missing directional shadow diagnostic");
    e.canvas.width=width;e.canvas.height=height;
    if(!options.candidate&&!options.resident&&baseTarget!==undefined)
        e.setGeometryBudget({errorPx:baseTarget});
    if(options.budget)e.setGeometryBudget(options.budget);
    if(options.cpu)e.setGpuGeometry(false);
    const {readFrame}=await import("/read.mjs");
    const {gpu}=e.device;
    // Read the existing opaque depth attachment after submission. A sample
    // on the nearer side of a 5% drop in reciprocal depth marks an edge.
    const pipeline=await gpu.createComputePipelineAsync({layout:"auto",compute:{
        entryPoint:"edges",module:gpu.createShaderModule({code:`
        @group(0) @binding(0) var z:texture_depth_2d;
        @group(0) @binding(1) var<storage,read_write> flags:array<u32>;
        @compute @workgroup_size(8,8)
        fn edges(@builtin(global_invocation_id) id:vec3u){
            let size=textureDimensions(z);
            if any(id.xy>=size){return;}
            let p=vec2i(id.xy);
            let d=1.0-textureLoad(z,p,0);
            let offsets=array<vec2i,4>(vec2i(-1,0),vec2i(1,0),vec2i(0,-1),vec2i(0,1));
            var edge=false;
            for(var i=0u;i<4u;i++){
                let q=clamp(p+offsets[i],vec2i(0),vec2i(size)-1);
                edge=edge||1.0-textureLoad(z,q,0)<d*0.95;
            }
            flags[id.y*size.x+id.x]=select(0u,1u,edge);
        }`})}});
    const size=width*height*4;
    const mask=gpu.createBuffer({size,usage:GPUBufferUsage.STORAGE|GPUBufferUsage.COPY_SRC});
    const read=gpu.createBuffer({size,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
    async function depthEdges(){
        const scene=e.device.targets[6];
        if(!scene?.depth||scene.width!==width||scene.height!==height)
            throw Error("Unexpected depth target "+JSON.stringify([scene?.width,scene?.height]));
        const encoder=gpu.createCommandEncoder();
        const pass=encoder.beginComputePass();
        pass.setPipeline(pipeline);
        pass.setBindGroup(0,gpu.createBindGroup({layout:pipeline.getBindGroupLayout(0),entries:[
            {binding:0,resource:scene.depth},{binding:1,resource:{buffer:mask}}]}));
        pass.dispatchWorkgroups(Math.ceil(width/8),Math.ceil(height/8));
        pass.end();
        encoder.copyBufferToBuffer(mask,0,read,0,size);
        gpu.queue.submit([encoder.finish()]);
        await read.mapAsync(GPUMapMode.READ);
        const flags=new Uint32Array(read.getMappedRange()),indices=[];
        for(let i=0;i<flags.length;i++)if(flags[i])indices.push(i);
        read.unmap();
        return indices;
    }
    const guard=()=>{
        const s=e.geometryStats(),g=e.gpuGeometryStats?.();
        if(e.device.error||s.faults||s.lastError||s.resident>s.budget.pages||s.gpuBytes>s.budget.bytes||
            g?.rejected||geometry.stats().failures)throw Error("Page queue failed "+JSON.stringify([s,g,e.device.error]));
        return s;
    };
    async function settle(){
        let stable=0;
        for(let i=0;i<180;i++){
            e.draw(0);
            const s=guard();
            stable=s.pending||s.requested||s.uploads||s.fallbacks?0:stable+1;
            if(stable>=3)return;
            await gpu.queue.onSubmittedWorkDone();
            await new Promise(resolve=>setTimeout(resolve,9));
        }
        throw Error("Page queue did not converge");
    }
    let origin;
    const move=t=>{
        // Strafe right and approach along the original view direction.
        const [x,y,z,yaw,pitch,fov]=origin;
        const lateral=0.85*t*travel,forward=1.25*t*travel;
        e.camera=[x+Math.cos(yaw)*lateral+Math.sin(yaw)*forward,y,
            z+Math.sin(yaw)*lateral-Math.cos(yaw)*forward,yaw,pitch,fov];
    };
    window.shore={
        async start({pose,steps}){
            if(pose.eye){
                const {eye,target,fov}=pose;
                const [x,y,z]=target.map((v,i)=>v-eye[i]);
                e.camera=[...eye,Math.atan2(x,-z),Math.atan2(y,Math.hypot(x,z)),fov];
                e.settings[35]=Math.hypot(x,y,z);
                e.settings[36]=0;
                e.updateSettings();
            }else film.seek(pose.time);
            origin=Array.from(e.camera);
            // Settle the starting still before warming the travel path.
            await settle();
        },
        async warm(steps){
            for(let i=1;i<=steps;i++){move(i/steps);await settle();}
            move(0);await settle();
        },
        async frame({t,samples}){
            move(t);
            const before=geometry.stats().fetched;
            if(!t){e.api.rewind_effects();e.reset=true;}
            for(let i=0;i<samples;i++){
                e.draw(0);
                if(i%3===2&&i+1!==samples)await gpu.queue.onSubmittedWorkDone();
            }
            const [bytes,edge,cut]=await Promise.all([readFrame(e),depthEdges(),e.readGpuGeometry()]);
            const s=guard(),traffic=geometry.stats();
            if(s.pending||s.requested||s.uploads||s.fallbacks||traffic.fetched!==before)
                throw Error("Unsettled capture "+JSON.stringify(s));
            const chosen=cut?.nodes.filter(x=>x.selected).map(x=>[x.slot,x.object,x.page].join("/")).sort()??[];
            const {limited,sourceTriangles,gpuBytes,resident,errorPx}=s;
            let rgba="";
            for(let i=0;i<bytes.length;i+=16384)rgba+=String.fromCharCode(...bytes.subarray(i,i+16384));
            return {rgba:btoa(rgba),edge,metrics:{camera:Array.from(e.camera),chosen,limited,errorPx,
                sourceTriangles,triangles:cut?.triangles??s.triangles,gpuBytes,resident,fetched:traffic.fetched}};
        },
        close(){mask.destroy();read.destroy();film.dispose();}
    };
    return {backend:e.backend,device:e.device.name,mounted:geometry.stats().mounted,budget:e.geometryStats().budget};
}

const {CHROME_BIN,SCHWARTZ_PLAYWRIGHT}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const browser=await chromium.launch({executablePath:CHROME_BIN,args:[
    "--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-gpu","--use-angle=vulkan",
    "--enable-features=Vulkan",...(arg.hardware?["--use-vulkan=native"]:
        ["--enable-unsafe-swiftshader","--use-vulkan=swiftshader","--use-webgpu-adapter=swiftshader"])]});
const report={width,height,samples,steps,travel,profile:"full",backend:"webgpu",raster:"gpu",demand:"cpu",
    source:digest(html),control:control?digest(control):null,candidate:wasm?digest(wasm):null,trials:{}};
const errors=[],refs=new Map();
const save=(name,image)=>{
    if(arg.save)writeFileSync(join(arg.save,name+".png"),png(image,width,height));
};
const emit=()=>{if(arg.out)writeFileSync(arg.out,JSON.stringify(report,null,2)+"\n");};
try{
    if(arg.save)mkdirSync(arg.save,{recursive:true});
    await new Promise(done=>server.listen(0,"127.0.0.1",done));
    for(const trial of selected){
        const options=cases[trial];
        const page=await browser.newPage({viewport:{width,height}});
        page.on("pageerror",err=>errors.push(err.message));
        if(options.noSun)await page.addInitScript(suppressSun);
        const url=new URL("http://127.0.0.1:"+server.address().port+"/");
        url.search=new URLSearchParams({capture:"1",backend:"webgpu",quality:"full",trial,
            geometry:options.resident?"resident":"stream",raster:"gpu",demand:"cpu"});
        await page.goto(url.href,{waitUntil:"domcontentloaded"});
        await page.waitForFunction(()=>window.film||document.querySelector("#progress").hidden,null,{timeout:120000});
        const info=await page.evaluate(setup,{width,height,options,travel,baseTarget});
        report.device??=info.device;
        assert.equal(report.device,info.device);
        assert.equal(info.mounted,options.resident?0:(options.slots??slots).length);
        const rows=report.trials[trial]={options,budget:info.budget,results:{}};
        for(const pose of poses){
            await page.evaluate(args=>shore.start(args),{pose,steps});
            let prior=null,worst=null;
            const metrics=[];
            for(let i=0;i<=(steps?steps+1:0);i++){
                if(i===1)await page.evaluate(steps=>shore.warm(steps),steps);
                const t=i>1?(i-1)/steps:0;
                const frame=await page.evaluate(args=>shore.frame(args),{t,samples:t?1:samples});
                const rgba=Buffer.from(frame.rgba,"base64"),stats=frame.metrics;
                assert.equal(rgba.length,width*height*4);
                assert.ok(frame.edge.length>0,"Empty opaque silhouette");
                const key=(options.noSun?"noSun/":"")+pose.name+"/"+i;
                const file=pose.name+"-"+trial;
                if(i===0)save(file,rgba);
                const chosen=stats.chosen;
                if(i>0)delete stats.chosen;
                stats.silhouettePixels=frame.edge.length;
                if(options.resident){
                    refs.set(key,{packed:deflateRawSync(rgba,{level:1}),edge:Uint32Array.from(frame.edge),
                        camera:stats.camera});
                }else{
                    const saved=refs.get(key);
                    assert.ok(saved,"Run corresponding resident arm first");
                    assert.deepEqual(saved.camera,stats.camera);
                    const reference=inflateRawSync(saved.packed);
                    const changed=comparePixels(reference,rgba,width,null,!i&&!!arg.save);
                    const silhouette=compareEdges(saved.edge,frame.edge,width,height,!i&&!!arg.save);
                    stats.error=changed.metrics;
                    stats.silhouette=silhouette.metrics;
                    if(!i){save(file+"-delta",changed.map);save(file+"-edges",silhouette.map);}
                    if(i>1){
                        const delta=comparePixels(reference,rgba,width,prior);
                        stats.temporal=delta.metrics;
                        stats.pages=pageDelta(prior.chosen,chosen);
                        if(options.candidate&&arg.save&&pose.name==="lagoon"&&
                            i-1===report.trials.baseline?.results[pose.name]?.worst?.frame){
                            // Pair the fixed image with the exact preceding
                            // baseline's largest temporal residual.
                            save(file+"-matched",rgba);
                            save(file+"-matched-delta",comparePixels(reference,rgba,width,prior,true).map);
                        }
                        if(!worst||stats.temporal.peak>worst.peak){
                            worst={frame:i-1,...stats.temporal};
                            if(arg.save){
                                save(file+"-motion",rgba);
                                save(file+"-motion-reference",reference);
                                save(file+"-motion-delta",comparePixels(reference,rgba,width,prior,true).map);
                            }
                        }
                    }
                    prior={reference,candidate:rgba,chosen};
                }
                metrics.push(stats);
            }
            const [still,...motion]=metrics;
            rows.results[pose.name]={still,motion,worst};
            console.log(trial,pose.name,JSON.stringify({error:still.error,silhouette:still.silhouette,
                worst,limited:still.limited,triangles:still.triangles,fetched:still.fetched}));
            emit();
        }
        await page.evaluate(()=>shore.close());
        await page.close();
        assert.deepEqual(errors,[]);
    }
    emit();
}finally{
    await browser.close();server.close();
}
