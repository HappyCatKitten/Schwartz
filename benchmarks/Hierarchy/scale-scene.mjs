// Static camera in metres. Start at the original aerial view of Meridian.
const [x,y,z,tx,ty,tz,fov]=[103,118,152,-59,25,-56,45];
export const pose=[x,y,z,Math.atan2(tx-x,z-tz),Math.atan2(ty-y,Math.hypot(tx-x,z-tz)),fov];
export const profiles=["constrained","balanced","quality"];
export const series={
    district:[1,8,24,48,80,112,128,160,200],
    repeated:[1,16,64,256,512,1024,2048,4096]
};
const aspect=16/9;
const check=(ok,message)=>{if(!ok)throw Error(message);};

// Pack a stable prefix of non-overlapping projected circles. Each additional
// model retains the positions of all earlier, independently authored shapes.
export function fleet(count){
    let state=247;
    const random=()=>{state=(Math.imul(state,1664525)+1013904223)>>>0;return state/2**32;};
    const layout=[];
    for(let i=0;i<count;i++){
        const radius=.32/Math.sqrt(1+i*1.12);
        for(let attempt=0;;attempt++){
            check(attempt<1000,"Fleet layout is overfull");
            const u=i===0?-.54:i===1?.59:(2*random()-1)*(.94-radius/aspect);
            const v=i===0?.016:i===1?.29:(2*random()-1)*(.87-radius*1.52);
            if(layout.some(p=>Math.hypot((u-p.u)*aspect,v-p.v)<1.12*(radius+p.radius)))continue;
            layout.push({u,v,radius,distance:36+36*random()});
            break;
        }
    }
    return layout;
}

function grid(count){
    const columns=Math.ceil(Math.sqrt(count*aspect)),rows=Math.ceil(count/columns);
    const radius=.61/rows;
    return Array.from({length:count},(_,i)=>({u:((i%columns+.5)/columns-.5)*1.92,
        v:((Math.floor(i/columns)+.5)/rows-.5)*1.84,radius,distance:48}));
}

export function place(e,manifest,seriesName,count){
    const repeated=seriesName==="repeated";
    e.setPartitionBudget({near:repeated?96:96+.8*count,far:820,cells:64,actors:8192,
        bytes:8<<20,requests:8,pending:16,transferBytes:1<<20});
    const layout=repeated?grid(count):fleet(count);
    const [x,y,z,yaw,pitch,fov]=pose;
    const ca=Math.cos(yaw),sa=Math.sin(yaw),cb=Math.cos(pitch),sb=Math.sin(pitch);
    e.camera=pose.slice();
    e.actors=[];
    for(let i=0;i<count;i++){
        const {u,v,radius,distance}=layout[i];
        const dy=distance*Math.tan(fov*Math.PI/360);
        const scale=radius*dy;
        const row=e.createActor(100+manifest.assets[repeated?0:i].slot,[
            x+distance*sa*cb+dy*(u*aspect*ca-v*sa*sb),
            y+distance*sb+dy*v*cb,
            z-distance*ca*cb+dy*(u*aspect*sa+v*ca*sb)
        ]);
        row[7]=i*137.508%360;
        row.splice(9,10,scale,scale,scale,1,1,1,.54,.07,1.3,-1);
        e.addActor(row);
    }
    e.updateActors();
    e.reset=true;
}

export async function district(engine,profile,reader){
    engine.loadLevel(await reader("city.scw"));
    engine.camera=pose.slice();
    engine.taa=false;
    engine.quality=2;
    engine.setStreamingBudget(profile);
    engine.setGeometryBudget({pages:2048,bytes:96<<20,triangles:2000000,errorPx:.65,
        uploads:32,transferBytes:4<<20});
    const cells=await engine.mountPartition(await reader("city.scpart"));
    check(cells.initialBytes<cells.bytes,"Expected a partition directory, not the full city");
    engine.setGpuGeometry(true,true);
    engine.setGeometryTraversal(true,true);
    engine.setGeometryResidency(true);
    return cells;
}

export function validate(engine){
    const mesh=engine.geometryStats(),world=engine.partitionStats(),s=engine.streamingStats();
    check(!mesh.faults&&!mesh.lastError&&!world.totalFaults&&!world.lastError,
        mesh.lastError||world.lastError||"Streaming fault");
    check(!engine.device.error,engine.device.error?.message);
    for(const key of ["cpuBytes","gpuBytes","pendingBytes","transferBytes","work"]){
        const limit=key==="pendingBytes"||key==="transferBytes"?s.budget.networkBytes:s.budget[key];
        check(s[key]<=s.peak[key]&&s.peak[key]<=limit,"Exceeded shared "+key);
    }
    check(mesh.gpuBytes===s.clients.geometry.gpuBytes,
        "Geometry residency mismatch "+mesh.gpuBytes+" vs "+s.clients.geometry.gpuBytes+" frame "+s.frames);
    check(mesh.resident>=mesh.models,"Pinned root lost");
    return {mesh,world,s};
}

export function summarize(samples){
    const times=samples.toSorted((a,b)=>a-b);
    check(times.length>0&&times.every(x=>Number.isFinite(x)&&x>=0),"Invalid frame times");
    const at=q=>times[Math.ceil(times.length*q)-1];
    return {median:at(.5),p95:at(.95),max:times.at(-1),worstFrame:samples.indexOf(times.at(-1))};
}
