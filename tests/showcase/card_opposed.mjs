// The generated room includes two opposed planes, two matte receivers
// and a brighter pair behind the first receiver competing for the budget.
export async function opposed({hardware}){
    const {createEngine}=await import("/room.mjs");
    const width=512,height=288;
    const canvas=Object.assign(document.createElement("canvas"),{width,height});
    const e=await createEngine(canvas,0,{backend:"webgpu"});
    const d=e.device,{gpu}=d,errors=[];
    const check=(ok,message)=>{if(!ok)throw new Error(message)};
    const load=async file=>new Uint8Array(await(await fetch("/"+file)).arrayBuffer());
    gpu.addEventListener("uncapturederror",event=>errors.push(event.error.message));
    async function read(tex){
        const {width:w,height:h}=tex;
        const b=gpu.createBuffer({size:4*w*h,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
        try{
            const encoder=gpu.createCommandEncoder();
            encoder.copyTextureToBuffer({texture:tex},{buffer:b,bytesPerRow:4*w},[w,h]);
            gpu.queue.submit([encoder.finish()]);
            await b.mapAsync(GPUMapMode.READ);
            const bytes=new Uint8Array(b.getMappedRange().slice(0));
            if(tex.format.startsWith("bgra")){
                for(let i=0;i<bytes.length;i+=4){
                    const c=bytes[i];bytes[i]=bytes[i+2];bytes[i+2]=c;
                }
            }
            return bytes;
        }finally{b.destroy();}
    }
    // Analytic form factor for each wall-card centre, integrating cosine
    // over a 6 m square. Match the trace origin and stored emitter energy.
    function exact(x,y,tie){
        const h=15-.19-(tie?0:.25);
        const edge=(a,b)=>a/Math.hypot(a,h)*Math.atan(b/Math.hypot(a,h));
        let integral=0;
        for(const a of [x+.5,47.5-x])for(const b of [y+.5,47.5-y])integral+=edge(a,b)+edge(b,a);
        return (2**(8*24/255)-1)*.98*integral/(2*Math.PI);
    }
    function measure(name,atlas,lighting){
        const ids=new Uint32Array(atlas.buffer,64,48*48*35);
        const energy=[0,0];
        let reference=0,error=0,peakLeak=0;
        for(let y=0;y<48;y++)for(let x=0;x<48;x++){
            const expected=exact(x,y,name==="coincident");
            reference+=expected;
            for(const side of [0,1]){
                const z=side?34:4,j=x+48*(z+35*y);
                const id=(ids[j]&0xfffff)-1;
                check(id>=0&&id<9216,"Missing receiver");
                const p=4*id,factor=2**(lighting[p+3]-32)/255;
                const actual=lighting[p+2*side]*factor;
                const target=side&&name==="dark"?0:expected;
                error+=Math.abs(target-actual);
                energy[side]+=actual;
                peakLeak=Math.max(peakLeak,lighting[p+1]*factor,lighting[p+2-2*side]*factor);
            }
        }
        return {relativeL1:error/(reference*(name==="dark"?1:2)),front:energy[0]/reference,
            back:energy[1]/reference,peakLeak};
    }
    try{
        check(e.backend==="webgpu"&&e.modules.includes("layered_cards"),"Expected WebGPU layered runtime");
        check(hardware?!/llvmpipe|swiftshader|software/i.test(d.name)&&!gpu.adapterInfo?.isFallbackAdapter:
            /llvmpipe|swiftshader/i.test(d.name),"Unexpected device "+d.name);
        e.loadLevel(await load("room.scw"));
        for(const i of [4,6,7,11,15,17,19,20,21,22,30,31,35,36,37,38,39])e.settings[i]=0;
        e.settings[18]=1;e.quality=3;e.taa=false;e.resolution=1;
        e.updateSettings();e.setRadiance(false);
        e.setTransportLinks(false);
        e.setRadiosity(1);
        const result={device:d.name};
        for(const name of ["legacy","pair","swapped","coincident","dark"]){
            const bytes=await load(name+".bin");
            e.setSurfaceCache(bytes);e.configureSurfaceCache({specular:0,emission:1});
            e.camera=[0,100,.88,0,0,64];e.reset=true;
            for(let i=0;i<12;i++){
                e.draw(0);
                if(e.lightingStats().radiosity.visible===1)break;
            }
            const {surfaceCache,radiosity}=e.lightingStats();
            check(surfaceCache.cards===11520&&radiosity.visible===1,"Missing projections or lighting");
            const row=result[name]=measure(name,bytes,await read(d.textures[60].tex));
            row.cards=surfaceCache.cards;row.staticBytes=surfaceCache.staticBytes;
            {
                const means=row.rgb=[];
                for(const side of [0,1]){
                    e.camera=[0,100,side?2.87:.88,side?Math.PI:0,0,64];
                    e.api.rewind_effects();e.reset=true;
                    for(let i=0;i<16;i++)e.draw(0);
                    const final=await read(d.context.getCurrentTexture());
                    const mean=[0,0,0];
                    for(let i=0;i<final.length;i+=4)for(let k=0;k<3;k++)mean[k]+=final[i+k];
                    means.push(mean.map(s=>s/(width*height)));
                    await window.saveRoom(name,side,final.toBase64());
                }
            }
            // These fixed views show the fixture in context. Keep the two
            // central receiver crops above for channel-isolation checks.
            if(name==="legacy"||name==="pair"){
                const views={profile:[-5,100,1.875,Math.PI/2,0,72],
                    oblique:[-4.8,102.8,3.10,1.30,-.48,84]};
                for(const [pose,camera] of Object.entries(views)){
                    e.camera=camera;e.api.rewind_effects();e.reset=true;
                    for(let i=0;i<16;i++)e.draw(0);
                    const final=await read(d.context.getCurrentTexture());
                    if(pose==="profile"){
                        // Two 80x120 interior rectangles, excluding silhouettes.
                        const plate=row.profile={pixels:0,peakLeak:0,minSignal:255};
                        for(const side of [0,1])for(let y=84;y<204;y++)for(let j=0;j<80;j++){
                            const x=(side?332:100)+j,p=4*(x+y*width);
                            plate.pixels++;
                            plate.minSignal=Math.min(plate.minSignal,final[p+2*side]);
                            plate.peakLeak=Math.max(plate.peakLeak,final[p+1],final[p+2-2*side]);
                        }
                    }
                    await window.saveRoom(name,pose,final.toBase64());
                }
            }
            check(!d.error&&!errors.length,d.error?.message||errors[0]||"Invalid GPU state");
            console.log(name,JSON.stringify(row));
        }
        return result;
    }finally{e.dispose();}
}
