// Loaded by the local runner on a loopback secure origin.
import {visibilityReadback} from "/readback.mjs";
import {applyRaster} from "/policy.mjs";

const check=(ok,message)=>{if(!ok)throw Error(message);};
const W=768,H=432;
const modes=["indexed","visibility","hybrid"];
const orders=[[0,1,2],[2,1,0],[1,2,0],[0,2,1],[2,0,1],[1,0,2]];
const actor=(e,kind,x,y,z,size,color)=>{
    const row=e.createActor(kind,[x,y,z]);
    row.splice(9,10,...size,...color,.72,.08,.54,-1);
    e.addActor(row);
    return row;
};
const layers=n=>Array.from({length:n},(_,i)=>i);
const request=async path=>{
    const response=await fetch(path);
    check(response.ok,"Missing "+path);
    return new Uint8Array(await response.arrayBuffer());
};

async function setupLeaves(e,assets){
    e.loadLevel(assets.level);
    await e.mountGeometry(0,assets.mesh);
    e.setCanopy({motion:0,edge:0});
    const pack={version:1,layers:[{a:"a",b:"b",c:"c"}],
        materials:[[1,1,1,0,1,.75,0,0,1|128|512,.5,1,1]]};
    await e.mountSurfaces(pack,key=>assets[key]);
    e.setGeometryBudget({pages:256,bytes:32<<20,triangles:900000,errorPx:0,uploads:16,transferBytes:1<<20});
}

function layout(e,scene){
    if(scene.id==="windward"){
        e.setGeometryBudget({pages:384,errorPx:1.75,uploads:16});
        return;
    }
    e.actors=[];
    if(scene.cutout){
        e.camera=[0,0,4,0,0,55];
        // Stable alpha-tested fronds at staggered depths. No impostor texture
        // is used for the rendered comparison. Each card is a cooked page set.
        for(let i=0;i<scene.layers;i++){
            const angle=i*2.399963;
            const row=actor(e,100,Math.sin(angle)*.55,Math.cos(angle)*.32,-1+i*.11,
                [3.0,2.1,1],[1,1,1]);
            row[8]=i*23;
        }
        actor(e,0,0,0,-1.8,[12,8,.35],[.04,.12,.19]);
    }else{
        e.camera=[0,100,14,0,0,60];
        e.setGeometryBudget({pages:2,errorPx:0});
        if(scene.dense){
            const size=scene.dense===101?[.48,.5,.5]:[.009,.030,.037];
            for(let j=0;j<16;j++)for(let i=0;i<32;i++){
                const row=actor(e,scene.dense,(i-15.5)*.8,99.63+(j-7.5)*.78,Math.sin(i*1.41+j)*.5,
                    size,[.56,.31,.18]);
                row[18]=(i+j)%7;
            }
        }else{
            for(let i=0;i<scene.layers;i++){
                const j=scene.reverse?scene.layers-i-1:i;
                const row=actor(e,101,0,94,.25-(scene.layers-1-j)*.55,[18,13,1.3],[.58,.87,.91]);
                if(!scene.plain)row[18]=j%7;
            }
        }
    }
    e.updateActors();
}
async function settle(e){
    for(let i=0;i<180;i++){
        e.draw(0);
        const g=e.geometryStats();
        check(!e.device.error&&!g.faults,e.device.error?.message||"Asset loading failure");
        if(i>=2&&!g.pending&&!g.requested&&!g.fallbacks&&!g.uploads){
            await e.device.gpu.queue.onSubmittedWorkDone();
            return;
        }
        await new Promise(resolve=>requestAnimationFrame(resolve));
    }
    throw Error("Streaming did not settle");
}

function compare(a,b,error,identical){
    check(JSON.stringify(a.r.commands)===JSON.stringify(b.r.commands)&&
        JSON.stringify(a.r.nodes)===JSON.stringify(b.r.nodes),"Selected geometry changed");
    const channels={color:error(a.color,b.color,a.viewport,3),base:error(a.base,b.base,a.grid),
        normals:error(a.surface,b.surface,a.grid),tags:error(a.tags,b.tags,a.grid)};
    if(a.extra)channels.extra=error(a.extra,b.extra,a.grid);
    const idsEqual=!identical||a.ids.length===b.ids.length&&a.ids.every((v,i)=>v===b.ids[i]);
    const valid=idsEqual&&!channels.tags.peak&&channels.color.rms<1.5&&
        channels.base.rms<1.2&&channels.normals.rms<6&&(!a.extra||channels.extra.rms<1.2)&&
        (!identical||!channels.base.peak&&!channels.normals.peak);
    return {valid,channels,...(identical?{idsEqual}:{})};
}

async function timed(e,batch){
    const t=performance.now();
    for(let i=0;i<batch;i++)e.draw(0);
    const submitMs=(performance.now()-t)/batch;
    await e.device.gpu.queue.onSubmittedWorkDone();
    return {submitMs,wallMs:(performance.now()-t)/batch};
}

// Diagnostic batch only. The first mesh pass includes direct solids and
// either fixed-function streamed rendering or the visibility material resolve.
async function meshClock(e,count){
    const d=e.device,{gpu}=d;
    if(!gpu.features.has("timestamp-query"))return null;
    const visibility=e.visibilityBufferStats().active;
    const stride=visibility?4:2,words=stride*count,size=words*8;
    const querySet=gpu.createQuerySet({type:"timestamp",count:words});
    const out=gpu.createBuffer({size,usage:GPUBufferUsage.QUERY_RESOLVE|GPUBufferUsage.COPY_SRC});
    const read=gpu.createBuffer({size,usage:GPUBufferUsage.MAP_READ|GPUBufferUsage.COPY_DST});
    const timer=d.profileTimer;
    try{
        let k=0,mesh=false,ids=false;
        d.profileTimer={
            stamp(pass){
                let at;
                if(pass.label==="mesh"&&!mesh&&pass.colorAttachments[0].view===d.targets[6].colors[0]){
                    mesh=true;at=k;
                }else if(pass.label==="visibility IDs"&&!ids&&visibility){
                    ids=true;at=k+2;
                }else return;
                pass.timestampWrites={querySet,beginningOfPassWriteIndex:at,endOfPassWriteIndex:at+1};
            },
            resolve(encoder){
                check(mesh&&ids===visibility,"Diagnostic pass missing");
                k+=stride;mesh=ids=false;
                if(k!==words)return;
                encoder.resolveQuerySet(querySet,0,k,out,0);
                encoder.copyBufferToBuffer(out,0,read,0,size);
            }
        };
        for(let i=0;i<count;i++)e.draw(0);
        check(k===words,"SDK needs profiling");
        await read.mapAsync(GPUMapMode.READ);
        const ticks=new BigUint64Array(read.getMappedRange());
        const duration=offset=>{
            let ns=0;
            for(let i=offset;i<words;i+=stride){
                check(ticks[i]>0n&&ticks[i+1]>=ticks[i],"Invalid timestamp sequence");
                ns+=Number(ticks[i+1]-ticks[i]);
            }
            return ns/count/1e6;
        };
        return {meshMs:duration(0),idMs:visibility?duration(2):null};
    }finally{
        d.profileTimer=timer;
        querySet.destroy();out.destroy();read.destroy();
    }
}

export async function run({hardware,quick,cutout,build,browser,launch,save,reference}){
    const sdk=await import("/sdk.mjs");
    const errors=[],players=[],results=[],frames={};
    const {capture,inspect,error}=visibilityReadback(check,errors,true);
    const draw=e=>{e.api.rewind_effects();return capture(e,cutout);};
    const assets={};
    if(cutout){
        assets.level=await request("/test.scw");assets.mesh=await request("/slot.scmesh");
        for(const name of "abc")assets[name]=new Blob([await request("/"+name+".png")],{type:"image/png"});
    }
    const short=quick||!hardware;
    const scenes=cutout?(short?[1,8]:[1,2,4,8,16]).map(layers=>({id:"foliage-"+layers,layers,cutout})):
        [{id:"windward"},{id:"tiny-outcrops",dense:101},
         ...(short?[]:[{id:"tiny-headlands",dense:100},{id:"plain-16",plain:true,layers:16},
            {id:"front-16",reverse:true,layers:16}]),
         ...(short?[16]:[1,2,4,8,16,24]).map(layers=>({id:"textured-"+layers,layers}))];
    let adapter;
    try{
        for(let i=0;i<(cutout?2:3);i++){
            const canvas=Object.assign(document.createElement("canvas"),{width:W,height:H});
            const e=await sdk.createEngine(canvas,0,{backend:"webgpu"});
            players.push(e);
            const d=e.device;
            d.gpu.addEventListener("uncapturederror",event=>errors.push(event.error.message));
            const software=!!d.gpu.adapterInfo?.isFallbackAdapter||/swiftshader|llvmpipe|lavapipe|software/i.test(d.name);
            check(hardware?!software:software,"Unexpected adapter "+d.name);
            check(!adapter||adapter===d.name,"Adapter changed");
            adapter=d.name;
            check(!e.visibilityBufferStats().enabled&&!e.microTriangleStats().enabled,"Unexpected default raster mode");
            if(cutout)await setupLeaves(e,assets);
            e.quality=2;e.taa=false;e.setRenderScale(100);
            e.setGpuGeometry(true,false);
            if(i)e.setVisibilityBuffer(true);
            if(i===2||cutout&&i===1)e.setMicroTriangles(true);
        }
        for(const scene of scenes){
            for(const e of players){layout(e,scene);await settle(e);}
            const exposures=[];
            for(const e of players)exposures.push(await draw(e));
            const [fixed,visible,hybrid]=exposures;
            const sample=visible.r;
            check(!fixed.stats.enabled&&!fixed.stats.workspaceBytes&&visible.stats.active&&sample.active,
                "Invalid visibility controls "+scene.id);
            const coverage=inspect(visible,false);
            check(coverage.pixels>1024,"Empty visibility view "+scene.id);
            const checks={visibility:compare(fixed,visible,error,false)};
            let bypass;
            if(hybrid){
                check(hybrid.stats.active&&hybrid.hybrid,"Hybrid pass inactive "+scene.id);
                const q=hybrid.hybrid;
                check(q.triangles===sample.triangles&&q.hardware+q.uncovered+q.hidden+q.pixels===q.triangles,
                    "Unaccounted compute triangles");
                if(scene.dense)check(q.triangles>300000&&q.pixels>1000&&q.uncovered>100000,"Missing tiny triangles");
                checks.hybrid=compare(visible,hybrid,error,true);
                checks.direct=compare(fixed,hybrid,error,false);
            }else{
                const m=players[1].microTriangleStats();
                check(!m.active&&!m.enabled&&!m.workspaceBytes&&/cutout/i.test(m.reason),"Missing cutout bypass");
                bypass=m.reason;
            }
            const correct=Object.values(checks).every(c=>c.valid);
            const context={build,browser,adapter,hardware,width:W,height:H,quality:2,cutout,workload:scene.id};
            const item={...context,launch,...scene,triangles:sample.triangles,pages:sample.pages,
                ...coverage,checks,correct,bypass,computeActive:!!hybrid?.hybrid,compute:hybrid?.hybrid,
                workspaceBytes:exposures.map(x=>x.stats.workspaceBytes),rounds:[]};
            if(save&&["windward","tiny-outcrops","textured-16","foliage-8"].includes(scene.id)){
                for(const [i,data] of exposures.entries()){
                    const bytes=data.color.slice();
                    if(data.viewport.format.startsWith("bgra")){
                        for(let p=0;p<bytes.length;p+=4){
                            const r=bytes[p];bytes[p]=bytes[p+2];bytes[p+2]=r;
                        }
                    }
                    frames[scene.id+"-"+modes[i]]=bytes.toBase64();
                }
            }
            if(hardware&&correct){
                item.batch=quick?2:8;
                for(const e of players)await timed(e,quick?3:12);
                for(const order of (quick?[orders[0]]:orders)){
                    const round=[];
                    for(const i of order){
                        if(i<players.length)round.push({mode:modes[i],...await timed(players[i],item.batch)});
                    }
                    item.rounds.push(round);
                }
                item.gpu=[];
                for(const e of players)item.gpu.push(await meshClock(e,quick?2:8));
            }
            if(!hardware){
                const baseline=reference?.filter(r=>r.workload===scene.id)??[];
                const selection=applyRaster(players[1],baseline,context);
                check(selection.mode==="indexed"&&!players[1].visibilityBufferStats().workspaceBytes&&
                    !players[1].microTriangleStats().workspaceBytes,"Software fallback leaked workspace");
                const fallback=await draw(players[1]);
                item.fallback={...selection,check:compare(fixed,fallback,error,false)};
                check(item.fallback.check.valid&&!fallback.stats.active&&!fallback.hybrid,"Invalid fallback");
                players[1].setVisibilityBuffer(true);
                if(cutout)players[1].setMicroTriangles(true);
            }
            check(!errors.length&&players.every(e=>!e.device.error),errors[0]||"Validation error");
            results.push(item);
        }
        return {results,frames,adapter,modules:sdk.modules};
    }finally{
        for(const e of players)e.dispose();
    }
}
