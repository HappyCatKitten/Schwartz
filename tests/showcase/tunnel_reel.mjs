// Two independent temporal histories, one camera path. The encoder
// receives raw, paired swapchain pixels and never interpolates a frame.
import {createEngine} from "/sdk.mjs";
import {lightTunnel} from "/tunnel.mjs";
import {readFrame} from "/frames.mjs";

export async function reel(hardware){
    const width=960,height=540,frames=240;
    const views=[],differences=[];
    const ease=t=>.5-.5*Math.cos(Math.PI*Math.min(1,Math.max(0,t)));
    const report={width:2*width,height,frames,hz:60,taa:true,left:"ranked",right:"tiled",differences};
    try{
        for(const enabled of [false,true]){
            const canvas=Object.assign(document.createElement("canvas"),{width,height});
            const e=await createEngine(canvas,0,{backend:"webgpu"});
            if(hardware&&(e.device.gpu.adapterInfo?.isFallbackAdapter||/swiftshader|llvmpipe/i.test(e.device.name)))
                throw Error("Hardware WebGPU is required");
            const {shuttle}=lightTunnel(e,true);
            views.push({e,first:e.actors.indexOf(shuttle),enabled});
            e.taa=true;
            e.setTiledLights(enabled);
            e.api.rewind_effects();
            e.reset=true;
        }
        const rgba=new Uint8Array(width*height*8),stride=width*4;
        for(let frame=-12;frame<frames;frame++){
            const t=Math.max(frame,0)/(frames-1),u=ease(t);
            const x=-6.1+9.25*ease((t-.03)/.80);
            const camera=[.4+.28*Math.sin(Math.PI*t),11.41-.27*u,8.5-4.15*u,
                -.161+.115*u,-.052+.02*u,48+3*u];
            const pair=await Promise.all(views.map(async({e,first,enabled})=>{
                e.camera=camera;
                for(let j=first;j<first+3;j++){
                    e.actors[j][3]=x;
                    e.buffer().set(e.actors[j]);
                    if(!e.api.set_actor(j))throw Error("Invalid moving light");
                }
                e.draw(0);
                if(e.device.error||e.tiledLightStats().active!==enabled)
                    throw e.device.error??Error("Lost lighting mode");
                if(frame>=0)return readFrame(e);
            }));
            if(frame<0)continue;
            for(let y=0;y<height;y++)for(let side=0;side<2;side++)
                rgba.set(pair[side].subarray(y*stride,(y+1)*stride),(y*2+side)*stride);
            if([0,95,239].includes(frame)){
                let changed=0;
                for(let i=0;i<pair[0].length;i+=4){
                    const d=c=>Math.abs(pair[0][i+c]-pair[1][i+c]);
                    changed+=Math.max(d(0),d(1),d(2))>=12;
                }
                differences.push({frame,changed});
            }
            const result=await fetch("/frame/"+frame,{method:"POST",body:rgba});
            if(!result.ok)throw Error("Encoder failed on frame "+frame);
        }
        if(differences[1].changed<3000||differences[2].changed<3000)
            throw Error("Incomplete comparison movie "+JSON.stringify(report));
        return report;
    }finally{
        for(const {e} of views)e.dispose();
    }
}
