// node benchmarks/Trace/diagram.mjs ./query-run ./corridor.png
// Uses Node and FFmpeg with drawtext. Read measured buffers only. No
// rendering engine, live browser, interpolation or image assets required.
import assert from "node:assert/strict";
import {spawnSync} from "node:child_process";
import {createHash} from "node:crypto";
import {readFileSync,writeFileSync} from "node:fs";
import {join} from "node:path";
import {gunzipSync} from "node:zlib";

const [, ,dir,out]=process.argv;
assert(dir&&out,"Pass a query result directory and a new PNG path");
const read=name=>readFileSync(join(dir,name));
const report=JSON.parse(read("report.json"));
assert.equal(report.schema,1);
assert(report.passed,"Use a completed, validated two-backend query run");
const corridor=report.reference.corridor,front=JSON.parse(gunzipSync(read("corridor-reference.json.gz")));
const cols=96,rows=52,N=cols*rows,offset=corridor.analytic;
assert.equal(front.length,corridor.rays);
assert.equal(offset,9);
assert.equal(front[offset-1][1],"open sky");
const grid=front.slice(offset,offset+N);
assert.equal(grid.length,N);
assert(grid.every(([name,label])=>(name==="doorway"||name==="wall")&&label===null));
const metres=(ray,t)=>Math.hypot(...ray.slice(4,7))*t;
const truth=grid.map(([, ,r,hits])=>hits.length?metres(r,hits[0].t):null);

function decode(backend,title){
    const trial=report.trials.find(t=>t.backend===backend),raw=gunzipSync(read(backend+"-corridor-hits.f32.gz"));
    const first=trial.results.find(r=>r.name==="corridor");
    assert.equal(first.hitsSha256,createHash("sha256").update(raw).digest("hex"));
    assert.equal(raw.length,corridor.rays*48);
    const depth=[],delta=[];
    for(const [i,[, ,ray,hits]] of grid.entries()){
        const k=(i+offset)*48,valid=raw.readFloatLE(k+12)!==-1;
        assert.equal(valid,hits.length>0);
        const t=raw.readFloatLE(k);
        depth.push(valid?metres(ray,t):null);
        delta.push(valid?metres(ray,Math.abs(t-hits[0].t))*1e6:null);
    }
    const ordered=delta.filter(x=>x!==null).sort((a,b)=>a-b);
    const p95=ordered[Math.ceil(ordered.length*.95)-1],max=ordered.at(-1);
    const metric=x=>x.toFixed(3);
    return {title,depth,delta,p95,max,legend:"P95   "+metric(p95)+" µm       MAX   "+metric(max)+" µm"};
}
const gpu=decode("webgpu","WebGPU compute"),cpu=decode("webgl2","WebAssembly");
const W=1920,H=1080,scale=6,span=cols*scale,raster=Buffer.alloc(W*H*3);
const white="f7f7f5",light="bdc7d2",amber="ff8250",green="87d8c3",line="303641",dark="0e1013";
const rgb=hex=>[0,2,4].map(i=>parseInt(hex.slice(i,i+2),16));
function rect(x,y,w,h,colour){
    const ink=Array.isArray(colour)?colour:rgb(colour);
    for(let row=y;row<y+h;row++){
        const start=(row*W+x)*3;
        raster.fill(Buffer.from(ink),start,start+w*3);
    }
}
const labels=[];
function label(x,y,size,text,colour=white,bold=false){
    // All interpolated content is a numeric measurement or a hex digest.
    assert(!/[;:[\]'%\\]/.test(text));
    const font=bold?"DejaVu Sans\\:style=Bold":"DejaVu Sans";
    labels.push("drawtext=font='"+font+"':x="+x+":y="+y+":fontsize="+size+
        ":fontcolor=0x"+colour+":text='"+text+"'");
}
function ramp(stops){
    const table=stops.map(([x,hex])=>[x,rgb(hex)]);
    return value=>{
        if(value===null)return [6,8,13];
        const right=table.findIndex(([x])=>value<=x);
        if(right<0)return table.at(-1)[1];
        if(right===0)return table[0][1];
        const [l,a]=table[right-1],[r,b]=table[right];
        return a.map((v,k)=>Math.round(v+(b[k]-v)*(value-l)/(r-l)));
    };
}
const distance=ramp([[3,"f6a96a"],[4.6,"ae534e"],[5,"91e6cd"],[7,"47869c"],[10,"243656"]]);
const residual=ramp([[0,"141d2b"],[.05,"284e71"],[.15,"368f9f"],[.3,"82c8a9"],[.5,"f0d07a"],[1,"ff814b"]]);
function map(x,y,data,ink){
    for(let i=0;i<N;i++)rect(x+(i%cols)*scale,y+(rows-1-Math.floor(i/cols))*scale,scale,scale,ink(data[i]));
}
function legend(y,ink,start,end,ticks){
    for(let i=0;i<span;i++)rect(52+i,y,1,16,ink(start+(end-start)*i/(span-1)));
    for(const [at,text,shift] of ticks){
        const x=52+Math.round((at-start)/(end-start)*(span-1));
        rect(x,y+17,1,7,light);
        label(x-shift,y+32,20,text,light);
    }
}
rect(0,0,W,H,dark);
label(52,37,20,"SCHWARTZ     /     08.3     /     TRIANGLE TRACING",amber,true);
label(52,83,48,"Where rays hit the corridor",white,true);
label(1115,58,24,"Each square is one ray in a 96 × 52 grid.",white);
label(1115,98,24,"All three maps use the same 4,992 directions.",light);
rect(52,157,W-104,1,line);
for(const [i,panel] of [{title:"Float64 reference",depth:truth},gpu,cpu].entries()){
    const x=52+620*i;
    label(x,191,28,panel.title,white,true);
    map(x,240,panel.depth,distance);
    if(i===0)continue;
    label(x,600,26,"Absolute distance error",white,true);
    map(x,650,panel.delta,residual);
    label(x,985,22,panel.legend,green,true);
}
label(52,600,26,"Distance to first surface",white,true);
legend(658,distance,3,10,[[3,"3 m",0],[5,"5 m",19],[7,"7 m",19],[10,"10 m +",71]]);
label(52,756,26,"Absolute error in micrometres",white,true);
legend(814,residual,0,1,[[0,"0",0],[.25,"0.25",24],[.5,"0.50",24],[.75,"0.75",24],[1,"1 +",31]]);
label(52,924,22,"The door frame is 3 m ahead. The rail is 5 m",light);
label(52,959,22,"ahead and the facing wall is 9 m away.",light);
rect(52,1030,W-104,1,line);
label(52,1048,17,"Reference from exhaustive line and triangle tests. Statistics cover only the displayed rays.",light);
label(1530,1048,17,"SDK    "+report.sdk.sha256.slice(0,16),light);
const proc=spawnSync("ffmpeg",["-v","error","-nostdin","-f","rawvideo","-pix_fmt","rgb24","-s",W+"x"+H,
    "-i","pipe:0","-filter_threads","1","-vf",labels.join(","),"-threads:v","1","-frames:v","1",
    "-f","image2pipe","-c:v","png","pipe:1"],{input:raster,maxBuffer:8<<20});
assert.equal(proc.status,0,String(proc.stderr??proc.error));
writeFileSync(out,proc.stdout,{flag:"wx"});
console.log(out,"grid only",N,"rays",gpu.title,gpu.legend,cpu.title,cpu.legend);
