// A file-like SCMESH reader for static hosts with no byte-range guarantee.
// The header, directory and pinned page share one fetch. Only in-flight
// refinements are held here. Rust owns residency, retries and eviction.
function meshPageSource(parts,traffic,refresh){
    const offsets=[0],pending=new Map();
    for(const [hash,n,raw] of parts){
        if(!/^[a-f0-9]{64}$/.test(hash)||![n,raw].every(v=>Number.isSafeInteger(v)&&v>0&&v<=16*1024*1024))
            throw new Error("Invalid mesh page manifest.");
        offsets.push(offsets.at(-1)+raw);
    }
    async function exact(stream,size){
        const body=stream.getReader(),out=new Uint8Array(size);
        let cursor=0;
        for(;;){
            const {done,value}=await body.read();
            if(done)break;
            if(cursor+value.length>size){
                await body.cancel();
                throw new Error("Oversized mesh page.");
            }
            out.set(value,cursor);cursor+=value.length;
        }
        if(cursor!==size)throw new Error("Incomplete mesh page.");
        return out;
    }
    async function load(index,signal){
        const [hash,n,raw]=parts[index];
        const control=new AbortController(),cancel=()=>control.abort();
        signal.throwIfAborted();
        signal.addEventListener("abort",cancel,{once:true});
        const timer=setTimeout(cancel,15000);
        try{
            traffic.requests++;
            const response=await fetch("./chunks/"+hash+".bin",{signal:control.signal});
            if(!response.ok||!response.body){
                await response.body?.cancel();
                throw new Error("Mesh page unavailable ("+response.status+").");
            }
            const bytes=await exact(response.body,n);
            traffic.fetched+=n;
            if(!index)traffic.rootBytes+=n;
            if(crypto.subtle){
                const digest=new Uint8Array(await crypto.subtle.digest("SHA-256",bytes));
                if(Array.from(digest,b=>b.toString(16).padStart(2,"0")).join("")!==hash)
                    throw new Error("Mesh page checksum mismatch.");
            }
            return await exact(new Blob([bytes]).stream().pipeThrough(new DecompressionStream("gzip")),raw);
        }finally{
            clearTimeout(timer);
            signal.removeEventListener("abort",cancel);
            if(index)pending.delete(index);
            if(!signal.aborted)refresh();
        }
    }
    return {size:offsets.at(-1),async read(start,n,signal){
        // The SDK may combine several consecutive siblings into one read.
        const end=start+n,out=new Uint8Array(n),jobs=[];
        for(let i=0;i<parts.length&&offsets[i]<end;i++){
            const offset=offsets[i],stop=offsets[i+1];
            if(stop<=start)continue;
            if(!pending.has(i))pending.set(i,load(i,signal));
            jobs.push(pending.get(i).then(data=>{
                const from=Math.max(start,offset);
                out.set(data.subarray(from-offset,Math.min(end,stop)-offset),from-start);
            }));
        }
        await Promise.all(jobs);
        if(end>=offsets[1])pending.delete(0);
        return out;
    }};
}

async function mountTourGeometry(engine,geometry,compact,blobs,refresh,fine=1.25){
    let {mode}=geometry;
    const hosted=!!geometry.resident;
    const traffic={requests:0,fetched:0,rootBytes:0,archiveBytes:0,mounted:0,failures:0};
    const output=document.createElement("small");
    output.id="geometry-stats";
    const panel=tourUI("panel");
    const errorPx=compact?2*fine:fine;
    const gpu=engine.backend==="webgpu"&&typeof engine.setVisibilityBuffer==="function";
    const paths={cpu:"CPU",gpu:"GPU",hiz:"GPU + Hi-Z",visibility:"Visibility",combined:"Visibility + Hi-Z"};
    const requested=queryParams.get("raster");
    let path=gpu?(Object.hasOwn(paths,requested)?requested:"gpu"):"cpu";
    const planners={cpu:"Standard"};
    if(gpu&&engine.setGeometryFeedback)planners.feedback="Feedback";
    if(gpu&&engine.setGeometryTraversal)planners.traversal="Traversal";
    if(planners.traversal&&engine.gpuGeometryStats()?.traversal?.grouped!==undefined)
        planners.grouped="Grouped traversal";
    const initial=queryParams.get("demand");
    let preference=Object.hasOwn(planners,initial)?initial:"cpu",demand="cpu",selector=null;
    const guide="Feedback filters CPU requests."+(planners.traversal?" Traversal searches the mesh hierarchy on the GPU.":"")+
        (planners.grouped?" Grouped traversal checks whole instances with Hi-Z.":"");
    function remember(key,value){
        if(!hosted)return;
        const url=new URL(location.href);
        url.searchParams.set(key,value);
        history.replaceState(history.state,"",url);
    }
    function selectDemand(){
        const available=path!=="cpu"&&(mode==="stream"||mode==="pages");
        const next=available?preference:"cpu";
        if(next!==demand){
            // These are exclusive alternatives. Leave resident pages intact
            // when changing policy so the current cut stays drawable.
            engine.setGeometryFeedback?.(next==="feedback");
            engine.setGeometryTraversal?.(next==="traversal"||next==="grouped",next==="grouped");
            demand=next;
        }
        if(selector){
            selector.disabled=!available;
            selector.parentElement.querySelector("small").textContent=available?guide:
                "Choose Stream and a GPU renderer to use these options.";
        }
    }
    function selectPath(value){
        path=value;
        if(!gpu)return;
        engine.setGpuGeometry(path!=="cpu",path==="hiz"||path==="combined");
        engine.setVisibilityBuffer(path==="visibility"||path==="combined");
        selectDemand();
    }
    function apply(){
        engine.setGeometryMode(mode!=="roots",mode==="pages");
        selectDemand();
    }
    if(mode!=="resident"){
        engine.setGeometryBudget({pages:compact?256:384,bytes:(compact?32:40)<<20,
            triangles:compact?900000:1500000,errorPx,uploads:16,transferBytes:1<<20});
        await Promise.all(geometry.models.map(async({slot,parts,file})=>{
            try{
                const source=parts?meshPageSource(parts,traffic,refresh):await decodePayload(blobs[file]);
                const model=await engine.mountDetailGeometry(slot,source);
                traffic.mounted++;
                traffic.archiveBytes+=model.bytes;
            }catch(error){
                // Base and medium tiers are independent of every mesh archive.
                traffic.failures++;
                console.warn("Using resident fallback for mesh "+slot,error);
            }
        }));
        selectPath(path);
        apply();
    }
    function readback(job){
        return (job?.feedback?.totalBytes??0)+(job?.traversal?.totalBytes??0);
    }
    function update(){
        if(mode==="resident"||panel.hidden)return;
        const s=engine.geometryStats();
        const job=engine.gpuGeometryStats?.(),visibility=engine.visibilityBufferStats?.();
        const plan=job?.[demand==="grouped"?"traversal":demand],bytes=readback(job);
        const text=s.resident+" pages in memory · "+s.calls+" page draws"+
            (hosted?" · "+(traffic.fetched/1e6).toFixed(2)+" MB mesh data":" · offline")+
            (bytes?" · "+(bytes/1000).toFixed(1)+" kB GPU readback":"")+
            (plan?.fallback?" · CPU scheduling":plan?.waiting?" · Waiting for GPU":
                plan?.reused?" · Reusing GPU plan":plan?.active?" · "+planners[demand]+" active":"")+
            (s.faults||traffic.failures?" · missing detail, using fallback":"")+
            (job?.active?" · "+job.candidates+" candidates · "+job.indirectCalls+" indirect draws":"")+
            (plan?.instanceDepth?" · "+plan.blockedInstances+" hidden instances":"")+
            (job?.depthActive?" · Hi-Z active":"")+(visibility?.active?" · ID resolve active":"")+
            (job?.reason?" · "+job.reason:"")+(job?.depthSkip?" · "+job.depthSkip:"");
        if(output.textContent!==text)output.textContent=text;
    }
    function controls(option){
        const choices={stream:"Stream",pages:"Show pages",roots:"Coarse"};
        if(hosted)choices.resident="Resident";
        option("geometry","Mesh detail",hosted?"Stream nearby surface detail. Switching to or from Resident reloads the tour.":
            "Load nearby surface detail from this file.",mode,value=>{
            if(hosted){
                const url=new URL(location.href);
                url.searchParams.set("geometry",value);
                if(value==="resident"||mode==="resident"){location.replace(url);return}
                history.replaceState(history.state,"",url);
            }
            mode=value;apply();
        },choices);
        if(mode!=="resident"){
            if(gpu)option("geometry-raster","Page renderer",
                "Hi-Z skips hidden pages. Visibility shades the nearest triangle at each pixel.",path,value=>{
                    selectPath(value);remember("raster",value);
                },paths);
            if(Object.keys(planners).length>1){
                option("geometry-demand","Page requests",guide,preference,value=>{
                    preference=value;selectDemand();remember("demand",value);
                },planners);
                selector=tourUI("fx-geometry-demand");
                selectDemand();
            }
            if(gpu&&engine.setGeometryResidency)
                option("geometry-retain","Reuse page tables","Upload only changed placement ranges when the same pages remain available.",
                    false,enabled=>engine.setGeometryResidency(enabled));
            option("geometry-error","Page detail","Finer detail loads more pages.",String(errorPx),
                value=>engine.setGeometryBudget({errorPx:Number(value)}),
                {"0":"Maximum",[fine]:"Fine",[2*fine]:"Balanced",[4*fine]:"Light"});
            tourUI("options").append(output);
        }
    }
    return {controls,update,stats:()=>({mode,path,demand,preference,available:geometry.models.length,...traffic,
        detailBytes:traffic.fetched-traffic.rootBytes,readbackBytes:readback(engine.gpuGeometryStats?.())})};
}
