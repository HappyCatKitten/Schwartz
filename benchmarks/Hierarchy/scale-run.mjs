// Called inside the browser, or with inert GPU imports in the CPU preflight.
import {district,place,pose,series,summarize,validate} from "./scale-scene.mjs";
const check=(condition,message)=>{if(!condition)throw Error(message);};
const sum=items=>items.reduce((a,b)=>a+b,0);
const w=960,h=540;
const next=()=>new Promise(resolve=>setTimeout(resolve,0));

async function screenIds(e,count){
    const {gpu,textures}=e.device;
    const texture=textures[8].tex;
    const {width:w,height:h}=e.canvas;
    check(w%64===0,"Unaligned tag width");
    check(texture.width===w&&texture.height===h,"Unexpected tag dimensions");
    const buffer=gpu.createBuffer({size:w*h*4,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
    try{
        const encoder=gpu.createCommandEncoder();
        encoder.copyTextureToBuffer({texture},{buffer,bytesPerRow:4*w},[w,h]);
        gpu.queue.submit([encoder.finish()]);
        await buffer.mapAsync(GPUMapMode.READ);
        const words=new Uint32Array(buffer.getMappedRange());
        const ids=new Set();
        let pixels=0,detailPixels=0,proxyPixels=0;
        for(const word of words){
            const id=word&65535;
            if(id>0&&id<=count){pixels++;ids.add(id);}
            if(id===60005)detailPixels++;
            if(id===60006)proxyPixels++;
        }
        check(ids.size>0&&pixels>=ids.size,"Empty virtual surface");
        return {visible:ids.size,pixels,detailPixels,proxyPixels};
    }finally{buffer.destroy();}
}

async function evidence(e,count,readFrame){
    const images={};
    const shot=async label=>{
        e.api.rewind_effects();
        e.draw(0);
        const pixels=readFrame(e);
        const ids=await screenIds(e,count);
        const selected=await e.readGpuGeometry();
        images[label]=(await pixels).toBase64();
        check(selected?.active&&selected.triangles>0,"No virtual draw for "+label);
        return {...ids,triangles:selected.triangles};
    };
    const streamed=await shot("streamed");
    const triangles=e.geometryStats().budget.triangles;
    e.setGeometryBudget({triangles:1}); // Always keep each admitted root.
    const roots=await shot("roots");
    e.setGeometryBudget({triangles});
    check(roots.visible===streamed.visible&&streamed.triangles>roots.triangles,"Expected matched refinement");
    return {streamed,roots,images};
}

export async function measure(sdk,manifest,options,readFrame){
    const {profile,seriesName,origin,quick}=options,hardware=!!readFrame;
    const canvas=hardware?document.createElement("canvas"):{};
    Object.assign(canvas,{width:w,height:h});
    const e=await sdk.createEngine(canvas,0,{backend:"webgpu"});
    const d=e.device,gpu=d.gpu;
    const errors=[];
    gpu?.addEventListener("uncapturederror",event=>errors.push(event.error.message));
    const present=()=>gpu?gpu.queue.onSubmittedWorkDone():Promise.resolve();
    const mounts=[],rows=[],images={};
    const reader=async name=>name.endsWith(".scw")?
        new Uint8Array(await(await fetch(origin+name)).arrayBuffer()):origin+name;
    const growing=seriesName==="district";
    let refused;
    try{
        if(hardware)check(!gpu.adapterInfo?.isFallbackAdapter&&!/swiftshader|llvmpipe|lavapipe|software/i.test(d.name),
            "Need a physical WebGPU adapter, got "+d.name);
        const city=await district(e,profile,reader);
        check(!e.actors.length,"Expected all district actors in the partition");
        const budget=e.streamingProfile(profile);
        const steps=quick?(growing?[1,24]:[64,4096]):series[seriesName];
        for(const requested of steps){
            const mountedAt=performance.now();
            const required=growing?requested:1;
            for(let i=mounts.length;i<required;i++){
                const asset=manifest.assets[i];
                let info;
                try{info=await e.mountGeometry(asset.slot,await reader(asset.file));}
                catch(error){
                    const pinned=sum(manifest.assets.slice(0,i).map(a=>a.rootBytes));
                    // A generic load error is never evidence of a budget limit.
                    // Check the uploader’s pinned GPU payload against the exact
                    // decoded vertex and index bytes of the refused root.
                    if(!/insufficient geometry budget/.test(error.message)||
                       pinned+asset.rootBytes<=budget.gpuBytes)throw error;
                    refused={at:i+1,pinned,addition:asset.rootBytes,limit:budget.gpuBytes,
                        initialBytes:asset.initialBytes};
                    break;
                }
                check(info.triangles===asset.triangles&&info.initialBytes===asset.initialBytes&&
                    info.initialBytes<info.bytes,"Mesh directory disagrees with source manifest");
                mounts.push(info);
            }
            const count=growing?mounts.length:requested;
            check(count>0&&!rows.some(row=>row.count===count),"No capacity for another stage");
            place(e,manifest,seriesName,count);
            const setupMs=performance.now()-mountedAt;
            // Each station keeps the previous station's cache. Time all draws
            // that drive demand, including the first one after the new root set.
            const loading=[],warm=[],submit=[],rounds=[];
            const sentAtStart=e.geometryStats().received+e.partitionStats().received;
            let last,stable=0;
            const traversalStart=e.gpuGeometryStats().traversal?.totalBytes??0;
            for(let i=0;i<480;i++){
                const start=performance.now();
                e.draw(0);
                const fence=present();
                // Sample Rust's closed tick before yielding. HTTP completion may
                // install another page while the GPU drains this same draw.
                last=validate(e);
                await fence;
                loading.push(performance.now()-start);
                const {mesh:g,world:c}=last;
                const t=e.gpuGeometryStats().traversal;
                const pending=g.pending||g.requested||g.uploads||c.pending||c.requested||c.loaded||
                    t?.waiting||(t?.inFlight&&!t?.completed);
                stable=pending?0:stable+1;
                if(stable>=5)break;
                if(i===479)throw Error("Did not settle "+seriesName+" "+count+" "+JSON.stringify({g,c,t}));
                await next();
            }
            const settleMs=performance.now()-mountedAt-setupMs;
            // Serial latency of a complete host draw and its GPU queue fence.
            // Every diagnostic readback is outside this timing interval.
            const readyBytes=last.mesh.received+last.world.received;
            for(let round=0;round<(quick?1:3);round++){
                const first=warm.length;
                for(let i=0;i<(quick?4:32);i++){
                    const start=performance.now();
                    e.draw(0);
                    submit.push(performance.now()-start);
                    await present();
                    warm.push(performance.now()-start);
                    last=validate(e);
                }
                check(last.mesh.received+last.world.received===readyBytes,
                    "Network growth during held measurements at "+count);
                rounds.push(summarize(warm.slice(first)));
            }
            const {mesh:g,world:c,s}=last;
            if(refused)check(s.clients.geometry.pinnedGPU===refused.pinned,"Inconsistent root payload");
            check(g.models===mounts.length&&g.instances===count&&g.triangles>0&&
                c.resident>0&&c.proxies>0,"Missing resident geometry at "+count+" "+JSON.stringify({g,c}));
            check(!g.pending&&!c.pending&&!g.requested&&!c.requested,"Unsettled warm path");
            const unique=sum(mounts.map(x=>x.triangles));
            const source=growing?unique:count*unique;
            check(source===g.sourceTriangles,"Source placement count mismatch");
            const record={count,uniqueMeshes:g.models,uniqueTriangles:unique,sourceTriangles:source,
                submittedLimit:g.triangles,admissionLimited:g.limited,errorPx:g.errorPx,
                cells:c.resident,detailActors:c.actors,proxies:c.proxies,decodedCells:c.bytes,
                cellBytes:c.received,cellReads:c.reads,meshBytes:g.received,meshReads:g.reads,
                meshInitial:sum(mounts.map(x=>x.initialBytes)),pages:g.resident,meshGPU:g.gpuBytes,
                rootGPU:s.clients.geometry.pinnedGPU,evictions:g.totalEvictions,
                cpu:s.cpuBytes,gpu:s.gpuBytes,peak:s.peak,wasmBytes:e.api.memory.buffer.byteLength,
                detailGrowth:readyBytes-sentAtStart,settleFrames:loading.length};
            if(hardware){
                const result=await e.readGpuGeometry();
                check(result?.active&&result.triangles>0&&result.triangleLimit===g.triangles,
                    "No valid GPU selection at "+count+" "+JSON.stringify(e.gpuGeometryStats()));
                const t=result.traversal;
                check(!t.error&&t.grouped,"GPU traversal disabled or invalid");
                const owners=new Set(result.nodes.filter(n=>n.selected).map(n=>n.object));
                const tags=await screenIds(e,count);
                check(owners.size>=tags.visible&&owners.size<=count,"Unexpected actor masks");
                const primary=e.stats[4]-g.triangles+result.triangles;
                check(primary>=result.triangles,"Invalid primary workload");
                Object.assign(record,tags,{selectedInstances:owners.size,drawn:result.triangles,primary,
                    selectedPages:result.pages,culled:result.culled,occluded:result.occluded,
                    candidates:result.candidates,indirectCalls:result.indirectCalls,
                    traversal:{active:t.active,reused:t.reused,fallback:t.fallback,fallbacks:t.fallbacks,
                        proposals:t.proposed,views:t.views,bytes:t.totalBytes-traversalStart,
                        workspace:t.workspaceBytes,grouped:t.grouped},
                    workspace:result.workspaceBytes,setupMs,settleMs,
                    serial:summarize(warm),rounds,cpuSubmit:summarize(submit),loading:summarize(loading),
                    timings:{warm,submit,loading}});
                if(growing&&count===24){
                    const proof=await evidence(e,count,readFrame);
                    record.proof={roots:proof.roots,streamed:proof.streamed};
                    Object.assign(images,proof.images);
                }else if(count===steps.at(-1)||refused){
                    e.api.rewind_effects();
                    e.draw(0);
                    images.largest=(await readFrame(e)).toBase64();
                }
            }
            rows.push(record);
            if(refused)break;
        }
        await present();
        check(!errors.length&&!d.error,errors[0]||d.error?.message);
        const last=validate(e);
        return {hardware,adapter:d.name,pose,profile,seriesName,width:w,height:h,budget,city,rows,images,refused,
            readerBytes:last.mesh.received+last.world.received+(refused?.initialBytes??0)};
    }finally{e.dispose();}
}

// Separate high-resolution artwork pass. A fresh engine, matching temporal
// samples and a complete range drain keep this out of the measured series.
export async function gallery(sdk,manifest,{origin},readFrame){
    const width=1920,height=1080,frames=24,count=24;
    const canvas=Object.assign(document.createElement("canvas"),{width,height});
    const e=await sdk.createEngine(canvas,0,{backend:"webgpu"});
    const {gpu,name:adapter}=e.device;
    const images={},proof={},errors=[];
    gpu.addEventListener("uncapturederror",event=>errors.push(event.error.message));
    try{
        check(!gpu.adapterInfo?.isFallbackAdapter&&!/swiftshader|llvmpipe|lavapipe|software/i.test(adapter),
            "Physical WebGPU adapter required for the gallery");
        await district(e,"quality",async name=>name.endsWith(".scw")?
            new Uint8Array(await(await fetch(origin+name)).arrayBuffer()):origin+name);
        for(const asset of manifest.assets.slice(0,count))await e.mountGeometry(asset.slot,origin+asset.file);
        place(e,manifest,"district",count);
        e.quality=3;
        e.taa=true;
        for(const [label,triangles] of [["roots",1],["streamed",2000000]]){
            e.setGeometryBudget({triangles,errorPx:0});
            let stable=0;
            for(let i=0;i<200&&stable<8;i++){
                e.draw(0);
                const {mesh:g,world:c}=validate(e);
                stable=g.requested||g.pending||g.uploads||c.pending||c.requested||c.loaded?0:stable+1;
                await gpu.queue.onSubmittedWorkDone();
                await next();
            }
            check(stable>=8,"Gallery frame did not settle");
            e.api.rewind_effects();
            e.reset=true;
            for(let i=1;i<frames;i++){
                e.draw(0);
                await gpu.queue.onSubmittedWorkDone();
            }
            e.draw(0);
            const shot=readFrame(e);
            const tags=await screenIds(e,count),selected=await e.readGpuGeometry();
            check(tags.visible===count&&selected?.active&&selected.triangles>0,"Incomplete gallery shot");
            images[label]=(await shot).toBase64();
            proof[label]={...tags,triangles:selected.triangles};
        }
        check(proof.streamed.triangles>proof.roots.triangles,"Gallery refinement inactive");
        check(!errors.length&&!e.device.error,errors[0]||e.device.error?.message);
        const {mesh,world}=validate(e);
        return {adapter,width,height,frames,count,pose,images,proof,readerBytes:mesh.received+world.received};
    }finally{e.dispose();}
}
