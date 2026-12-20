// A failed shader build calls dispose before landscape storage exists.
// Verify failures during creation too. The device owns the texture table.
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {runInNewContext} from "node:vm";

const GpuSurfaces=runInNewContext(
    readFileSync(new URL("../web/gpu-surfaces.js",import.meta.url),"utf8")+"\nGpuSurfaces",
    {GPUTextureUsage:{COPY_DST:1,TEXTURE_BINDING:2,RENDER_ATTACHMENT:4},GPUBufferUsage:{UNIFORM:1,COPY_DST:2}}
);
for(const fail of ["shader","texture","landscape","late"]){
    const reason=new Error("original "+fail+" failure");
    const release=[];
    const stub={
        textures:[],
        gpu:{
            createSampler(){return {}},
            createTexture(){
                if(fail==="texture")throw reason;
                return {createView(){return {}}};
            },
            createBuffer(){
                if(fail==="landscape")throw reason;
                return {destroy(){release.push("land")}};
            }
        },
        library:{async request(){throw reason}}
    };
    const surfaces=new GpuSurfaces(stub);
    await assert.rejects(async()=>{
        try{
            if(fail==="shader")throw reason;
            await surfaces.prepare({});
        }finally{surfaces.dispose()}
    },error=>error===reason);
    assert.deepEqual(release,fail==="late"?["land"]:[]);
}
console.log("Initial shader and surface creation errors survive GPU cleanup.");
