import {execFileSync} from "node:child_process";
import {writeFileSync} from "node:fs";
import {join} from "node:path";

// SCWORLD v1, two transformed instances of one surface and a solid
// background seen through the alpha test. UV1 is zero for this rigid
// model. The authored lightmap rectangle selects a fixed test location.
export function buildSurfaceFixture(root,scratch){
    const actor=(id,kind,p,size,color)=>{
        const row=new Float32Array(32);
        row.set([id,kind,0,...p,0,0,0,...size,...color,.5,0,0,-1,0,1]);row[27]=1;
        return row;
    };
    const props=[3,0,42,15,7.6,0,1,.0039,59,0,.64,.71,-.23,1.11,1.095,.25,
        .27,1.18,.87,.28,0,0,0,2000,16,4.7,6.6,1,.85,.95,1,.31,.045,.32,.37,26,0,0,0,0];
    const vertices=[],indices=[];
    const width=24,height=16;
    for(let y=0;y<=height;y++)for(let x=0;x<=width;x++){
        const u=x/width,v=y/height;
        vertices.push(2*u-1,2*v-1,0,0,0,1,u,v,0,0,4,32);
        const i=y*(width+1)+x,up=i+width+1;
        if(x<width&&y<height)indices.push(i,i+1,up,i+1,up+1,up);
    }
    const parts=[Buffer.from("SCWORLD\x01"),new Uint32Array([3,0,1]),
        new Float32Array([...props,0,0,4,0,0,55]),
        actor(41,100,[-1.35,0,0],[1.15,1.36,1],[1,.85,1]),
        actor(42,100,[1.35,0,0],[1.12,1.17,1],[.80,1,.92]),
        actor(43,0,[0,0,-.8],[8,5,.3],[.08,.16,.34]),
        new Uint32Array([vertices.length/12,indices.length]),
        new Float32Array(vertices),new Uint32Array(indices)];
    const file=join(scratch,"test.scw");
    writeFileSync(file,Buffer.concat(parts.map(p=>Buffer.from(p.buffer,p.byteOffset,p.byteLength))));
    execFileSync("cargo",["run","--quiet","--release","--example","cook","--no-default-features",
        "--features","clusters,partition,levels,models,surfaces","--",file,
        "--out",join(scratch,"pages"),"--pages","all","--leaf","128"],{cwd:root});
}
