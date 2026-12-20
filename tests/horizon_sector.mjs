// Imported by local_lighting_webgpu.mjs --sector <directory> --horizon <out>.
// Save the two authored camera poses using the compact scene and film presets.
export async function measureHorizonSector({name,hardware,day,timings,hd}){
    const {createEngine}=await import("/"+name+".mjs");
    const {prepareTour,createTour}=await import("/film.mjs");
    const {read}=await import("/read.mjs");
    const check=(ok,message)=>{if(!ok)throw new Error(message)};
    const width=timings&&!hd?960:1920,height=width*9/16;
    const bytes=async file=>new Uint8Array(await(await fetch("/"+file)).arrayBuffer());
    const errors=[];
    const {meta,pack}=await(await fetch("/scene.json")).json();
    const canvas=Object.assign(document.createElement("canvas"),{width,height});
    const e=await createEngine(canvas,0,{backend:"webgpu"});
    try{
        const h=e.device;
        check(!hardware||!(/swiftshader|llvmpipe/i.test(h.name)||h.gpu.adapterInfo?.isFallbackAdapter),
              "Requested hardware, got "+h.name);
        h.gpu.addEventListener("uncapturederror",event=>errors.push(event.error.message));
        e.quality=2;e.taa=true;e.setRenderScale(100);
        e.setRenderGraph(true);
        const gains=pack.materials.map(m=>m[7]);
        prepareTour(e,meta,pack);
        await e.mountSurfaces(pack,bytes);
        const maps=await bytes(meta.radiance.file),view=new DataView(maps.buffer);
        const stride=32+8*view.getUint32(0,true)**2;
        for(const [i,m] of pack.materials.entries()){
            const offset=8+stride*i;
            const gain=Math.min(4096,view.getFloat32(offset+8,true)*(gains[i]?m[7]/gains[i]:0)*(m[8]&8?1/Math.PI:1));
            const constants=[m[10],m[11],gain,view.getFloat32(offset+12,true),...m.slice(0,3),m[6]];
            constants.forEach((value,k)=>view.setFloat32(offset+4*k,value,true));
        }
        e.configureRadiance({...meta.radiance,maps});
        e.setSurfaceCache(await bytes(meta.surfaceCache.file));
        const tour=createTour(e,meta,true);
        e.setReflectionMaps(await bytes(day?"day.scre":"night.scre"));
        e.configureSurfaceCache({emission:meta.surfaceCache.emission??1});
        e.setExposure(tour.exposure);
        e.settings[35]=12;e.settings[36]=0;e.updateSettings();
        const results={adapter:h.name,width,height,day,cases:{}};
        const modes={legacy:null,half:{},full:{full:true}};
        async function wait(){
            await h.gpu.queue.onSubmittedWorkDone();
            check(!h.error&&!errors.length,h.error?.message||errors[0]);
        }
        for(const [index,pose] of ["street","bridge"].entries()){
            e.camera=meta.cameras[index].slice();
            const images={};
            const order=index?["full","half","legacy"]:Object.keys(modes);
            for(const mode of order){
                const key=pose+"-"+(day?"day":"rain")+"-"+mode;
                e.debug=0;e.setHorizonAO(modes[mode]);e.api.rewind_effects();e.reset=true;
                for(let i=0;i<16;i++){
                    e.draw(0);
                    if(i===15&&!timings)await savePng(key+".png",canvas.toDataURL());
                    await wait();
                }
                check(e.renderGraphStats().active&&e.lightingStats().surfaceCache.cards>0,
                    "Graph or card lighting missing in "+key);
                const row=results.cases[key]={bytes:h.targets[62].width*h.targets[62].height*4};
                if(timings){
                    e.startProfile({capacity:48});
                    for(let i=0;i<48;i++){e.draw(0);await wait()}
                    const {cpu_ms,gpu_ms}=e.stopProfile().metrics;
                    Object.assign(row,{cpu_ms,gpu_ms});
                }else{
                    images[mode]=await read(e,19);
                    e.debug=3;e.api.rewind_effects();e.draw(0);
                    await savePng(key+"-ao.png",canvas.toDataURL());
                    await wait();
                }
            }
            if(timings)continue;
            for(const mode of ["legacy","half"]){
                const a=images[mode],b=images.full;
                let sum=0,large=0;
                for(let i=0;i<a.length;i+=4){
                    let delta=0;
                    for(let c=0;c<3;c++)delta+=Math.abs(a[i+c]/(.18+a[i+c])-b[i+c]/(.18+b[i+c]))/3;
                    sum+=delta;large+=delta>.02;
                }
                check(Number.isFinite(sum)&&sum>0,"Invalid image comparison");
                results.cases[pose+"-"+(day?"day":"rain")+"-"+mode].vsFull=
                    {mae:sum/(width*height),large};
            }
        }
        return results;
    }finally{e.dispose()}
}
