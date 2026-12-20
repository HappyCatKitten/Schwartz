// Shared by the real WebGPU capture and the headless Wasm admission test.
// Settle all ranges between frames so two runs see identical I/O latency in
// simulation ticks, independent of OS, network scheduling and readback stalls.
function check(ok,message){
    if(!ok)throw new Error(message);
}

export function view(i){
    const t=i%24/23;
    const shots=[
        [25-11*t,13-t,163-13*t,-7,22,44,50],        // harbor
        [0-6*t,9+0.9*t,132-1.6*t,-8,8.5,116,52], // approach
        [-7-3*t,9.3,121.5,-8.6,10.94,116,48],     // dial
        [-10+5*t,5,98-16*t,0,15,0,52],            // canal
        [8-11*t,6,-526-28*t,1,16,-623,54],        // cut north
        [-16+5*t,8,131,-6.8,9,116,54]             // return
    ];
    const [x,y,z,tx,ty,tz,fov]=shots[Math.floor(i/24)];
    return [x,y,z,Math.atan2(tx-x,z-tz),Math.atan2(ty-y,Math.hypot(tx-x,tz-z)),fov];
}

function assertUsage(s,i){
    const b=s.budget;
    check(s.frames===i+1,"One draw must close one streaming tick");
    for(const k of ["cpuBytes","gpuBytes","pendingBytes","transferBytes","work"]){
        const limit=k==="pendingBytes"||k==="transferBytes"?b.networkBytes:b[k];
        check(s[k]<=s.peak[k]&&s.peak[k]<=limit,`Frame ${i} went over ${k}: ${JSON.stringify(s)}`);
    }
    for(const [name,c] of Object.entries(s.clients)){
        check(c.cpuBytes>=c.pinnedCPU&&c.cpuBytes<=c.cpuLimit&&
              c.gpuBytes>=c.pinnedGPU&&c.gpuBytes<=c.gpuLimit&&
              c.work<=c.workLimit&&c.transferBytes<=c.transferLimit,
              `Frame ${i} broke ${name} grant: ${JSON.stringify(c)}`);
    }
}

function png(bytes,width,height){
    const canvas=document.createElement("canvas");
    Object.assign(canvas,{width,height});
    canvas.getContext("2d").putImageData(new ImageData(new Uint8ClampedArray(bytes),width,height),0,0);
    return canvas.toDataURL().split(",")[1];
}

export async function tour(sdk,{url,profile,width,height,slot},readFrame){
    const begin=performance.now();
    const canvas=readFrame?document.createElement("canvas"):{};
    Object.assign(canvas,{width,height});
    const e=await sdk.createEngine(canvas,0,{backend:"webgpu"});
    const frames=[],images={},first={},sum={};
    try{
        const base=await (await fetch(url+"city.scw")).arrayBuffer();
        e.loadLevel(base);
        e.quality=2;
        e.taa=false;
        e.setStreamingBudget(profile);
        const cells=await e.mountPartition(url+"city.scpart");
        const geometry=await e.mountGeometry(slot,url+"bezel.scmesh");
        const tiles=await e.mountTexture(url+"dial.sctex");
        for(const entry of [cells,geometry,tiles])
            check(entry.initialBytes<entry.bytes,"Range mount eagerly read the whole asset");
        const startup=base.byteLength+cells.initialBytes+geometry.initialBytes+tiles.initialBytes;
        let submitted=0,firstReadbackMs=null;
        const captures=new Set([0,23,47,71,95,119,143]);
        for(let i=0;i<144;i++){
            e.camera=view(i);
            e.reset=i%24===0;
            e.draw(1/60);
            // Capture before the swap chain advances.
            const image=(readFrame&&captures.has(i))?readFrame(e):null;
            const c=e.partitionStats(),g=e.geometryStats(),t=e.textureStats(),l=e.lightingStats();
            const u=e.streamingStats();
            if(u){
                assertUsage(u,i);
                submitted+=u.transferBytes;
                for(const [name,client] of Object.entries(u.clients)){
                    if(client.work)first[name]??=i;
                    sum[name]=(sum[name]??0)+client.work;
                }
                if(!readFrame){
                    check(e.device.atlas===u.clients.shadows.gpuBytes,"Wrong physical shadow atlas");
                    check(e.device.array===u.clients.tiles.gpuBytes-u.clients.tiles.pinnedGPU+t.image.pageBytes,
                        "Wrong physical tile array");
                }
                check(u.clients.geometry.gpuBytes===g.gpuBytes,"Geometry residency mismatch");
                check(u.clients.cells.cpuBytes===c.bytes+cells.initialBytes,"Cell residency mismatch");
                check(u.clients.shadows.work===l.shadowPages.drawn,"Page draw accounting mismatch");
                check(u.clients.lighting.work===Number(l.radiance.updated),"Light update accounting mismatch");
            }
            check(c.proxies>0&&g.models===1&&g.resident>=1&&t.resident>=1&&
                  e.stats[4]>0&&(!g.instances||g.calls>0),"Missing coarse coverage at "+i);
            check(!c.totalFaults&&!g.faults&&!t.totalFaults&&!c.lastError&&!g.lastError&&!t.lastError,
                c.lastError||g.lastError||t.lastError||"Page fault at "+i);
            if(!i)check(c.fallbacks&&c.proxies&&g.calls&&t.demanded,"Expected all three root representations");
            const state=[e.stats[4],c.resident,c.proxies,c.fallbacks,g.resident,g.triangles,
                t.resident,t.fallbacks,l.radiance.updates,l.shadowPages.drawn,l.shadowPages.resident];
            const usage=u&&[u.cpuBytes,u.gpuBytes,u.pendingBytes,u.transferBytes,u.work];
            frames.push({i,camera:e.camera,state,usage});
            if(image){
                const rgba=await image;
                firstReadbackMs??=performance.now()-begin;
                images[String(i).padStart(3,"0")]=png(rgba,width,height);
            }else if(readFrame){
                await e.device.gpu.queue.onSubmittedWorkDone();
            }
            const until=performance.now()+15000;
            while(e.partitionStats().pending||e.geometryStats().pending||e.textureStats().pending){
                check(performance.now()<until,"Timed out waiting for detail at frame "+i);
                await new Promise(resolve=>setTimeout(resolve,1));
            }
            check(!e.device.error,e.device.error?.message||"Graphics error");
        }
        const c=e.partitionStats(),g=e.geometryStats(),t=e.textureStats(),l=e.lightingStats();
        const received=base.byteLength+c.received+g.received+t.received;
        const stats=e.streamingStats();
        check(c.totalEvictions&&g.gpuBytes>0&&t.totalUploads>1&&l.radiance.updates>0,
            "The route did not exercise each cache");
        if(stats){
            check(received===startup+submitted,`Received ${received}, expected ${startup+submitted}`);
            check(Object.keys(first).length===5,"A client starved: "+JSON.stringify(sum));
            if(profile==="quality"){
                check(Object.values(stats.clients).every(c=>!c.deferred),"Baseline unexpectedly throttled");
                check(stats.tileSlots===Math.min(t.pages,t.budget.slots)&&stats.shadowQuality===2,
                    "Expected the full independent allocation");
            }
        }
        return {device:e.device.name??e.backend,profile,startup,received,submitted,firstReadbackMs,
            first,sum,stats,cells:c,geometry:g,tiles:t,lighting:l,frames,images};
    }finally{e.dispose();}
}
