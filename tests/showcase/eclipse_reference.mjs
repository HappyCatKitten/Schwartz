// Independent double-precision reference for Eclipse. Plane intersections
// and dual edge vectors replace the engine's triangle traversal. Every ray
// tests every triangle, including those hidden by others.
import assert from "node:assert/strict";
import {createHash} from "node:crypto";

const dot=(a,b)=>a[0]*b[0]+a[1]*b[1]+a[2]*b[2];
const sub=(a,b)=>a.map((v,k)=>v-b[k]);
const unit=a=>a.map(v=>v/Math.sqrt(dot(a,a)));
const mean=a=>a.reduce((s,n)=>s+n,0)/a.length;
const sha=a=>createHash("sha256").update(new Uint8Array(a.buffer,a.byteOffset,a.byteLength)).digest("hex");

function prepare(triangles){
    const planes=new Float64Array(triangles.length/16*12);
    for(let i=0,k=0;i<triangles.length;i+=16,k+=12){
        const p=Array.from(triangles.subarray(i,i+3));
        const edge=j=>p.map((x,w)=>triangles[i+j+w]-x);
        const b=edge(4),c=edge(8);
        const xx=dot(b,b),xy=dot(b,c),yy=dot(c,c);
        const det=xx*yy-xy*xy;
        assert(det>1e-16,"Degenerate triangle");
        const n=unit([b[1]*c[2]-b[2]*c[1],b[2]*c[0]-b[0]*c[2],b[0]*c[1]-b[1]*c[0]]);
        const u=b.map((v,j)=>(yy*v-xy*c[j])/det);
        const v=c.map((w,j)=>(xx*w-xy*b[j])/det);
        planes.set([...n,dot(n,p),...u,dot(u,p),...v,dot(v,p)],k);
    }
    return planes;
}

function cast(planes,rays,i){
    const x=rays[i],y=rays[i+1],z=rays[i+2],min=rays[i+3];
    const dx=rays[i+4],dy=rays[i+5],dz=rays[i+6];
    let best=rays[i+7],b=0,c=0,id=-1,ties;
    for(let j=0;j<planes.length;j+=12){
        const denom=planes[j]*dx+planes[j+1]*dy+planes[j+2]*dz;
        if(Math.abs(denom)<1e-13)continue;
        const t=(planes[j+3]-planes[j]*x-planes[j+1]*y-planes[j+2]*z)/denom;
        if(t<min||t>best)continue;
        const X=x+dx*t,Y=y+dy*t,Z=z+dz*t;
        const u=planes[j+4]*X+planes[j+5]*Y+planes[j+6]*Z-planes[j+7];
        if(u<0||u>1)continue;
        const v=planes[j+8]*X+planes[j+9]*Y+planes[j+10]*Z-planes[j+11];
        if(v<0||v+u>1)continue;
        // A post and its circular finial overlap on exactly the same plane.
        // Record only bit-identical distances in the double precision oracle.
        if(t===best&&id!==-1){
            (ties??=[]).push({id:j/12,b:u,c:v,t});
        }else{
            best=t;id=j/12;b=u;c=v;ties=undefined;
        }
    }
    return {id,b,c,ties,t:id===-1?0:best,scale:Math.hypot(dx,dy,dz)};
}

export function oracle(mesh,width,height){
    const planes=prepare(mesh),xy=[],input=[];
    const w=width/2,h=height/2,span=2*4.8*Math.tan(27*Math.PI/180);
    // The +Z mirror normal is stored in RG8 octahedral encoding. Both
    // normal bytes are 128, so unpacking introduces a small, known tilt.
    const n=unit([1,1,253]);
    for(let row=0;row<72;row++)for(let col=0;col<72;col++){
        const i=Math.floor(w/2+((col+.5)/72-.5)*3.36*h/span);
        const j=Math.floor(h/2+((row+.5)/72-.5)*3.36*h/span);
        const x=(i+.5-w/2)*span/h,y=(h/2-j-.5)*span/h;
        if(x*x+y*y>=1.68**2)continue;
        const p=[x,y+2.45,0],v=unit([x,y,-4.8]);
        xy.push(i,j);
        input.push(...p.map((a,k)=>a+.0004*n[k]),.0002,...v.map((a,k)=>a-2*dot(v,n)*n[k]),42);
    }
    // Reverse oblique paths from the sky towards the mechanism. Non-unit
    // direction vectors and near cutoffs exercise a different depth order.
    for(let i=0;i<768;i++){
        const s=(i*.6180339887498949)%1,t=(i*.4142135623730951)%1;
        input.push(7*s-3.5,2.45+6*t-3,9.12,(i%7)*.23,.46-t,s-.51,-1.7,2.57);
    }
    // Left wall test, right wall control, then clip away the baffle by range.
    const source=[5.625,3.45,5.48];
    for(const [x,end] of [[5.34375,1],[6.09375,1],[5.34375,.39]])
        input.push(...source,0,...sub([x,3.48125,8.765],source),end);
    const rays=new Float32Array(input);
    const expected=Array.from({length:input.length/8},(_,i)=>cast(planes,rays,8*i));
    const owner=hit=>hit.id===-1?-1:mesh[hit.id*16+3];
    assert.deepEqual(expected.slice(-3).map(owner),[400,-1,-1]);
    return {mesh,rays,xy:new Uint32Array(xy),planes,expected};
}

export function checkRays(ref,hits,timings){
    const {mesh,expected,planes,rays,xy}=ref;
    assert.equal(hits.length,expected.length*12);
    const errors=[],visits=[],tests=[],byOwner={};
    const toSource=new Map(),toOrdered=new Map();
    let metres=0,bary=0,cosine=1;
    const ties=[];
    for(let i=0;i<expected.length;i++){
        const f=hits.slice(i*12,i*12+12);
        const [distance,u,v,id,,,,owner,face,material,nodes,checked]=f;
        let h=expected[i];
        if(h.ties){
            const set=[h,...h.ties];
            ties.push({ray:i,metres:h.t*h.scale,sources:set.map(t=>t.id),ordered:id});
            h=set.find(t=>owner===mesh[16*t.id+3]&&face===mesh[16*t.id+7])??h;
        }
        const base=16*h.id;
        const label=h.id===-1?"miss":String(mesh[base+3]);
        byOwner[label]=(byOwner[label]??0)+1;
        visits.push(nodes);tests.push(checked);
        // The API returns an index into the reordered hierarchy. Authored
        // owner and local face give every triangle its unique source key.
        if(!f.every(Number.isFinite)||!Number.isInteger(id)||id< -1||id>=mesh.length/16||
            ((h.id===-1)!==(id===-1))||
            (h.id!==-1&&(owner!==mesh[base+3]||face!==mesh[base+7]||material!==mesh[base+11]))){
            errors.push({ray:i,expected:h.id,actual:id,owner,face});
            continue;
        }
        if(id===-1){
            assert.deepEqual(f.slice(0,10),[0,0,0,-1,0,0,0,0,0,0]);
            continue;
        }
        assert.equal(toSource.get(id)??h.id,h.id);
        assert.equal(toOrdered.get(h.id)??id,id);
        toSource.set(id,h.id);toOrdered.set(h.id,id);
        metres=Math.max(metres,Math.abs(distance-h.t)*expected[i].scale);
        bary=Math.max(bary,Math.abs(u-h.b),Math.abs(v-h.c));
        cosine=Math.min(cosine,dot(f.slice(4,7),planes.subarray(12*h.id,12*h.id+3)));
    }
    for(const t of ties)for(const source of t.sources){
        if(toOrdered.has(source))assert(t.ordered<=toOrdered.get(source),"Later ordered triangle won a tie");
    }
    const result={count:expected.length,ties,mirror:xy.length/2,distinctFaces:toSource.size,byOwner,maxErrorMetres:metres,
        maxBaryError:bary,minNormalDot:cosine,wrong:errors.length,firstIssue:errors[0],
        meanNodeVisits:mean(visits),meanTriangleTests:mean(tests),bruteForceTests:mesh.length/16,
        queryMs:timings,raySHA256:sha(rays)};
    console.log("reference",result);
    assert.equal(errors.length,0,"Triangle identity mismatch");
    assert(metres<.0002&&bary<.002&&cosine>.99998,"Geometric tolerance exceeded");
    assert(mean(tests)<mesh.length/16/10,"Hierarchy failed to limit intersection work");
    return result;
}

// Compare the emitted component alone. The fixture has extra incident
// light, so measurements above this floor can still be physically correct.
export function checkGloss(ref,measurements){
    const {mesh,xy,expected}=ref;
    assert.equal(measurements.length,xy.length/2);
    const deficits=[],confidence=[];
    for(let i=0;i<measurements.length;i++){
        const hit=expected[i];
        if(hit.id===-1)continue;
        const off=hit.id*16;
        const gain=mesh[off+15];
        const spectral=[mesh[off+12],mesh[off+13],mesh[off+14]];
        const emitted=gain*dot(spectral,[.2126,.7152,.0722]);
        if(emitted<.2)continue;
        const measured=measurements[i];
        assert(measured.every(Number.isFinite));
        const actual=measured[3]*dot(measured,[.2126,.7152,.0722]);
        deficits.push(Math.max(0,1-actual/emitted));
        confidence.push(measured[3]);
    }
    assert(deficits.length>150);
    return {samples:deficits.length,meanEmissionDeficit:mean(deficits),meanConfidence:mean(confidence),
        belowHalf:deficits.filter(x=>x>.5).length};
}
