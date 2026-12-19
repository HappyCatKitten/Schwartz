// Same-origin SDKs and local test fixtures are staged by prepare.py.
import * as local from "./offline.mjs";
import * as remote from "./online.mjs";
import {comparePartition,testPartitionReaders} from "./partition_web.mjs";

const round=n=>Math.round(n*1000)/1000;
const budget={near:74,far:384,cells:10,actors:1800,bytes:384*1024,
    proxies:900,requests:3,pending:6,transferBytes:49152};

function check(ok,message){
    if(!ok)throw new Error(message);
}

// Count only the world's HTTP responses. The embedded SDK and the
// intentionally damaged fixtures in the reader tests are separate inputs.
function traffic(start){
    const ranges=performance.getEntriesByType("resource").filter(entry=>
        entry.startTime>=start&&entry.name.endsWith(".scpart")&&entry.initiatorType==="fetch");
    for(const entry of ranges){
        if(entry.responseStatus)check(entry.responseStatus===206,"Expected HTTP 206.");
    }
    return {responses:ranges.length,bodyBytes:ranges.reduce((n,r)=>n+r.encodedBodySize,0)};
}

async function flythrough(canvas){
    canvas.width=854;
    canvas.height=480;
    const start=performance.now();
    const e=await remote.createEngine(canvas);
    try{
        const gl=e.device.gl;
        const driver=gl.getExtension("WEBGL_debug_renderer_info");
        const renderer=gl.getParameter(driver?.UNMASKED_RENDERER_WEBGL??gl.RENDERER);
        e.setPartitionBudget(budget);
        // Keep the drawing buffer fixed even when the canvas has a CSS width.
        canvas.width=854;
        canvas.height=480;
        const draw=async()=>{
            await new Promise(resolve=>requestAnimationFrame(resolve));
            e.draw(1/60);
            const s=e.partitionStats();
            check(!s.lastError&&!s.totalFaults,s.lastError||"Unexpected stream fault.");
            check(s.resident+s.pending<=budget.cells&&s.pending<=budget.pending&&
                s.actors<=budget.actors&&s.bytes<=budget.bytes&&s.proxies<=budget.proxies&&
                s.requested<=budget.requests,"Exceeded stream budget.");
            return s;
        };
        for(let i=0;i<20;i++)await draw();
        const before=e.resources().wasmMemoryBytes;
        const peaks={resident:0,actors:0,proxies:0,pending:0,bytes:0,fallbacks:0,limited:0,requested:0};
        const samples=[],clock=performance.now();
        for(let i=0;i<=200;i++){
            const z=128-1280*i/200;
            e.camera=[3*Math.sin(i/23),5.8,z,0,0.12,57];
            const s=await draw();
            for(const field in peaks)peaks[field]=Math.max(peaks[field],s[field]);
            samples.push([i,round(z),round(e.cpuMs),s.actors,s.proxies,s.resident,s.pending,
                s.bytes,s.fallbacks,s.requested,s.loaded,s.evicted,s.received]);
        }
        const duration=performance.now()-clock;
        let end=await draw();
        while(end.pending||end.resident!==end.wanted){
            check(performance.now()-clock-duration<30000,"Last cells did not settle.");
            end=await draw();
        }
        check(end.totalEvictions>0&&end.resident>0,"Expected cell turnover.");
        check(gl.getError()===gl.NO_ERROR,"WebGL error.");
        const cpu=samples.map(row=>row[2]).sort((a,b)=>a-b);
        const percentile=p=>cpu[Math.ceil(cpu.length*p)-1];
        return {renderer,width:canvas.width,height:canvas.height,distanceZMetres:1280,
            frames:samples.length,wallMs:round(duration),medianSubmitMs:percentile(0.5),
            p95SubmitMs:percentile(0.95),peakSubmitMs:cpu.at(-1),wasmBytesBefore:before,
            wasmBytesAfter:e.resources().wasmMemoryBytes,peaks,end,http:traffic(start),
            columns:["frame","z","submitMs","actors","proxies","resident","pending",
                "bytes","fallbacks","requested","loaded","evicted","received"],samples};
    }finally{e.dispose();}
}

async function input(name,kind){
    const res=await fetch(name);
    check(res.ok,"Missing input "+name);
    return res[kind]();
}

export async function measure(canvas,progress=()=>{}){
    const build=await input("./build.json","json");
    progress("Comparing the embedded and streamed harbor");
    const start=performance.now();
    const match=await comparePartition(local,remote);
    const parity={...match,differentChannels:0,http:traffic(start)};
    progress("Flying 1,280 m along the canal",true);
    const flight=await flythrough(canvas);
    check(flight.end.received<build.packBytes,"The flight consumed a full pack.");
    // The full unmodified pack is fetched only for these destructive tests.
    progress("Testing late replies, corrupt cells and saved edits");
    const fixture=new Uint8Array(await input("./city.scpart","arrayBuffer"));
    const readers=await testPartitionReaders(local,fixture);
    return {browser:navigator.userAgent,build,parity,readers,flight};
}
