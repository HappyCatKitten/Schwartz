// CPU-only scheduling and copy-coordinate regression tests. Exercise the
// packaged worker program in-process. Real transfer and readback use async_transfers.mjs.
import assert from "node:assert/strict";
import {resolveObjectURL} from "node:buffer";
import {execFileSync} from "node:child_process";
import {setImmediate as tick} from "node:timers/promises";

function source(names,features){
    return execFileSync("python3",["-B","-c",`
from build import specialize, WEB
for name in ${JSON.stringify(names)}:
    print(specialize(WEB / (name + ".js"), set(${JSON.stringify(features)})))`],
        {cwd:new URL("../",import.meta.url),encoding:"utf8"});
}
const modules=["bytes","pages","jobs","surfaces","gpu-surfaces"];
const code=source(modules,["jobs","surfaces","wgsl"]);
// A surfaces-only player must keep its independent loader. A page-only
// queue must omit the bitmap path completely.
const lean=source(["surfaces","gpu-surfaces"],["surfaces","wgsl"]);
assert(!lean.includes("SurfaceTransfers"));
Function("Schwartz",lean)(class {});
const pages=source(["bytes","pages","jobs"],["jobs"]);
assert(!pages.includes("createImageBitmap"));
Function(pages)();

const gate=()=>{let open;const wait=new Promise(resolve=>{open=resolve});return {open,wait}};
const options={premultiplyAlpha:"none",colorSpaceConversion:"none"};
const sizes=new Map(),live=new Set(),transfers=[];
let delay,peak=0;
function bitmap(id,width,height,y=0){
    const value={id,width,height,y,close(){assert(live.delete(this),"Bitmap closed twice")}};
    live.add(value);peak=Math.max(peak,live.size);
    return value;
}
async function decode(blob,...args){
    if(blob instanceof Blob){
        assert.deepEqual(args,[options]);
        const id=await blob.text();
        await delay?.(id);
        if(id==="bad")throw new Error("Invalid image");
        return bitmap(id,...(sizes.get(id)??[64,64]));
    }
    const [x,y,w,h,format]=args;
    assert(live.has(blob));
    assert.deepEqual([x,w,format],[0,blob.width,options]);
    assert(y>=0&&y+h<=blob.height);
    return bitmap(blob.id,w,h,y);
}
class Worker {
    constructor(url){
        const self=this.self={
            postMessage:(data,transfer)=>{
                if(data.reply?.image){
                    assert.deepEqual(transfer,[data.reply.image]);
                    transfers.push(data.reply.image.id);
                }
                queueMicrotask(()=>this.onmessage({data}));
            }
        };
        resolveObjectURL(url).text().then(code=>Function("self","createImageBitmap",code)(self,decode));
    }
    postMessage(data){queueMicrotask(()=>this.self.onmessage({data}))}
    terminate(){}
}
class Schwartz {}
const {PageJobs,SurfaceTransfers,GpuSurfaces}=Function("Worker","Schwartz","createImageBitmap",
    code+"\nreturn {PageJobs,SurfaceTransfers,GpuSurfaces};")(Worker,Schwartz,decode);
function owner(device={},config){
    const jobs=new PageJobs(config);
    return Object.assign(new Schwartz(),{
        jobs,device,assertActive(){if(jobs.closed)throw new Error("Disposed")},
        api:{surface_table(){return 1024}},buffer(){return new Float32Array(1024)}
    });
}
const file=id=>new TextEncoder().encode(id);
const read=async id=>file(id);

{
    const e=owner(),completed=[],copied=[];
    const gate0=gate(),advanced=gate();
    delay=id=>id==="hold"?gate0.wait:undefined;
    const stage=new SurfaceTransfers(e,read,(n,m)=>{
        completed.push([n,m]);
        if(n===2)advanced.open();
    },3);
    const working=stage.upload(["hold","b","c"],(image,index,y,rows)=>{
        assert(live.has(image));
        copied.push([image.id,index,y,rows]);
    });
    await advanced.wait;
    assert.deepEqual(copied,[["b",1,0,64],["c",2,0,64]]);
    assert.equal(e.jobs.stats().running,1);
    gate0.open();
    await working;delay=null;
    assert.deepEqual(transfers,["b","c","hold"]);
    assert.deepEqual(copied[2],["hold",0,0,64]);
    assert.deepEqual(completed,[[1,3],[2,3],[3,3]]);
    const s=e.jobs.stats();
    assert.equal(s.workerImages,3);assert.equal(s.fallbackImages,0);
    assert.equal(s.maxSurfaceCopies,2);assert.equal(s.surfaceYields,1);
    assert(!s.running&&!s.bytes&&!s.queued&&!live.size&&peak<=2);
    e.jobs.close();
}
{
    const e=owner({}, {bytes:3}),gate0=gate(),entered=gate();
    delay=id=>{if(id==="large"){entered.open();return gate0.wait}};
    const controller=new AbortController();
    const images=["large","b"].map(id=>e.jobs.decodeImage(new Blob([id]),controller.signal));
    await entered.wait;
    const s=e.jobs.stats();
    assert.deepEqual([s.running,s.bytes,s.queued],[1,3,1]);
    gate0.open();
    for(const image of await Promise.all(images))image.close();
    delay=null;e.jobs.close();
}
{
    // One late decode after an unrelated failure must not publish the staging set.
    const e=owner(),gate0=gate(),started=gate();
    delay=id=>{if(id==="hold"){started.open();return gate0.wait}return started.wait};
    const stage=new SurfaceTransfers(e,read,null,2);
    await assert.rejects(stage.upload(["hold","bad"],()=>assert.fail()),/Invalid image/);
    gate0.open();await tick();await tick();
    const s=e.jobs.stats();
    assert(!live.size&&!s.running&&!s.bytes&&!s.queued);
    assert.equal(s.failed,1);assert.equal(s.cancelled,1);
    e.jobs.close();delay=null;
}
{
    const e=owner(),hang=gate();
    const stage=new SurfaceTransfers(e,()=>hang.wait,null,1);
    const working=stage.upload(["blocked"],()=>assert.fail());
    e.jobs.close();await assert.rejects(working,{name:"AbortError"});
    hang.open(file("late"));await tick();
    assert.equal(e.jobs.stats().submitted,0);
}
{
    // Non-divisible odd height catches missing final rows. Verify actual source,
    // layer and destination coordinates on both backend adapters.
    sizes.set("wide",[4096,513]);
    const pack={version:1,layers:[],materials:[Array(12).fill(0)],lightmaps:["wide"]};
    const expected=[[0,0,0,4096,256],[256,256,0,4096,256],[512,512,0,4096,1]];
    const copies=[];
    const noop=()=>{};
    const gl={getParameter:()=>8192,NO_ERROR:0,getError:()=>0,createTexture:()=>({}),
        bindTexture:noop,texImage2D:noop,texStorage3D:noop,texParameteri:noop,generateMipmap:noop,
        deleteTexture:noop,texSubImage3D(target,mip,x,y,layer,w,h,depth,format,type,source){
            assert(live.has(source));
            assert.deepEqual([mip,x,depth,source.width,source.height],[0,0,1,w,h]);
            copies.push([source.y,y,layer,w,h]);
        }};
    const fallback=owner({gl,textures:[]},{workers:0});
    await fallback.mountSurfaces(pack,read);
    assert.deepEqual(copies,expected);
    assert.equal(fallback.jobs.stats().fallbackImages,1);
    assert.equal(fallback.jobs.stats().maxSurfaceBurst,4*1024*1024);
    assert(!live.size);fallback.jobs.close();
    copies.length=0;
    let fences=0;
    const gpu={limits:{maxTextureArrayLayers:256,maxTextureDimension2D:8192},queue:{
        writeTexture:noop,onSubmittedWorkDone:async()=>{fences++},
        copyExternalImageToTexture({source,origin},{origin:to,premultipliedAlpha},[w,h]){
            assert(live.has(source)&&!premultipliedAlpha);
            assert.deepEqual([origin[0],to[0]],[0,0]);
            copies.push([origin[1],to[1],to[2],w,h]);
        }
    }};
    const d={gpu,textures:[]},e=owner(d);
    let filtered=0;
    d.surfaces=Object.assign(new GpuSurfaces(d),{
        image:()=>({tex:{destroy:noop}}),checked:async fn=>fn(),
        mips(){assert.equal(copies.length,3);filtered++}
    });
    await e.mountSurfaces(pack,read);
    assert.deepEqual(copies,expected);
    assert.equal(filtered,1);assert.equal(fences,3);
    assert.equal(e.jobs.stats().surfaceBytes,4096*513*4);
    const previous=d.textures.slice();d.surfaces.mips=noop;
    await assert.rejects(e.mountSurfaces({...pack,lightmaps:["wide","small"]},read),/Mismatched/);
    assert.deepEqual(d.textures,previous);
    assert(!e.loadingSurfaces&&!live.size);
    e.jobs.close();
}
console.log("Passed worker transfer, saturation, cancellation, rollback and exact strip checks.");
