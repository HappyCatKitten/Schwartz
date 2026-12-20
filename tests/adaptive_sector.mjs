// Imported by local_lighting_webgpu.mjs --adaptive --sector <directory>.
// Run mode 4 to isolate diffuse gathering before grading and bloom.
export async function measureAdaptiveSector({name,hardware}){
    const {createEngine}=await import("/"+name+".mjs");
    const check=(ok,message)=>{if(!ok)throw new Error(message)};
    const width=576,height=324;
    const bytes=async file=>new Uint8Array(await(await fetch("/"+file)).arrayBuffer());
    const errors=[];
    const {meta,pack}=await(await fetch("/scene.json")).json();
    const cardBytes=await bytes(meta.surfaceCache.file),night=await bytes("night.scre");
    const pose=(x,y,z,a,b,c,fov)=>[x,y,z,Math.atan2(a-x,z-c),Math.atan2(b-y,Math.hypot(a-x,c-z)),fov];
    const views={
        street:pose(-13,.48,-16.55,-6.58,4.27,3.8,42),
        bridge:pose(-10.5,10.43,18.05,1.38,4.96,.89,36)
    };
    async function read(h,id){
        const {gpu,targets,textures}=h;
        const {width:w,height:y}=targets[id];
        const stride=Math.ceil(w/32)*256;
        const buffer=gpu.createBuffer({size:stride*y,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
        try{
            const encoder=gpu.createCommandEncoder();
            encoder.copyTextureToBuffer({texture:textures[id].tex},{buffer,bytesPerRow:stride},[w,y]);
            gpu.queue.submit([encoder.finish()]);
            await buffer.mapAsync(GPUMapMode.READ);
            const values=new Float16Array(buffer.getMappedRange()),data=new Float32Array(w*y*4);
            for(let row=0;row<y;row++)data.set(values.subarray(row*stride/2,row*stride/2+w*4),row*w*4);
            check(!h.error&&!errors.length,h.error?.message||errors[0]);
            return {data,w};
        }finally{buffer.destroy()}
    }
    async function frame(scale,enabled){
        const canvas=Object.assign(document.createElement("canvas"),{width:width*scale,height:height*scale});
        const e=await createEngine(canvas,0,{backend:"webgpu"});
        try{
            const h=e.device;
            check(!hardware||!(/swiftshader|llvmpipe/i.test(h.name)||h.gpu.adapterInfo?.isFallbackAdapter),
                "Requested hardware, got "+h.name);
            h.gpu.addEventListener("uncapturederror",event=>errors.push(event.error.message));
            e.quality=2;e.taa=false;e.setRenderScale(100);
            e.setRenderGraph(true,[11,55]);
            e.setAdaptiveProbes(enabled);
            e.setRadiosity(2);
            e.setRadiance(false);
            e.setHierarchicalReflections(true);
            Object.assign(e.settings,{3:-5.5,4:0,6:.89,7:.033,8:26,11:0,18:1});
            e.updateSettings();
            await e.mountSurfaces(pack,bytes);
            e.setSurfaceCache(cardBytes);
            e.setReflectionMaps(night);
            e.debug=4;
            const outputs={};
            for(const [key,view] of Object.entries(views)){
                e.reset=true;e.camera=view.slice();
                for(let i=0;i<24;i++)e.draw(0);
                const {data,w}=await read(h,19),raw=await read(h,55);
                const s=e.lightingStats();
                check(s.surfaceCache.cards>0&&s.surfaceCache.history&&e.renderGraphStats().active,
                    "Missing lighting, history or graph in "+key);
                let extra=0,base=0;
                for(let i=3;i<raw.data.length;i+=4)if(raw.data[i]>0){
                    if(((i-3)/4)%raw.w>=s.surfaceCache.probeWidth)extra++;else base++;
                }
                check(base>0&&enabled===(extra>0)&&extra<=s.adaptiveProbes.capacity,
                    "Unexpected probe occupancy in "+key);
                // Average radiance before the fixed highlight compression.
                const values=new Float32Array(width*height*3);
                for(let y=0;y<height;y++)for(let x=0;x<width;x++)for(let k=0;k<3;k++){
                    let sum=0;
                    for(let j=0;j<scale;j++)for(let i=0;i<scale;i++)
                        sum+=data[4*((y*scale+j)*w+x*scale+i)+k];
                    const c=sum/(scale*scale);
                    values[(y*width+x)*3+k]=c/(.18+c);
                }
                outputs[key]={values,extra,base};
            }
            return outputs;
        }finally{e.dispose()}
    }
    const before=await frame(1,false),after=await frame(1,true),ref=await frame(3,false);
    const results={};
    for(const key of Object.keys(views)){
        const reference=ref[key].values;
        function metrics({values,extra,base}){
            let mae=0,missing=0,bright=0,edge=0,count=0;
            for(let i=0;i<reference.length;i++){
                const v=values[i],r=reference[i],d=Math.abs(v-r);
                mae+=d;
                if(r>.01&&v<.001)missing++;
                if(r<.001&&v>.01)bright++;
                const horizontal=i%(width*3)<3*(width-1)&&Math.abs(r-reference[i+3])>.03;
                const vertical=i+3*width<reference.length&&Math.abs(r-reference[i+3*width])>.03;
                if(horizontal||vertical){edge+=d;count++}
            }
            check(Number.isFinite(mae)&&count>0,"Invalid image in "+key);
            return {base,extra,mae:mae/reference.length,edge:edge/count,missing,bright};
        }
        results[key]={regular:metrics(before[key]),adaptive:metrics(after[key])};
    }
    return results;
}
