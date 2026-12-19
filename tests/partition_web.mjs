// Browser checks for examples/meridian.rs. Build the same base level with
// --partition city.scpart, once inline and once with --stream. Serve the
// streamed SDK with HTTP Range support, then call comparePartition(a,b).
// Call testPartitionReaders(a,bytes) with the original .scpart Uint8Array
// to exercise hostile replies, replacements and in-memory readers.
function check(ok,message){
    if(!ok)throw new Error(message);
}
function mustThrow(f){
    try{f();}catch{return;}
    throw new Error("Expected an invalid partition operation to fail.");
}
function equal(a,b){
    return a.length===b.length&&a.every((byte,i)=>byte===b[i]);
}
async function create(sdk,width,height){
    const c=document.createElement("canvas");
    c.width=width;c.height=height;
    return sdk.createEngine(c);
}
async function settle(e,allowFault=false){
    const start=performance.now();
    for(;;){
        e.draw(1/60);
        const s=e.partitionStats(),b=s.budget;
        check(s.mounted,"No world loaded.");
        check(s.resident+s.pending<=b.cells&&s.actors<=b.actors&&s.bytes<=b.bytes&&
            s.proxies<=b.proxies&&s.pending<=b.pending&&s.requested<=b.requests,"Exceeded world budget.");
        if(!allowFault)check(!s.lastError&&!s.totalFaults,s.lastError||"Fault while streaming.");
        // A deliberately small budget leaves some close cells on proxies.
        if(!s.pending&&s.resident===s.wanted&&(!s.fallbacks||s.limited))return s;
        check(performance.now()-start<30000,"Timed out waiting for cells.");
        await new Promise(resolve=>requestAnimationFrame(resolve));
    }
}
function capture(e){
    e.api.rewind_effects();
    for(let i=0;i<8;i++)e.draw(1/60);
    const gl=e.device.gl;
    const pixels=new Uint8Array(e.canvas.width*e.canvas.height*4);
    gl.readPixels(0,0,e.canvas.width,e.canvas.height,gl.RGBA,gl.UNSIGNED_BYTE,pixels);
    check(gl.getError()===gl.NO_ERROR,"WebGL error.");
    return pixels;
}

export async function comparePartition(local,remote,width=640,height=360){
    async function run(sdk){
        const e=await create(sdk,width,height);
        try{
            const start=e.partitionStats();
            check(start.reads===2&&!start.resident&&start.cells>500&&start.sourceActors>50000,
                "Expected only Meridian's header and directory at startup.");
            const tram=e.findCell(0,0), clock=e.findCell(-1,0);
            check(tram!==null&&clock!==null&&e.findCell(999,999)===null,"Grid lookup failed.");
            e.draw(1/60);
            const first=e.partitionStats();
            check(first.pending&&first.fallbacks&&first.proxies,"No coarse coverage while loading.");
            const harbor=await settle(e);
            check(harbor.actors&&harbor.proxies&&harbor.totalRead===harbor.received,"Unexpected harbor residency.");
            const image=capture(e);
            e.editCell(tram,1,{hidden:true});
            const hidden=await settle(e);
            check(hidden.overrides===1&&hidden.proxies===harbor.proxies-1,"Distant train still visible.");
            check(!equal(image,capture(e)),"Hiding the train left all pixels unchanged.");
            e.editCell(clock,1,{material:{color:[1,0.2,0.1],rough:0.6,metal:0.4,glow:1.75}});
            const saved=e.savePartition();
            e.editCell(tram,1,null);
            e.editCell(clock,1,null);
            check(e.partitionStats().overrides===0,"Clear did not remove both overrides.");
            e.restorePartition(saved);
            const bad=saved.slice();bad[bad.length-1]^=1;
            mustThrow(()=>e.restorePartition(bad));
            mustThrow(()=>e.editCell(clock,1,{hidden:true,material:{color:[0,0,9]}}));
            mustThrow(()=>e.editCell(clock,0,{hidden:true}));
            mustThrow(()=>e.setPartitionBudget({cells:0}));
            check(equal(saved,e.savePartition()),"Failed edit or restore mutated state.");
            e.camera=[0,6,64,0,0.1,52];
            const near=await settle(e);
            e.editCell(tram,1,null);
            const shown=await settle(e);
            check(shown.actors===near.actors+1,"Detail edit did not track proxy state.");
            e.setPartitionBudget({cells:6,pending:3,requests:2,far:460,transferBytes:65536});
            for(const z of [-256,-704,-1152,64]){
                e.camera=[0,6,z,0,0.1,52];
                await settle(e);
            }
            e.restorePartition(saved);
            const end=await settle(e);
            check(end.totalEvictions&&end.overrides===2&&end.received<start.received+start.sourceActors*84,
                "No evictions, lost edits or eagerly read the whole pack.");
            return {image,harbor,end};
        }finally{e.dispose();}
    }
    const a=await run(local);
    const b=await run(remote);
    check(equal(a.image,b.image),"Embedded and HTTP worlds render different RGBA pixels.");
    for(const key of ["actors","proxies","resident","bytes","totalRead","totalRequests","totalEvictions"])
        check(a.end[key]===b.end[key],"Different selection in "+key);
    return {pixels:width*height,offline:a.end,streamed:b.end};
}

export async function testPartitionReaders(sdk,bytes){
    const e=await create(sdk,384,216);
    try{
        const mounted=await e.mountPartition(bytes);
        check(mounted.bytes===bytes.length&&mounted.initialBytes<bytes.length,"Invalid mount sizes.");
        const damaged=bytes.slice();damaged[72]^=1;
        await e.mountPartition(damaged).then(()=>{throw new Error("Corrupt catalog accepted.");},()=>{});
        check(e.partitionStats().generation===mounted.generation,"Failed mount discarded the previous world.");
        const local=await settle(e);
        const tram=e.findCell(0,0);
        const edit={hidden:true,material:{color:[1,0.2,0.4],roughness:0.65}};
        check(e.editCell(tram,1,edit)&&!e.editCell(tram,1,edit),"Edit changed twice.");
        const saved=e.savePartition();
        // Cancel a competing directory load. The reader deliberately ignores
        // abort until it returns, so this also exercises a truly late reply.
        let release,signal;
        const stalled=e.mountPartition({size:bytes.length,read(start,n,s){
            signal=s;
            return new Promise(resolve=>{release=()=>resolve(bytes.subarray(start,start+n));});
        }}).then(()=>false,()=>true);
        check(e.partitionStats().generation===mounted.generation,"Pending mount obscured the previous world.");
        const held=[];
        const delayed={size:bytes.length,read(start,n,signal){
            const data=bytes.subarray(start,start+n);
            if(start<mounted.initialBytes)return data;
            return new Promise(resolve=>held.push({signal,release:()=>resolve(data)}));
        }};
        await e.mountPartition(delayed);
        release();
        check(await stalled&&signal.aborted,"A superseded catalog could still mount.");
        e.draw(1/60);
        const old=held.slice();
        check(old.length,"No delayed transfers.");
        e.camera=[0,6,-1024,0,0.1,52];
        e.draw(1/60);
        check(old.every(x=>x.signal.aborted),"Teleport did not cancel old reads.");
        const fresh=await e.mountPartition(new Blob([bytes]));
        check(held.every(x=>x.signal.aborted),"Replacement left an outstanding transfer.");
        for(const job of held)job.release();
        check(e.partitionStats().overrides===0,"Replacement inherited old edits.");
        e.restorePartition(saved.buffer);
        check(equal(saved,e.savePartition()),"Remount lost the saved edit.");
        const swapped=await settle(e);
        check(swapped.generation===fresh.generation&&!swapped.totalFaults,"Late replies contaminated the replacement.");
        // Exercise a short read at the host and a damaged payload at the
        // decoder. With one request per update each gets its own transfer.
        let injected=0;
        const reader={size:bytes.length,read(start,n){
            const data=bytes.slice(start,start+n);
            if(start>=mounted.initialBytes&&injected<2){
                if(injected++===0)return data.subarray(1);
                data[0]^=1;
            }
            return data;
        }};
        await e.mountPartition(reader);
        e.setPartitionBudget({requests:1});
        const recovered=await settle(e,true);
        check(recovered.totalFaults===2&&recovered.lastError&&recovered.resident===swapped.resident,
            "Expected the truncated and damaged cells to be retried.");
        await e.mountPartition(null);
        e.draw(1/60);
        check(!e.partitionStats().mounted&&e.findCell(0,0)===null,"Unmount retained a catalog.");
        mustThrow(()=>e.savePartition());
        return {initialBytes:mounted.initialBytes,received:local.received,canceled:held.length,
            retries:recovered.totalFaults,resident:recovered.resident};
    }finally{e.dispose();}
}
