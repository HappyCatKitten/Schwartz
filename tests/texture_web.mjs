// Build the UV panel in tools/texture_fixture.rs. Package it twice with
// --modules "" --level panel.scw --texture panel.sctex --sdk ..., once with
// --stream and once with --compact. Serve both using tools/serve.py.
// Import both SDKs in a browser and run compareTextures(inline, streamed).
// Pass the original .sctex bytes to testTextureReaders(inline, bytes).
const PAGE=132*132*4;
const pause=()=>new Promise(resolve=>setTimeout(resolve,1));
function check(ok,message){
    if(!ok)throw new Error(message);
}
async function reject(operation){
    try{await operation();}catch{return;}
    throw new Error("An invalid texture operation succeeded.");
}
function create(sdk,width=640,height=360){
    const c=document.createElement("canvas");
    c.width=width;c.height=height;
    return sdk.createEngine(c);
}
async function settle(e,allowFault=false){
    const deadline=performance.now()+20000;
    for(;;){
        e.draw(0);
        const s=e.textureStats(),b=s.budget;
        check(s.mounted&&s.resident>=1&&s.resident<=b.slots&&s.bytes===PAGE*s.resident,
            "Invalid residency or missing root.");
        check(s.uploads<=b.uploads&&s.requested*PAGE<=b.transferBytes&&s.pending+s.ready<=b.pending,
            "Texture transfer exceeded budget.");
        if(!allowFault)check(!s.lastError&&!s.totalFaults,s.lastError||"Unexpected tile failure.");
        if(!s.pending&&!s.ready&&!s.fallbacks)return s;
        check(performance.now()<deadline,"Timed out waiting for texture detail.");
        await pause();
    }
}
function capture(e){
    e.reset=true;
    e.api.rewind_effects();
    e.draw(0);
    const gl=e.device.gl;
    const pixels=new Uint8Array(e.canvas.width*e.canvas.height*4);
    gl.readPixels(0,0,e.canvas.width,e.canvas.height,gl.RGBA,gl.UNSIGNED_BYTE,pixels);
    check(gl.getError()===gl.NO_ERROR,"WebGL error.");
    return pixels;
}
function equal(a,b){
    return a.length===b.length&&a.every((byte,i)=>byte===b[i]);
}

export async function compareTextures(local,remote,width=640,height=360){
    async function run(sdk){
        const e=await create(sdk,width,height);
        try{
            e.taa=false;
            const start=e.textureStats();
            check(start.reads===2&&start.resident===1&&start.received===start.image.initialBytes&&
                start.image.bytes>start.received&&start.totalRead===start.received,"Unexpected initial transfer.");
            e.setTextureBudget({slots:1});
            const root=capture(e);
            const limited=e.textureStats();
            check(limited.resident===1&&limited.fallbacks&&limited.limited&&!limited.pending&&
                limited.received===start.received,"Root-only budget did not hold.");
            e.setTextureBudget({slots:96,uploads:2,pending:4,transferBytes:2*PAGE});
            e.draw(0);
            const streaming=e.textureStats();
            check(streaming.pending&&streaming.fallbacks,"Expected visible coarse coverage while requesting tiles.");
            const detailed=await settle(e);
            check(detailed.totalRead===detailed.received&&detailed.totalRequests&&detailed.resident>1&&
                detailed.totalUploads===detailed.resident,"Unexpected tile accounting.");
            const image=capture(e);
            check(!equal(root,image),"The checker did not gain detail.");
            for(let i=0;i<5;i++)e.draw(0);
            check(e.textureStats().received===detailed.received,"A stationary frame refetched resident tiles.");
            e.setTextureBudget({slots:1});
            check(equal(root,capture(e)),"Resizing the atlas changed the pinned root.");
            const shrunk=e.textureStats();
            check(shrunk.totalEvictions===detailed.resident-1&&shrunk.resident===1,"Unexpected evictions.");
            return {image,root,detailed};
        }finally{e.dispose();}
    }
    const a=await run(local);
    const b=await run(remote);
    check(equal(a.root,b.root)&&equal(a.image,b.image),"Embedded and HTTP pixels differ.");
    for(const key of ["resident","wanted","bytes","totalRequests","totalUploads","totalRead"])
        check(a.detailed[key]===b.detailed[key],"Different selection in "+key);
    return {pixels:width*height,offline:a.detailed,streamed:b.detailed};
}

export async function testTextureReaders(sdk,bytes){
    const e=await create(sdk);
    const hold=[];
    try{
        const mount=await e.mountTexture(bytes,{slots:96});
        check(mount.bytes===bytes.length&&mount.initialBytes<bytes.length,"Invalid mount sizes.");
        for(const offset of [0,64,mount.initialBytes-1]){
            const bad=bytes.slice();
            bad[offset]^=1;
            await reject(()=>e.mountTexture(bad));
        }
        await reject(()=>e.mountTexture(bytes.subarray(0,bytes.length-1)));
        for(const bad of [{slots:0},{uploads:0.5},{pending:129},{transferBytes:PAGE-1},{unknown:2}]){
            await reject(()=>e.setTextureBudget(bad));
            await reject(()=>e.mountTexture(bytes,bad));
        }
        check(e.textureStats().generation===mount.generation,"A failed replacement discarded the texture.");
        // The slow reader deliberately resolves after cancellation.
        let release,signal;
        const stalled=e.mountTexture({size:bytes.length,read(start,n,s){
            signal=s;
            return new Promise(resolve=>{release=()=>resolve(bytes.subarray(start,start+n));});
        }}).then(()=>false,()=>true);
        const delayed={size:bytes.length,read(start,n,s){
            const data=bytes.subarray(start,start+n);
            if(start<mount.initialBytes)return data;
            return new Promise(resolve=>hold.push({signal:s,release:()=>resolve(data)}));
        }};
        await e.mountTexture(delayed,{slots:96});
        release();
        check(await stalled&&signal.aborted,"A superseded catalog could still mount.");
        e.draw(0);
        check(hold.length&&e.textureStats().pending,"Missing in-flight detail.");
        e.setTextureBudget({slots:1});
        check(hold.every(h=>h.signal.aborted),"Budget shrink did not cancel discarded requests.");
        const fresh=await e.mountTexture(new Blob([bytes]),{slots:96});
        for(const h of hold)h.release();
        await pause();
        const active=e.textureStats();
        check(active.generation===fresh.generation&&!active.totalFaults&&!active.ready&&active.resident===1,
            "A late reply modified the replacement.");
        const ok=await settle(e);
        // Corrupt precisely one payload, then let the cache retry after its cooldown.
        let corrupt=true;
        const flaky={size:bytes.length,read(start,n){
            const result=bytes.slice(start,start+n);
            if(start>=mount.initialBytes&&corrupt){result[0]^=1;corrupt=false;}
            return result;
        }};
        await e.mountTexture(flaky,{slots:96,uploads:2,pending:2});
        const retried=await settle(e,true);
        check(retried.totalFaults===1&&retried.lastError&&retried.totalRead===ok.totalRead+PAGE&&
            retried.resident===ok.resident,"A failed tile did not recover exactly once.");
        await e.mountTexture(null);
        check(!e.textureStats().mounted&&!e.textureStats().resident,"Unmount left live pages.");
        await reject(()=>e.setTextureBudget({slots:8}));
        await e.mountTexture(bytes.slice().buffer,{slots:96});
        const again=await settle(e);
        check(again.totalRead===ok.totalRead,"ArrayBuffer reader disagrees with Blob.");
        return {resident:ok.resident,read:ok.totalRead,retried:retried.totalRead,late:hold.length};
    }finally{
        for(const h of hold)h.release();
        e.dispose();
    }
}
