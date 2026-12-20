// Capture the High-quality Sunken Relay geometry emitted by the actual
// WebAssembly renderer. This standalone tool flattens the primary view into
// a single, static, portable mesh for cross-API tests. No browser is needed.
import { readFile,writeFile } from "node:fs/promises";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";

const [file="target/wasm32-unknown-unknown/release/schwartz.wasm",out="relay3d.bin"]=process.argv.slice(2);
const meshes=new Map(),commands=[];
let api,clip,instances,solid;
const floats=(address,n)=>new Float32Array(api.memory.buffer,address,n);
const ids=(address,n)=>new Uint32Array(api.memory.buffer,address,n);
const host={
    program(){},target(){},finish(){},light_grid(){},
    mesh(id,v,bytes,i,count){
        const index=i?ids(i,count).slice():meshes.get(id).index;
        meshes.set(id,{verts:floats(v,bytes/4).slice(),index});
    },
    release(id){meshes.delete(id);},
    submit(u,len,inst,bytes){clip=floats(u,16).slice();instances=floats(inst,bytes/4).slice();},
    pass(shader,target){solid=target===6&&shader>=10&&shader<=12;},
    draws(ptr,count){
        if(!solid)return;
        for(let i=0;i<count;i++)commands.push(Array.from(ids(ptr+i*20,5)));
    }
};
({instance:{exports:api}}=await WebAssembly.instantiate(await readFile(file),{gpu:host}));
api.init(0);
api.read_scene();
const ptr=api.transfer(256),frame=floats(ptr,64),camera=frame.slice(40,46);
assert(Math.abs(camera[0]-1.4)<0.001&&Math.abs(camera[2]-17.4)<0.001,"Use a build with Sunken Relay");
frame.fill(0);
frame.set([1280,720,2,0,0,0,0,0,0,0,0,...camera]);
api.frame(0);
const total=commands.reduce((n,[id,first,count,indices])=>n+indices*count,0);
assert(total>500000 && total<12000000);
const vbo=new Float32Array((total+7)*16),ibo=new Uint32Array(total+9);
let nv=0,ni=0;
function add(x,y,z,nx,ny,nz,rough,metal,r,g,b,glow) {
    const row=i=>clip[i]*x+clip[i+4]*y+clip[i+8]*z+clip[i+12];
    const w=row(3),depth=(row(2)+w)*0.5;
    const k=1/(Math.hypot(nx,ny,nz)||1);
    vbo.set([row(0),row(1),depth,w,x,y,z,rough,nx*k,ny*k,nz*k,metal,r,g,b,glow],nv*16);
    return nv++;
}
const clamp=t=>Math.max(0,Math.min(1,t));
function vertex(v,offset,m,i) {
    const j=offset*12;
    const point=k=>m[i+k]*v[j]+m[i+k+1]*v[j+1]+m[i+k+2]*v[j+2]+m[i+k+3];
    const x=point(0),y=point(4),z=point(8);
    // Transform an object-space normal using the inverse transpose of the
    // orthogonal scaled basis. Nonuniform scales are frequent on the deck.
    const term=k=>v[j+3+k]/(m[i+k]**2+m[i+4+k]**2+m[i+8+k]**2||1);
    const u=term(0),t=term(1),w=term(2);
    const n=k=>m[i+k]*u+m[i+k+1]*t+m[i+k+2]*w;
    const style=v[j+11];
    let rough=m[i+16],metal=m[i+17],glow=m[i+18];
    let r=v[j+8],g=v[j+9],blue=v[j+10];
    if(style<=0||style===4||style===6){r*=m[i+12];g*=m[i+13];blue*=m[i+14];}
    if(style===-1){
        const grass=clamp((n(4)-0.58)*4.3)*clamp((49-y)/26);
        const snow=clamp((y-86)/56)*clamp(0.26+1.5*n(4));
        const ao=v[j+8]*(0.84+0.12*Math.sin(3*x+z)+0.04*Math.sin(3*z));
        r=ao*((1-snow)*(0.47-0.16*grass)+snow*0.94);
        g=ao*((1-snow)*(0.43-0.04*grass)+snow*0.97);
        blue=ao*((1-snow)*(0.41-0.22*grass)+snow);
        rough=0.82;metal=0;glow=0;
    }else if(style<=-2){
        if(style===-3||style===-6){r*=0.36;g*=0.44;blue*=0.37;}
        rough=0.79;metal=0;glow=0;
    }else if(style>0){
        if(style===3||style===4){rough=0.24;metal=0;}
        else{glow=0;rough=style===2?0.41:0.59;metal=style===2?0.84:0.2;}
    }else if(m[i+19]>=0){r*=0.42;g*=0.41;blue*=0.39;}
    return add(x,y,z,n(0),n(4),n(8),rough,metal,r*r,g*g,blue*blue,glow);
}
for(const [id,first,count,num,start] of commands){
    const {verts,index}=meshes.get(id);
    const remap=new Int32Array(verts.length/12);
    for(let instance=first;instance<first+count;instance++){
        remap.fill(-1);
        for(let k=start;k<start+num;k++){
            const item=index[k];
            if(remap[item]===-1)remap[item]=vertex(verts,item,instances,20*instance);
            ibo[ni++]=remap[item];
        }
    }
}
// The actual water pass uses a screen ray. Add two physical lake triangles
// plus a single far-sky triangle for this shared opaque benchmark material.
const lake=nv;
for(const [x,z] of [[-480,-540],[480,-540],[480,15],[-480,15]])add(x,0,z,0,1,0,0.12,0.23,0.016,0.14,0.17,-1);
for(const index of [0,1,2,2,3,0])ibo[ni++]=lake+index;
const [, , ,yaw,pitch,fov]=camera;
const scale=Math.tan(fov*Math.PI/360);
for(const [a,b] of [[-1,-1],[3,-1],[-1,3]]){
    const h=a*scale*1280/720,t=b*scale;
    const x=camera[0]+Math.sin(yaw)*(Math.cos(pitch)-t*Math.sin(pitch))+Math.cos(yaw)*h;
    const y=camera[1]+Math.sin(pitch)+t*Math.cos(pitch);
    const z=camera[2]-Math.cos(yaw)*(Math.cos(pitch)-t*Math.sin(pitch))+Math.sin(yaw)*h;
    vbo.set([a,b,0.99999988,1,x,y,z,-1,0,1,0,0,0,0,0,0],nv*16);
    ibo[ni++]=nv++;
}
assert(vbo.subarray(0,nv*16).every(Number.isFinite));
const header=Buffer.alloc(16);header.write("SCM1");header.writeUInt32LE(nv,4);header.writeUInt32LE(ni,8);
const packed=Buffer.concat([header,Buffer.from(vbo.buffer,0,nv*64),Buffer.from(ibo.buffer,0,ni*4)]);
await writeFile(out,packed);
console.log({vertices:nv,indices:ni,triangles:ni/3,draws:commands.length,sha256:createHash("sha256").update(packed).digest("hex")});
