import {compareTextures,testTextureReaders} from "./texture_web.mjs";

const nextFrame=()=>new Promise(resolve=>requestAnimationFrame(resolve));
const percentile=(values,q)=>values.slice().sort((a,b)=>a-b)[Math.ceil(q*values.length)-1];
const check=(condition,message)=>{if(!condition)throw new Error(message);};
const pageBytes=132*132*4;
const get=id=>document.getElementById(id);

function show(s){
    get("tiles").textContent=s.resident+" / "+s.budget.slots;
    get("read").textContent=(s.received/1024).toFixed(1)+" KiB";
    get("evictions").textContent=s.totalEvictions;
    get("fallbacks").textContent=s.fallbacks;
}

async function sweep(sdk){
    const e=await sdk.createEngine(get("view"));
    try{
        // Keep the backing resolution fixed across CSS sizes and pixel ratios.
        e.canvas.width=640;
        e.canvas.height=360;
        e.taa=false;
        e.setTextureBudget({slots:10,uploads:2,pending:4,transferBytes:2*pageBytes});
        const columns=["frame","xMetres","wasmMs","resident","demanded","pending","ready","requested",
            "uploads","fallbacks","limited","totalRead","totalEvictions","received","reads"];
        const samples=[];
        const frame=(i,x)=>{
            e.camera=[x,2,0.77,0,0,54];
            e.draw(0);
            const s=e.textureStats(),b=s.budget;
            check(!s.totalFaults&&!s.lastError,s.lastError||"Unexpected tile failure");
            check(s.resident<=b.slots&&s.ready+s.pending<=b.pending&&s.uploads<=b.uploads&&
                s.requested*pageBytes<=b.transferBytes,"Exceeded the texture budget");
            show(s);
            if(i!==null)samples.push([i,x,+e.cpuMs.toFixed(5),...columns.slice(3).map(k=>s[k])]);
            return s;
        };
        // Include the initial cold draw. Keep the final pose during settling.
        const initial=e.textureStats();
        const started=performance.now();
        for(let i=0;i<=128;i++){
            const t=1-Math.abs(i/64-1);
            await nextFrame();
            frame(i,+(-1.24+2.48*t).toFixed(6));
        }
        const durationMs=performance.now()-started;
        let final=e.textureStats(),extraFrames=0;
        while(final.pending||final.ready||final.fallbacks>final.limited){
            check(++extraFrames<=180,"No convergence after the final pan");
            await nextFrame();
            final=frame(null,-1.24);
        }
        check(final.totalEvictions>0&&final.totalRequests>0,"Camera did not stream new tiles");
        check(e.device.gl.getError()===e.device.gl.NO_ERROR,"WebGL error after sweep");
        const ms=samples.map(r=>r[2]);
        return {renderer:e.device.name,size:[e.canvas.width,e.canvas.height],columns,samples,extraFrames,
            durationMs:+durationMs.toFixed(3),medianWasmMs:percentile(ms,0.5),p95WasmMs:percentile(ms,0.95),
            wasmMemoryBytes:e.resources().wasmMemoryBytes,initial,final};
    }finally{e.dispose();}
}

export async function measure(){
    const status=get("status");
    status.textContent="Comparing embedded and HTTP pixels…";
    const [embedded,streamed,build]=await Promise.all([
        import("./embedded.mjs"),import("./streamed.mjs"),fetch("./build.json").then(r=>r.json())
    ]);
    const parity=await compareTextures(embedded,streamed);
    status.textContent="Panning across the fine checker…";
    const pan=await sweep(streamed);
    status.textContent="Testing corruption, cancellation and retry…";
    // Fetch the complete diagnostic file only for independent reader tests.
    const response=await fetch("./"+build.texture.filename);
    check(response.ok,"Could not load the reader fixture");
    const readers=await testTextureReaders(embedded,new Uint8Array(await response.arrayBuffer()));
    status.textContent=parity.pixels.toLocaleString()+" pixels matched · "+pan.samples.length+" pan frames · reader tests passed";
    return {userAgent:navigator.userAgent,build,parity,pan,readers};
}

const start=get("start"),save=get("save");
start.onclick=async()=>{
    start.disabled=true;
    save.disabled=true;
    try{
        const result=await measure();
        save.onclick=()=>{
            const a=document.createElement("a");
            a.href=URL.createObjectURL(new Blob([JSON.stringify(result,null,2)+"\n"],{type:"application/json"}));
            a.download="browser.json";
            a.click();
            setTimeout(()=>URL.revokeObjectURL(a.href),1000);
        };
        save.disabled=false;
    }catch(error){
        get("status").textContent=String(error);
        console.error(error);
    }finally{start.disabled=false;}
};
