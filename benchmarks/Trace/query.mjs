// Test the real scene trace API. Node computes the reference on the same
// rounded Float32 inputs, without the engine, bounds tests or a spatial index.
//   node benchmarks/Trace/query.mjs --sdk ./trace.mjs --out ./run --hardware
//   node benchmarks/Trace/query.mjs --oracle-only --out ./reference
// --model defaults to examples/agent/orbiter.glb. Use CHROME_BIN and
// SCHWARTZ_PLAYWRIGHT as in tests/showcase/README.md. No network assets.
import assert from "node:assert/strict";
import {createHash} from "node:crypto";
import {mkdirSync,readFileSync,writeFileSync} from "node:fs";
import {basename,resolve} from "node:path";
import {pathToFileURL} from "node:url";
import {gzipSync} from "node:zlib";
import {parseArgs} from "node:util";

const string={type:"string"}, flag={type:"boolean"};
const {values:args}=parseArgs({options:{sdk:string,out:string,model:string,hardware:flag,
    "oracle-only":flag,runs:string,batch:string,samples:string,warmup:string,
    "model-grid":string,"webgpu-only":flag,"webgl-only":flag}});
const offline=!!args["oracle-only"];
assert(args.out&&(offline||args.sdk),"Use --sdk engine.mjs --out fresh-directory [--hardware] or --oracle-only --out fresh-directory");
assert(!(args["webgpu-only"]&&args["webgl-only"]),"Select one backend or allow both");
const integer=(name,n,min,max)=>{
    const x=Number(args[name]??n);
    assert(Number.isInteger(x)&&x>=min&&x<=max,"Invalid --"+name);
    return x;
};
const runs=integer("runs",3,1,10),grid=integer("model-grid",16,4,48);
const timing={batch:integer("batch",8192,256,131072),warmup:integer("warmup",5,1,100),
    samples:integer("samples",24,5,256)};
const backends=["webgpu","webgl2"].filter(b=>!(b==="webgpu"?args["webgl-only"]:args["webgpu-only"]));
const output=resolve(args.out),write=(name,data)=>writeFileSync(resolve(output,name),data,{flag:"wx"});
mkdirSync(output,{recursive:true});
const sha=bytes=>createHash("sha256").update(bytes).digest("hex");
const bytes=a=>Buffer.from(a.buffer,a.byteOffset,a.byteLength);
const round=n=>Number(n.toPrecision(8));
const eps=2**-23,seed=0x5ca783;
const tolerances={
    // t is the ray parameter. 64 Float32 units at its scale allow for plane
    // evaluation, reciprocal and multiply rounding. Report raw error as well.
    absoluteT:64*eps,relativeT:64*eps,normalLength:64*eps,normalDegrees:.1,
    simplex:64*eps,pointRelative:128*eps,tieRelative:64*Number.EPSILON
};
const sub=(a,b)=>Array.from(a,(v,i)=>v-b[i]);
const add=(a,b)=>a.map((v,i)=>v+b[i]);
const mul=(a,s)=>a.map(v=>v*s);
const cross=(a,b)=>[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];
const norm=v=>Math.hypot(...v);
const unit=v=>mul(v,1/norm(v));
function random(){
    let state=seed;
    return ()=>{state=(Math.imul(state,1664525)+1013904223)>>>0;return state/2**32;};
}

function scene(name){
    const records=[],rays=[],groups=[],labels=[],known=new Map();
    function triangle(a,b,c,owner,material=0,rgb=[.47,.56,.63],emission=0){
        // A unique authored face tag survives any legal BVH permutation.
        records.push(...a,owner,...b,records.length/16,...c,material,...rgb,emission);
    }
    function box(lo,hi,owner,material=0){
        const p=Array.from({length:8},(_,k)=>lo.map((x,j)=>k&(1<<j)?hi[j]:x));
        for(const [a,b,c,d] of [[0,2,3,1],[4,5,7,6],[0,4,6,2],[1,3,7,5],[0,1,5,4],[2,6,7,3]]){
            triangle(p[a],p[b],p[c],owner,material);
            triangle(p[a],p[c],p[d],owner,material);
        }
    }
    function ray(group,o,d,min=0,max=200,label=null,expected=undefined){
        if(expected!==undefined)known.set(groups.length,expected);
        groups.push(group);labels.push(label);rays.push(...o,min,...d,max);
    }
    function finish(provenance){
        const geometry=Float32Array.from(records),input=Float32Array.from(rays);
        return {name,geometry,input,groups,labels,known,provenance};
    }
    return {triangle,box,ray,finish};
}

function corridor(){
    const {box,ray,finish}=scene("corridor"),rnd=random();
    // Looking down -Z. A 2 m wide cutout is explicit geometry, with a
    // second wall behind it, not an alpha-test or a stencil hole.
    box([-5,0,-3.25],[-1,3.5,-3],1);
    box([1,0,-3.25],[5,3.5,-3],2);
    box([-1,2.25,-3.25],[1,3.5,-3],3);
    box([-9,-1,-9.25],[9,5,-9],4);
    box([-9,-.15,-9],[9,0,4],5,1);
    box([-5,0,3],[5,3,3.125],6,2);
    box([12,-.5,-2],[12.25,4,5],7,2);
    // Fine posts behind the door, plus overlapping opaque solids.
    for(let i=0;i<9;i++){
        const x=(i-4)*.3125;
        box([x-.015625,0,-5.0625],[x+.015625,1.375,-5],20+i,3);
    }
    box([-1.5,1.375,-5.0625],[1.5,1.4375,-5],30,3);
    box([1.45,.25,-7.2],[3,2.4,-5.6],40,4);
    box([1.57,.45,-6.3],[2.46,2.1,-4.8],41,5);
    ray("doorway",[.16,1.8,0],[0,0,-1],0,18,"through opening",[4,9]);
    ray("wall",[2,1.8,0],[0,0,-1],0,18,"solid jamb",[2,3]);
    ray("wall",[0,2.4,0],[0,0,-1],0,18,"lintel",[3,3]);
    ray("rail",[0,1,0],[0,-0,-1],0,18,"post centre",[24,5]);
    ray("gap",[.02,1,0],[-0,0,-1],0,18,"beside narrow post",[4,9]);
    ray("overlap",[2,1,-4],[0,0,-1],0,18,"nearest overlapping box",[41,.8]);
    ray("offscreen",[0,1.4,0],[0,0,1],0,18,"behind view",[6,3]);
    ray("offscreen",[0,1.4,0],[2,0,0],0,18,"outside view with non-unit direction",[7,6]);
    ray("miss",[0,1.4,0],[0,1,0],0,18,"open sky",null);
    for(let y=0;y<52;y++)for(let x=0;x<96;x++){
        const dx=(x+rnd())/96*6-3,dy=(y+rnd())/52*3.55-.16;
        ray(Math.abs(dx)<1&&dy>0&&dy<2.25?"doorway":"wall",
            [0,1.6,0],unit([dx,dy-1.6,-3]),.001,25);
    }
    for(let i=0;i<9;i++)for(let j=0;j<16;j++){
        const x=(i-4)*.3125,front=[0,0,-1];
        const gap=(j&1?1:-1)*.00006103515625;
        ray("rail",[x+.015625-Math.abs(gap),.2+j*.061,-4],front);
        ray("gap",[x+.015625+Math.abs(gap),.2+j*.061,-4],front);
    }
    for(let i=0;i<251;i++){
        ray("offscreen",[0,1.65,0],unit([rnd()*1.8-.9,rnd()-.5,.8]));
        ray("overlap",[1.6+.8*rnd(),.5+1.5*rnd(),-4],[0,0,-1]);
        ray("miss",[0,1.5,0],unit([rnd()-.5,rnd()-.5,1]),0,1.5);
    }
    return finish({type:"procedural",units:"metres",view:"origin (0,1.6,0), forward -Z",
        gapFromPostMetres:2**-14,railWidthMetres:1/32,seed});
}

function boundaries(){
    const {triangle,ray,finish}=scene("boundary");
    const a=[-1,-1,-4],b=[1,-1,-4],c=[1,1,-4],d=[-1,1,-4];
    triangle(a,b,c,10,7);triangle(a,c,d,11,8);
    triangle([2,0,-4],[2,0,-4],[3,0,-4],12); // zero area, retained in source count
    triangle([3,1,-6],[5,1,-6],[4,1,-6],13);
    triangle([-1,-1,-8],[1,-1,-8],[0,1,-8],14);
    triangle([2,-1,-6],[3,-1,-6],[2,1,-6],15);
    triangle([2,-1,-6],[3,-1,-6],[2,1,-6],16);
    triangle([-4,-1,-4],[-4+2**-11,-1,-4],[-4,1,-4],17);
    triangle([-65536,0,-64],[-65535,0,-64],[-65536,1,-64],16777215,16777215);
    triangle([6,0,-2],[8,0,-2],[6,2,-2],19);
    triangle([6,0,-2-2**-13],[8,0,-2-2**-13],[6,2,-2-2**-13],20);
    const origin=[.5,-.5,0],forward=[0,0,-1];
    ray("edge",[0,0,0],forward,0,12,"shared diagonal",[[10,11],4]);
    ray("edge",[-1,-1,0],forward,0,12,"shared vertex",[[10,11],4]);
    ray("edge",[1,0,0],forward,0,12,"silhouette edge",[10,4]);
    ray("overlap",[2.25,0,0],forward,0,10,"coincident faces",[[15,16],6]);
    ray("overlap",[6.5,.5,0],forward,0,10,"thin separated sheets",[19,2]);
    ray("clip",origin,forward,4,6,"minT included",[10,4]);
    ray("clip",origin,forward,0,4,"maxT included",[10,4]);
    ray("clip",origin,forward,0,4-2**-22,"one Float32 step short",null);
    ray("clip",[.125,0,0],forward,4+2**-21,10,"next layer beyond minT",[14,8]);
    ray("clip",[.5,-.5,-4],forward,0,1,"origin on surface",[10,0]);
    ray("parallel",[.5,-.5,-4],[1,0,0],0,1,"coplanar ray",null);
    ray("parallel",[.5,-.5,0],[0,1,0],0,10,"parallel outside",null);
    ray("parallel",[.5,-.5,-4+2**-17],[0,0,-(2**-15)],0,1,"small non-unit direction",[10,.25]);
    ray("winding",[.5,-.5,-5],[0,-0,2],0,1,"back face keeps winding",[10,.5]);
    ray("sliver",[-4+2**-13,0,0],forward,0,5,"sub-millimetre triangle",[17,4]);
    ray("distant",[-65535.75,.25,0],forward,0,100,"large negative coordinates",[16777215,64]);
    ray("parallel",[0,-.5,-4+2**-12],[.5,0,-(2**-12)],0,2,"oblique grazing hit",[10,1]);
    return finish({type:"analytic",units:"metres",degenerates:2,seed:null});
}

// Read the original indexed, static GLB directly. Fail closed on unsupported
// transforms or compression instead of comparing a silently different model.
function orbiter(path){
    const file=readFileSync(path),{triangle,ray,finish}=scene("model");
    assert.equal(file.readUInt32LE(0),0x46546c67);
    assert.equal(file.readUInt32LE(4),2);
    assert.equal(file.readUInt32LE(8),file.length);
    assert.equal(file.readUInt32LE(16),0x4e4f534a);
    const end=20+file.readUInt32LE(12);
    const doc=JSON.parse(file.subarray(20,end).toString());
    assert.equal(file.readUInt32LE(end+4),0x004e4942);
    const data=file.subarray(end+8,end+8+file.readUInt32LE(end));
    assert(doc.buffers.length===1&&!doc.buffers[0].uri&&data.length>=doc.buffers[0].byteLength);
    function accessor(index,position){
        const a=doc.accessors[index],v=doc.bufferViews[a.bufferView];
        assert(!a.sparse&&!a.normalized&&v.buffer===0&&!v.extensions);
        const size=({5121:1,5123:2,5125:4,5126:4})[a.componentType];
        assert(position?a.type==="VEC3"&&a.componentType===5126:
            a.type==="SCALAR"&&[5121,5123,5125].includes(a.componentType));
        const count=position?3:1,pitch=v.byteStride??size*count;
        const start=(v.byteOffset??0)+(a.byteOffset??0);
        assert(start+(a.count-1)*pitch+size*count<=(v.byteOffset??0)+v.byteLength);
        const at=i=>{
            assert(Number.isInteger(i)&&i>=0&&i<a.count);
            const p=start+pitch*i;
            return position?[data.readFloatLE(p),data.readFloatLE(p+4),data.readFloatLE(p+8)]:data.readUIntLE(p,size);
        };
        return {count:a.count,at};
    }
    const lo=[Infinity,Infinity,Infinity],hi=[-Infinity,-Infinity,-Infinity],meshes=[];
    function visit(id){
        const n=doc.nodes[id];
        assert(!n.matrix&&!n.scale&&!n.translation&&!n.rotation&&n.skin===undefined,
            "This reference reader requires baked, static coordinates");
        if(n.mesh!==undefined)for(const p of doc.meshes[n.mesh].primitives){
            assert((p.mode??4)===4&&p.indices!==undefined&&!p.targets&&!p.extensions);
            const indices=accessor(p.indices,false),pos=accessor(p.attributes.POSITION,true);
            assert.equal(indices.count%3,0);
            const material=doc.materials?.[p.material]??{};
            const base=(material.pbrMetallicRoughness?.baseColorFactor??[1,1,1]).slice(0,3);
            const strength=material.extensions?.KHR_materials_emissive_strength?.emissiveStrength??1;
            const emission=strength*Math.max(...(material.emissiveFactor??[0,0,0]));
            for(let i=0;i<indices.count;i+=3){
                const corners=[0,1,2].map(j=>pos.at(indices.at(i+j)));
                for(const v of corners)for(let k=0;k<3;k++){
                    lo[k]=Math.min(lo[k],v[k]);hi[k]=Math.max(hi[k],v[k]);
                }
                triangle(...corners,id+1,p.material??0,base,emission);
            }
            meshes.push({node:id,name:n.name,material:p.material??0,triangles:indices.count/3});
        }
        for(const child of n.children??[])visit(child);
    }
    for(const id of doc.scenes[doc.scene??0].nodes)visit(id);
    const center=mul(add(lo,hi),.5),radius=norm(sub(hi,lo))*.5,rnd=random();
    const directions=[[1,.45,.65],[-1,.24,-.56],[0,1,0],[0,0,-1],[.6,-.87,-.25]];
    for(const [i,view] of directions.entries()){
        const z=unit(view),x=unit(cross(Math.abs(z[1])>.98?[0,0,1]:[0,1,0],z)),y=cross(z,x);
        for(let v=0;v<grid;v++)for(let u=0;u<grid;u++){
            const offset=(n)=>((n+.25+.5*rnd())/grid*2-1)*radius*.85;
            const target=add(center,add(mul(x,offset(u)),mul(y,offset(v))));
            ray("view-"+i,add(target,mul(z,2*radius)),mul(z,-1),0,4*radius);
        }
    }
    return finish({type:"static-indexed-glb",asset:basename(path),sha256:sha(file),bytes:file.length,
        meshes,lo,hi,directions,grid,seed});
}

// Major-axis projection in binary64, independent of the engine's oriented
// edge tests. Solve the plane equation for t, then a 2D system for B,C.
// No AABB or visibility pruning: every ray visits every eligible triangle.
function reference(s){
    const src=s.geometry,r=s.input,total=src.length/16;
    const stride=14,planes=new Float64Array(total*stride);
    let used=0;
    for(let i=0;i<total;i++){
        const a=src.subarray(i*16,i*16+3);
        const b=sub(src.subarray(i*16+4,i*16+7),a);
        const c=sub(src.subarray(i*16+8,i*16+11),a);
        const n=cross(b,c);
        if(n[0]===0&&n[1]===0&&n[2]===0)continue;
        const k=n.map(Math.abs).indexOf(Math.max(...n.map(Math.abs)));
        const u=(k+1)%3,v=(k+2)%3;
        planes.set([...n,...a,u,v,b[u],b[v],c[u],c[v],n[k],i],used);
        used+=stride;
    }
    const refs=[],groups={},start=performance.now();
    const tiny=tolerances.tieRelative;
    for(let i=0;i<r.length;i+=8){
        const hits=[];
        let nearest=Infinity;
        for(let j=0;j<used;j+=stride){
            const nx=planes[j],ny=planes[j+1],nz=planes[j+2];
            const den=nx*r[i+4]+ny*r[i+5]+nz*r[i+6];
            if(den===0)continue;
            const t=(nx*(planes[j+3]-r[i])+ny*(planes[j+4]-r[i+1])+nz*(planes[j+5]-r[i+2]))/den;
            if(t<r[i+3]||t>r[i+7])continue;
            const tied=Math.abs(t-nearest)<=tiny*Math.max(1,Math.abs(t));
            if(t>nearest&&!tied)continue;
            const u=planes[j+6],v=planes[j+7];
            const x=(r[i+u]-planes[j+3+u])+t*r[i+4+u];
            const y=(r[i+v]-planes[j+3+v])+t*r[i+4+v];
            const b=(x*planes[j+11]-y*planes[j+10])/planes[j+12];
            const c=(y*planes[j+8]-x*planes[j+9])/planes[j+12];
            if(b< -tiny||c< -tiny||b+c>1+tiny)continue;
            if(!tied)hits.length=0;
            nearest=Math.min(nearest,t);
            const face=planes[j+13],a=face*16;
            hits.push({t,b,c,face,owner:src[a+3],material:src[a+11],normal:unit([nx,ny,nz])});
        }
        const index=i/8,key=s.groups[index];
        const stats=groups[key]??={rays:0,hits:0,misses:0,ties:0};
        stats.rays++;stats[hits.length?"hits":"misses"]++;if(hits.length>1)stats.ties++;
        refs.push(hits);
        if(s.known.has(index)){
            const expected=s.known.get(index),label=s.labels[index];
            if(expected===null)assert.equal(hits.length,0,label);
            else{
                assert(hits.length&&Math.abs(nearest-expected[1])<2e-6,label+" t="+nearest);
                const owners=Array.isArray(expected[0])?expected[0]:[expected[0]];
                assert.deepEqual(hits.map(h=>h.owner),owners,label);
            }
        }
    }
    const ms=performance.now()-start;
    const triangles=used/stride,hitCount=refs.filter(v=>v.length).length;
    assert(hitCount>0&&hitCount<refs.length,"Reference needs hits and misses");
    if(s.provenance.degenerates)assert.equal(total-triangles,s.provenance.degenerates);
    s.refs=refs;
    return {provenance:s.provenance,source:total,triangles,skipped:total-triangles,
        rays:refs.length,intersections:refs.length*triangles,hits:hitCount,misses:refs.length-hitCount,
        ties:refs.filter(v=>v.length>1).length,analytic:s.known.size,queryMs:round(ms),groups,
        recordsBytes:src.byteLength,raysBytes:r.byteLength,recordsSha256:sha(bytes(src)),raysSha256:sha(bytes(r))};
}

const cases=[corridor(),boundaries(),orbiter(args.model??"examples/agent/orbiter.glb")];
const report={schema:1,oracle:"Float64 brute force, line-plane t, dominant-axis barycentrics",
    seed,tolerances,hardware:offline?null:!!args.hardware,oracleOnly:offline,reference:{}};
for(const s of cases){
    const ref=reference(s);
    report.reference[s.name]=ref;
    const data=s.refs.map((hits,i)=>[s.groups[i],s.labels[i],Array.from(s.input.subarray(i*8,i*8+8)),hits]);
    write(s.name+"-reference.json.gz",gzipSync(JSON.stringify(data)));
    write(s.name+"-rays.f32.gz",gzipSync(bytes(s.input))); // Preserves signed zero.
    console.log("reference",s.name,ref.triangles,"triangles",ref.rays,"rays",ref.hits,"hits",
        ref.ties,"ties",ref.queryMs,"ms");
}

function distribution(a){
    if(!a.length)return null;
    const values=a.slice().sort((x,y)=>x-y),n=a.length,quantile=p=>round(values[Math.ceil(n*p)-1]);
    return {n,min:round(values[0]),mean:round(values.reduce((a,b)=>a+b)/n),
        median:quantile(.5),p95:quantile(.95),max:round(values[n-1])};
}

function compare(s,hits,stats){
    assert.equal(hits.length,s.refs.length*12);
    const errors={missed:0,falseHits:0,nonfinite:0,invalidIndex:0,wrongFace:0,wrongMetadata:0,
        outOfInterval:0,distance:0,normal:0,barycentric:0,traversal:0};
    const byDistance={},byGroup={},diagnostics=[],faceIndex=new Map(),indexFace=new Map();
    const nodeVisits=[],triangleTests=[],tError=[],worldError=[],normalError=[],simplexError=[],pointError=[];
    let observedHits=0,failedRays=0,worst=null;
    for(const [i,refs] of s.refs.entries()){
        const raw=hits.subarray(i*12,i*12+12),ray=s.input.subarray(i*8,i*8+8);
        const [t,b,c,idx,nx,ny,nz,owner,face,material,visits,tests]=raw;
        const hit=idx!==-1,issues=[];
        const group=byGroup[s.groups[i]]??={rays:0,hits:0,failed:0};
        const detail=()=>({i,group:s.groups[i],label:s.labels[i],ray:Array.from(ray),
            expected:refs,actual:Array.from(raw,x=>Number.isFinite(x)?x:String(x))});
        group.rays++;
        if(hit){observedHits++;group.hits++}
        if(!raw.every(Number.isFinite))issues.push("nonfinite");
        if(!(Number.isInteger(visits)&&visits>0&&visits<=stats.nodes&&
            Number.isInteger(tests)&&tests>=(hit?1:0)&&tests<=stats.triangles))issues.push("traversal");
        else{nodeVisits.push(visits);triangleTests.push(tests)}
        if(!hit&&refs.length)issues.push("missed");
        if(hit&&!refs.length)issues.push("falseHits");
        if(hit){
            // Ordered index is internal. Each source face observed must map
            // bijectively to one ordered slot, even across different rays.
            if(!(Number.isInteger(idx)&&idx>=0&&idx<stats.triangles)||
               (faceIndex.has(face)&&faceIndex.get(face)!==idx)||
               (indexFace.has(idx)&&indexFace.get(idx)!==face))issues.push("invalidIndex");
            faceIndex.set(face,idx);indexFace.set(idx,face);
            if(t<ray[3]||t>ray[7])issues.push("outOfInterval");
        }
        if(hit&&refs.length&&raw.every(Number.isFinite)){
            const d=Array.from(ray.subarray(4,7)),len=norm(d);
            const ref=refs.find(v=>v.face===face);
            if(!ref)issues.push("wrongFace");
            else if(ref.owner!==owner||ref.material!==material)issues.push("wrongMetadata");
            const exact=(ref??refs[0]).t,error=Math.abs(t-exact),metres=exact*len;
            const key=metres<1?"[0,1)":metres<3?"[1,3)":metres<10?"[3,10)":"[10,+inf)";
            (byDistance[key]??=[]).push(error*len);
            tError.push(error);worldError.push(error*len);
            if(!worst||error*len>worst.errorMetres)worst={errorMetres:error*len,...detail()};
            if(error>tolerances.absoluteT+tolerances.relativeT*Math.abs(exact))issues.push("distance");
            if(ref){
                const n=[nx,ny,nz],nlen=norm(n),dot=nx*ref.normal[0]+ny*ref.normal[1]+nz*ref.normal[2];
                const angle=nlen===0?180:Math.acos(Math.max(-1,Math.min(1,dot/nlen)))*180/Math.PI;
                normalError.push(angle);
                if(Math.abs(nlen-1)>tolerances.normalLength||angle>tolerances.normalDegrees)issues.push("normal");
                const v=j=>Array.from(s.geometry.subarray(face*16+j,face*16+j+3));
                const a=v(0),ab=sub(v(4),a),ac=sub(v(8),a);
                const point=add(a,add(mul(ab,b),mul(ac,c)));
                const origin=Array.from(ray.subarray(0,3));
                const err=norm(sub(point,add(origin,mul(d,exact))));
                pointError.push(err);simplexError.push(Math.max(Math.abs(b-ref.b),Math.abs(c-ref.c)));
                // For thin triangles, test the reconstructed point in world
                // units, and expose raw coefficient error for inspection.
                if(b< -tolerances.simplex||c< -tolerances.simplex||b+c>1+tolerances.simplex||
                    err>tolerances.pointRelative*Math.max(1,metres,norm(ab),norm(ac)))issues.push("barycentric");
            }
        }
        if(issues.length){
            failedRays++;group.failed++;
            for(const issue of issues)errors[issue]++;
            if(diagnostics.length<12)diagnostics.push({...detail(),issues});
        }
    }
    const tested=triangleTests.reduce((n,x)=>n+x,0),brute=s.refs.length*stats.triangles;
    return {rays:s.refs.length,observedHits,uniqueFaces:faceIndex.size,failedRays,errors,byGroup,
        absoluteT:distribution(tError),absoluteMetres:distribution(worldError),
        absoluteMetresByDistance:Object.fromEntries(Object.entries(byDistance).map(([k,a])=>[k,distribution(a)])),
        normalDegrees:distribution(normalError),maxCoefficientError:distribution(simplexError),
        reconstructedMetres:distribution(pointError),visits:distribution(nodeVisits),
        triangleTests:distribution(triangleTests),tested,brute,testedFraction:round(tested/brute),worst,diagnostics};
}

// Playwright serializes this whole function into a clean realm per launch.
// Outside the timing loop only, observe actual GPU dispatches and mapped
// readback or Wasm exports. A reported adapter alone cannot prove execution.
async function browserRun({backend,hardware,timing,scenes}){
    const check=(v,why)=>{if(!v)throw Error(why)};
    const {createEngine}=await import("/sdk.mjs");
    const canvas=Object.assign(document.createElement("canvas"),{width:128,height:72});
    document.body.append(canvas);
    const e=await createEngine(canvas,0,{backend}),d=e.device,{gpu,gl}=d,errors=[];
    gpu?.addEventListener("uncapturederror",event=>errors.push(event.error.message));
    const drain=async()=>{
        if(gpu)await gpu.queue.onSubmittedWorkDone();
        else gl.finish();
        check(!d.error&&!errors.length&&(!gl||(!gl.isContextLost()&&!gl.getError())),
            String(d.error?.message||errors[0]||"Invalid GL state"));
    };
    const source=async name=>new Float32Array(await (await fetch("/"+name+".bin")).arrayBuffer());
    const b64=a=>{
        const bytes=new Uint8Array(a.buffer,a.byteOffset,a.byteLength);
        let s="";
        for(let i=0;i<bytes.length;i+=32768)s+=String.fromCharCode(...bytes.subarray(i,i+32768));
        return btoa(s);
    };
    const statsCheck=(stats,n,retained)=>{
        check(stats.backend===(gpu?"webgpu":"wasm")&&stats.source===n&&stats.triangles===retained&&
            Number.isInteger(stats.nodes)&&(retained?stats.nodes%2===1&&stats.nodes<=2*retained-1:stats.nodes===0)&&
            stats.bytes===16+32*stats.nodes+64*retained,"Bad BVH report "+JSON.stringify(stats));
    };
    const validate=(hits,n)=>check(hits instanceof Float32Array&&hits.length===n*12,"Wrong hit buffer");
    async function observed(rays){
        const log={wasm:{},dispatch:[],submits:0,readMaps:0,copies:0,pipelines:[]};
        const undo=[],api=e.api;
        const wrap=(type,key,record)=>{
            if(!type)return;
            const old=type.prototype[key];
            type.prototype[key]=function(...args){
                record(...args);
                return old.apply(this,args);
            };
            undo.push(()=>{type.prototype[key]=old});
        };
        try{
            // Wasm exports are immutable. Use forwarding functions on the
            // engine's JS reference for one untimed call only.
            e.api=Object.fromEntries(Object.entries(api).map(([name,value])=>[name,
                typeof value==="function"?(...a)=>{
                    log.wasm[name]=(log.wasm[name]??0)+1;
                    return value(...a);
                }:value]));
            wrap(globalThis.GPUComputePassEncoder,"setPipeline",p=>log.pipelines.push(p.label));
            wrap(globalThis.GPUComputePassEncoder,"dispatchWorkgroups",(x,y=1,z=1)=>log.dispatch.push([x,y,z]));
            wrap(globalThis.GPUComputePassEncoder,"dispatchWorkgroupsIndirect",()=>log.dispatch.push("indirect"));
            wrap(globalThis.GPUQueue,"submit",()=>log.submits++);
            wrap(globalThis.GPUCommandEncoder,"copyBufferToBuffer",()=>log.copies++);
            wrap(globalThis.GPUBuffer,"mapAsync",mode=>{if(mode===GPUMapMode.READ)log.readMaps++});
            const hits=await e.traceRays(rays);
            validate(hits,rays.length/8);
            check(gpu?log.dispatch.length&&log.submits&&log.readMaps:
                !log.dispatch.length&&!log.readMaps&&Object.keys(log.wasm).some(k=>/trace|ray/i.test(k)),
                "Unverified query path "+JSON.stringify(log));
            return {log,hits:hits.slice()};
        }finally{
            e.api=api;
            for(const restore of undo)restore();
        }
    }
    async function contract(){
        const checked=[];
        const one=new Float32Array([-1,-1,-1,16777215,1,-1,-1,16777215,0,1,-1,16777215,0,1,.5,65504]);
        const ray=new Float32Array([0,0,0,0,0,0,-1,2]);
        const witness=async()=>{
            const h=await e.traceRays(ray);
            validate(h,1);
            check(h[0]===1&&h[3]===0&&h[7]===16777215&&h[8]===16777215&&h[9]===16777215,
                "Invalid edit damaged active scene");
        };
        statsCheck(e.setTraceGeometry(one),1,1);
        await witness();
        const rejected=async(name,f)=>{
            let failed=false;
            try{await f()}catch{failed=true}
            check(failed,"SDK accepted "+name);
            await witness();
            checked.push(name);
        };
        await rejected("geometry length",()=>e.setTraceGeometry(one.subarray(1)));
        for(const [name,index,value] of [
            ["coordinate",1,-1000001],["vertex NaN",6,NaN],["infinite Z",10,Infinity],
            ["owner",3,16777216],["fractional face",7,1.5],["material",11,-1],
            ["base underflow",12,-.1],["base overflow",14,1.1],
            ["emission underflow",15,-1],["emission overflow",15,65505]
        ]){
            const bad=one.slice();
            bad[index]=value;
            await rejected(name,()=>e.setTraceGeometry(bad));
        }
        // Beyond the cap by a single valid ray. Length is the only issue.
        const many=new Float32Array(131073*8);
        for(let i=0;i<many.length;i+=8)many.set(ray,i);
        await rejected("too many rays",()=>e.traceRays(many));
        await rejected("ray length",()=>e.traceRays(ray.subarray(1)));
        for(const [name,index,value] of [
            ["ray NaN",0,NaN],["unbounded maxT",7,Infinity],["negative minT",3,-1],
            ["empty interval",3,2],["reversed interval",7,-1],["zero direction",6,0],["tiny direction",6,1e-10]
        ]){
            const bad=ray.slice();
            bad[index]=value;
            await rejected(name,()=>e.traceRays(bad));
        }
        for(const [name,rec] of [["null",null],["degenerate",new Float32Array(16)]]){
            statsCheck(e.setTraceGeometry(rec),rec?1:0,0);
            const h=await e.traceRays(ray);
            validate(h,1);
            check(h[3]===-1&&h[10]===0&&h[11]===0,"Nonempty "+name+" scene");
            checked.push(name);
        }
        return checked;
    }
    try{
        check(e.backend===backend&&!!gpu===(backend==="webgpu")&&(!hardware||
            !(/swiftshader|llvmpipe|lavapipe|software raster/i.test(d.name)||gpu?.adapterInfo?.isFallbackAdapter)),
            "Unexpected adapter "+d.name);
        check(typeof e.setTraceGeometry==="function"&&typeof e.traceRays==="function","Missing triangle_trace");
        const results=[];
        for(const s of scenes){
            const records=await source(s.name+"-records"),rays=await source(s.name+"-rays");
            check(rays.length===8*s.rays&&records.length===16*s.source,"Bad binary input");
            const batch=new Float32Array(timing.batch*8);
            for(let i=0;i<timing.batch;i++){
                const j=(i%s.rays)*8;
                batch.set(rays.subarray(j,j+8),i*8);
            }
            await drain();
            const then=performance.now(),stats=e.setTraceGeometry(records),setupMs=performance.now()-then;
            statsCheck(stats,s.source,s.triangles);
            await drain();
            const {log,hits}=await observed(rays);
            await drain();
            const ms=[];
            for(let i= -timing.warmup;i<timing.samples;i++){
                const start=performance.now();
                const result=await e.traceRays(batch);
                const elapsed=performance.now()-start;
                if(i>=0)ms.push(elapsed);
                validate(result,timing.batch);
                // Catch stale outputs, partial workgroups and truncated
                // readbacks. Keep comparisons outside the timed interval.
                if(i===timing.samples-1||i===-1){
                    for(let j=0;j<result.length;j++)if(result[j]!==hits[j%hits.length])
                        throw Error("Unstable batch result at "+s.name+" float "+j);
                }
            }
            await drain();
            results.push({name:s.name,stats,setupMs,log,ms,hits:b64(hits)});
        }
        const checked=await contract();
        await drain();
        return {backend,adapter:d.name,isolated:crossOriginIsolated,modules:e.modules,results,checked};
    }finally{e.dispose()}
}

async function launch(chromium,backend,files){
    const browser=await chromium.launch({executablePath:process.env.CHROME_BIN,headless:true,
        args:["--enable-gpu","--enable-unsafe-webgpu","--ignore-gpu-blocklist",
            "--enable-features=Vulkan","--disable-dev-shm-usage","--disable-gpu-shader-disk-cache",
            ...(args.hardware?["--use-angle=vulkan","--use-vulkan=native"]:
                ["--use-angle=swiftshader","--use-vulkan=swiftshader","--enable-unsafe-swiftshader"])]});
    try{
        const page=await browser.newPage(),errors=[];
        page.on("pageerror",error=>errors.push(String(error.message).slice(0,1500)));
        page.on("console",m=>{if(m.type()==="error")errors.push(m.text().slice(0,1500))});
        await page.route("**/*",route=>{
            const url=new URL(route.request().url()),body=files.get(url.pathname);
            if(url.origin!=="http://127.0.0.1"||!body)return route.abort();
            const headers={"Cross-Origin-Opener-Policy":"same-origin","Cross-Origin-Embedder-Policy":"require-corp"};
            const contentType=url.pathname==="/"?"text/html":url.pathname==="/sdk.mjs"?
                "text/javascript":"application/octet-stream";
            return route.fulfill({contentType,headers,body});
        });
        await page.goto("http://127.0.0.1/");
        const scenes=cases.map(({name})=>{
            const {rays,source,triangles}=report.reference[name];
            return {name,rays,source,triangles};
        });
        const result=await page.evaluate(browserRun,{backend,hardware:!!args.hardware,timing,scenes});
        return {browser:browser.version(),...result,errors};
    }finally{await browser.close()}
}

async function hardwareTest(){
    const pw=process.env.SCHWARTZ_PLAYWRIGHT;
    const {chromium}=await import(pw?pathToFileURL(resolve(pw)).href:"playwright");
    const sdk=readFileSync(args.sdk);
    const files=new Map([["/sdk.mjs",sdk],["/",'<!doctype html><link rel="icon" href="data:,"><body>']]);
    for(const s of cases){
        files.set("/"+s.name+"-records.bin",bytes(s.geometry));
        files.set("/"+s.name+"-rays.bin",bytes(s.input));
    }
    const failures=[],trials=[],summary={},comparisons={};
    Object.assign(report,{sdk:{file:basename(args.sdk),bytes:sdk.length,sha256:sha(sdk)},
        timing:{...timing,runs,batchInputBytes:timing.batch*32,batchOutputBytes:timing.batch*48,
            method:"Repeated ray prefix, serial awaited traceRays including transfer, traversal and host readback. "+
                "No rendering, geometry build, instrumentation, comparison or explicit queue drain in samples.",
            setup:"Synchronous setTraceGeometry, excluding queue drain. Bytes refer to the packed BVH only.",
            units:"milliseconds",quantiles:"nearest rank",launchOrder:"alternate backend order each run"},
        failures,trials,summary,comparisons});
    const seen=new Map();
    for(let i=0;i<runs&&!failures.length;i++)for(const backend of i%2?[...backends].reverse():backends){
        try{
            const trial=await launch(chromium,backend,files);
            if(trial.errors.length)failures.push({backend,i,errors:trial.errors});
            if(!trial.isolated)failures.push({backend,i,error:"Missing high-resolution timer isolation"});
            console.log("launch",i+1,backend,trial.adapter);
            for(const result of trial.results){
                const {name,stats}=result,key=backend+"-"+name;
                const raw=Buffer.from(result.hits,"base64"),hash=sha(raw);
                delete result.hits;
                result.hitsSha256=hash;
                result.sampleMs=distribution(result.ms);
                if(!seen.has(key)){
                    seen.set(key,hash);
                    const s=cases.find(v=>v.name===name);
                    const hits=new Float32Array(raw.buffer.slice(raw.byteOffset,raw.byteOffset+raw.byteLength));
                    const comparison=compare(s,hits,stats);
                    comparisons[key]=comparison;
                    write(key+"-hits.f32.gz",gzipSync(raw));
                    if(comparison.failedRays){
                        failures.push({key,i,failedRays:comparison.failedRays,errors:comparison.errors});
                        console.error("First failure",JSON.stringify(comparison.diagnostics[0]));
                    }
                }else if(seen.get(key)!==hash){
                    failures.push({key,i,error:"Changed query bytes across clean launches"});
                    write(key+"-run"+(i+1)+"-hits.f32.gz",gzipSync(raw));
                }
                const c=comparisons[key];
                console.log(name,c.observedHits,"hits",c.failedRays,"failures",c.absoluteMetres?.max,
                    "max metres",result.sampleMs.median,"median ms",result.sampleMs.p95,"p95 ms");
            }
            trials.push({run:i+1,...trial});
        }catch(error){
            console.error(error.message);
            failures.push({backend,i,error:String(error.message).slice(0,1800)});
            // Do not repeatedly launch a broken build. Try the other
            // backend once so failures can still be attributed correctly.
        }
    }
    for(const backend of backends){
        const launches=trials.filter(t=>t.backend===backend);
        if(launches.length!==runs)failures.push({backend,error:"Incomplete launch set"});
        if(new Set(launches.map(t=>t.adapter)).size>1)failures.push({backend,error:"Adapter changed"});
        for(const s of cases){
            const set=launches.flatMap(t=>t.results.filter(r=>r.name===s.name));
            if(!set.length)continue;
            summary[backend+"-"+s.name]={launches:set.length,setupMs:distribution(set.map(r=>r.setupMs)),
                sampleMs:distribution(set.flatMap(r=>r.ms)),launchMedianMs:distribution(set.map(r=>r.sampleMs.median))};
        }
    }
    report.passed=failures.length===0;
    if(!report.passed)process.exitCode=1;
}
if(!offline)await hardwareTest();
write("report.json",JSON.stringify(report,null,2)+"\n");
