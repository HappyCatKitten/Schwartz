// node tests/water_gpu.mjs [SDK.mjs] [--hardware] [--lake | --swell] [--timing]
// Without an SDK the default build exercises both water materials, shadows,
// indirect light, reflections and temporal upscaling. --lake checks water alone.
import {execFileSync} from "node:child_process";
import {mkdtempSync,readFileSync,rmSync} from "node:fs";
import {tmpdir} from "node:os";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";

const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT ?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href : "playwright");
const flags=process.argv.slice(2);
function bundle() {
    const file=flags.find(arg=>!arg.startsWith("--"));
    if(file)return readFileSync(file,"utf8");
    const dir=mkdtempSync(join(tmpdir(),"schwartz-water-"));
    try {
        const path=join(dir,"test.mjs");
        const modules=flags.includes("--timing")?"webgpu,swell,storm_sky,weather,cinematic,aerial,shadows,profiling":
            flags.includes("--lake")?"webgpu,water":
            "webgpu,ocean,shadows,indirect,reflections,upscale"+(flags.includes("--swell")?",swell,storm_sky":"");
        execFileSync(PYTHON||"python3",["build.py","--modules",modules,"--sdk-only","--sdk",path],
            {cwd:fileURLToPath(new URL("../",import.meta.url))});
        return readFileSync(path,"utf8");
    } finally {
        rmSync(dir,{recursive:true,force:true});
    }
}

async function compare(source) {
    const check=(ok,message)=>{if(!ok)throw Error(message)};
    const url=URL.createObjectURL(new Blob([source],{type:"text/javascript"}));
    const {createEngine}=await import(url);
    URL.revokeObjectURL(url);
    // Compare scene-linear half floats in top-down order, including
    // non-aligned mirror widths and the resolved logarithmic depth.
    async function read(e,slot) {
        const {targets,gl,gpu,textures}=e.device;
        const {width:w,height:h,fbo}=targets[slot],stride=4*w;
        const out=new Float32Array(stride*h);
        if(gl) {
            const data=new Float32Array(out.length);
            const bound=gl.getParameter(gl.READ_FRAMEBUFFER_BINDING);
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,fbo);
            gl.readPixels(0,0,w,h,gl.RGBA,gl.FLOAT,data);
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,bound);
            check(!gl.getError(),"Failed HDR readback");
            for(let y=0;y<h;y++)out.set(data.subarray(y*stride,(y+1)*stride),(h-y-1)*stride);
        } else {
            const bytesPerRow=Math.ceil(stride/128)*256;
            const buffer=gpu.createBuffer({size:bytesPerRow*h,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
            try {
                const encoder=gpu.createCommandEncoder();
                encoder.copyTextureToBuffer({texture:textures[slot].tex},{buffer,bytesPerRow},[w,h]);
                gpu.queue.submit([encoder.finish()]);
                await buffer.mapAsync(GPUMapMode.READ);
                const bytes=buffer.getMappedRange();
                for(let y=0;y<h;y++) {
                    if(typeof Float16Array!=="undefined") {
                        out.set(new Float16Array(bytes,y*bytesPerRow,stride),y*stride);
                    } else {
                        const row=new Uint16Array(bytes,y*bytesPerRow,stride);
                        for(let x=0;x<stride;x++){
                            const v=row[x],exp=(v>>10)&31,m=v&1023;
                            check(exp!==31,"Nonfinite half float");
                            out[y*stride+x]=(v&32768?-1:1)*(exp?(1024+m)*2**(exp-25):m*2**-24);
                        }
                    }
                }
            } finally { buffer.destroy(); }
            if(e.device.error)throw e.device.error;
        }
        check(out.every(Number.isFinite),"Nonfinite HDR value in slot "+slot);
        return out;
    }
    function difference(a,b) {
        check(a.length===b.length,"Render sizes differ");
        let sum=0,depth=0,large=0;
        for(let i=0;i<a.length;i+=4) {
            let peak=0;
            for(let j=0;j<3;j++) {
                const error=Math.abs(a[i+j]-b[i+j]);
                sum+=error;peak=Math.max(peak,error);
            }
            depth+=Math.abs(a[i+3]-b[i+3]);
            if(peak>.25)large++;
        }
        const count=a.length/4;
        return {mean:sum/(3*count),depth:depth/count,large:large/count};
    }
    let isolateRain=false,skipped=0;
    async function checkSwell(e,images,box) {
        const {canvas,settings}=e, results={};
        const rejects=fn=>{let bad=false;try{fn()}catch{bad=true}check(bad,"Accepted malformed swell settings")};
        check(e.sampleSwell(0,0)===null,"Disabled ocean returned a swell particle");
        const ranges={amplitude:[.6,1.8],speed:[.4,1.5],steepness:[.45,1.36],
                      foam:[.2,1.8],roughness:[.12,.62],clarity:[.94,.39]};
        // Independent, source-space evaluation. Move each undisturbed
        // particle to its displaced point before querying Eulerian height.
        function source(t,time) {
            const gain=key=>ranges[key][0]*(1-t)+ranges[key][1]*t;
            const trains=[[1,.1,.6,30,.7,.18],[.3,.96,.3,15,1,.12]].map(([x,z,a,w,s,q])=>{
                const norm=Math.hypot(x,z);
                return {dx:x/norm,dz:z/norm,a:a*gain("amplitude"),k:2*Math.PI/w,
                        omega:s*gain("speed"),q:q*gain("steepness")};
            });
            return (x,z)=>{
                let height=0,ox=0,oz=0,vx=0,vy=0,vz=0,nx=0,nz=0;
                for(const {dx,dz,a,k,omega,q} of trains) {
                    const phase=k*(x*dx+z*dz)+omega*time;
                    const rise=a*Math.sin(phase), run=a*Math.cos(phase);
                    height+=rise;
                    ox+=dx*q*run;oz+=dz*q*run;
                    vx-=dx*q*omega*rise;vy+=omega*run;vz-=dz*q*omega*rise;
                    nx-=dx*k*run;nz-=dz*k*run;
                }
                const len=Math.hypot(nx,1,nz);
                return {height,ox,oz,velocity:[vx,vy,vz],normal:[nx/len,1/len,nz/len]};
            };
        }
        let maxError=0;
        for(const t of [0,.28,.7,1]) {
            const time=4.7;
            e.setSwell({intensity:t,time,ranges});
            const particle=source(t,time);
            for(let i=0;i<30;i++) {
                const x=.8*i-9,z=.37*i-4, ref=particle(x,z);
                const p=e.sampleSwell(x+ref.ox,z+ref.oz);
                const error=a=>Math.max(...p[a].map((v,j)=>Math.abs(v-ref[a][j])));
                maxError=Math.max(maxError,Math.abs(p.height-ref.height),error("normal"),error("velocity"));
                check(Number.isFinite(p.compression),"Invalid surface compression");
            }
        }
        results.sampleError=maxError;
        check(maxError<1e-5,"Sampler disagrees with displacement or velocity reference");
        const before=e.sampleSwell(2,-4).height;
        for(const value of [{speed:NaN},{amplitude:1e10},{intensity:-1},{time:-2},{waveA:{direction:[0,0]}},
            {waveB:{wavelength:0}},{waveA:{steepness:1,wavelength:2}},{ranges:{foam:[1,3]}},
            {ranges:{amplitude:[1,null]}},{ranges:{roughness:[1]}},{ranges:{colour:[0,1]}}])
            rejects(()=>e.setSwell(value));
        rejects(()=>e.sampleSwell(0,0,Infinity));
        check(e.sampleSwell(2,-4).height===before,"Invalid input changed active waves");
        e.setRenderScale?.(100);
        e.taa=false;e.quality=2;e.resolution=1;e.debug=0;
        canvas.width=320;canvas.height=180;
        e.camera=[0,102.2,12,0,-.17,55];
        e.actors=[];e.updateActors();settings[9]=100;settings[38]=3;e.updateSettings();
        const shot=async(name,preset)=>{
            e.setSwell(preset);e.reset=true;e.draw(0);
            images[name]=await read(e,19);
            return images[name];
        };
        // Linear reference scan at 10 cm steps, then eight bisections.
        // Compare first hits independently of the GPU's adaptive search.
        function firstHit(data,at) {
            const [x,y,z,,pitch,fov]=e.camera;
            const {width:w,height:h}=e.device.targets[19];
            const tan=Math.tan(fov*Math.PI/360), sp=Math.sin(pitch),cp=Math.cos(pitch);
            const errors=[];
            let misses=0,up=0;
            for(let i=3;i<h;i+=11)for(let j=4;j<w;j+=11) {
                const a=(2*(j+.5)/w-1)*tan*canvas.width/canvas.height,b=(1-2*(i+.5)/h)*tan;
                const len=Math.hypot(a,b,1), dx=a/len,dy=(sp+cp*b)/len,dz=(-cp+sp*b)/len;
                if(dy>0.36)continue;
                const above=t=>{
                    const px=x+t*dx,pz=z+t*dz;
                    let u=px,v=pz;
                    for(let k=0;k<4;k++){
                        const p=at(u,v);
                        u=px-p.ox;v=pz-p.oz;
                    }
                    return y+t*dy-settings[9]-at(u,v).height;
                };
                const distance=2**(13*data[4*(i*w+j)+3])-1;
                let hi=.1;
                while(hi<40&&above(hi)>0)hi+=.1;
                if(hi>=40){if(distance<39.8)misses++;continue;}
                let lo=hi-.1;
                for(let k=0;k<8;k++) {
                    const half=(lo+hi)*.5;
                    if(above(half)>0)lo=half;else hi=half;
                }
                if(dy>0)up++;
                const target=(lo+hi)*.5;
                const error=Math.abs(distance-target)/(1+target);
                errors.push(error);
                if(error>.01)misses++;
            }
            errors.sort((a,b)=>a-b);
            return {hits:errors.length,up,misses,p95:errors[Math.floor(errors.length*.95)]};
        }
        const options={intensity:.7,time:2.7,ranges};
        const legacy=await shot("legacy",null);
        const lit=await shot("swell",options);
        results.surface=firstHit(lit,source(.7,2.7));
        const disabled=await shot("disabled",null);
        check(difference(disabled,legacy).mean<.00005,"Legacy ocean changed on disable");
        results.swell=difference(lit,legacy);
        check(results.swell.mean>.007&&results.swell.depth>.001,"No displacement visible");
        const moved=await shot("drift",{...options,time:3.3});
        check(difference(moved,lit).mean>.003,"Swell clock did not advance");
        const bare=await shot("bare",{...options,ranges:{...ranges,foam:[0,0]}});
        const glossy=await shot("glossy",{...options,ranges:{...ranges,roughness:[.01,.01]}});
        results.foam=difference(bare,lit);
        results.glitter=difference(glossy,lit);
        check(results.foam.mean>.0005&&results.foam.depth===0,"Foam missing or displaced geometry");
        check(results.glitter.mean>.0001&&results.glitter.depth===0,"Missing roughness response");
        e.camera=[-3,99.9,-3,0,.01,55];
        const trough=await shot("trough",{intensity:1,time:0,ranges});
        results.trough=firstHit(trough,source(1,0));
        check(results.trough.up>6,"Missing positive-elevation crests");
        e.camera=[3,100.1,3,0,-.18,55];
        const inside=await shot("inside",{intensity:1,time:0,ranges});
        settings[38]=0;e.updateSettings();
        results.under=difference(inside,await shot("insideDry",{intensity:1,time:0,ranges}));
        check(results.under.depth<.0001&&results.under.mean>.01,"Submerged eye must attenuate the bed without moving it");
        settings[38]=3;e.updateSettings();
        for(const scan of [results.surface,results.trough])
            check(scan.hits>220&&scan.misses<=2&&scan.p95<.005,"First visible surface disagrees with ray reference");
        e.camera=[0,102.2,12,0,-.17,55];
        e.quality=0;
        const low=await shot("low",options);
        check(difference(low,lit).depth<.0001,"Low quality changed wave timing");
        e.quality=1;
        box([0,97,5],[60,.5,70],[.85,.66,.28],.75);e.updateActors();
        const clear=await shot("clear",{...options,ranges:{...ranges,clarity:[1,1]}});
        const murky=await shot("murky",{...options,ranges:{...ranges,clarity:[.1,.1]}});
        results.clarity=difference(clear,murky);
        check(results.clarity.mean>.003&&results.clarity.depth===0,"Missing water transmission");
        if(e.modules.includes("storm_sky")) {
            // Freeze the water and sky, remove actors and read before the
            // particle pass. Only the simulated impact clock still runs.
            isolateRain=true;
            const start=skipped;
            e.quality=2;e.actors=[];e.updateActors();
            e.setSwell({time:0,amplitude:0});
            const snapshot=async dt=>{e.draw(dt);return read(e,19)};
            const rainPair=async(key,rain,height)=>{
                e.camera=[0,settings[9]+height,12,0,-1.15,55];
                e.setWeather({rain,wetness:0,clouds:.81,mist:0,wind:[0,0]});
                e.reset=true;
                const a=await snapshot(0);
                const b=await snapshot(.048);
                images[key]=b;
                const delta=difference(a,b);
                let flecks=0;
                for(let i=0;i<a.length;i+=4)if(Math.abs(a[i+1]-b[i+1])>.055)flecks++;
                return {mean:delta.mean,depth:delta.depth,flecks};
            };
            const dry=await rainPair("drySky",0,2.2);
            const light=await rainPair("sprinkle",.22,2.2);
            const heavy=await rainPair("downpour",1,2.2);
            const far=await rainPair("remote",1,33);
            results.impacts={dry,light,heavy,far};
            isolateRain=false;
            check(skipped>start,"Failed to isolate the water path");
            check(!dry.mean&&!far.mean&&!light.depth&&!heavy.depth,"Dry, far or depth buffers changed");
            check(light.mean>.00007&&heavy.mean>1.8*light.mean&&heavy.flecks>75&&heavy.flecks>light.flecks,
                "No intensity response in water impacts "+JSON.stringify(results.impacts));
            e.setWeather(null);
        }
        e.quality=3;canvas.width=337;canvas.height=193;
        e.taa=e.modules.includes("taa");
        await shot("swellResize",{time:1.75});
        return results;
    }
    async function run(backend) {
        const canvas=document.createElement("canvas");
        canvas.width=320;canvas.height=180;
        // Isolate near-water surface response by selectively suppressing
        // the later airborne particle draw in the Wasm host, without
        // modifying the shader, weather inputs or renderer code.
        const instantiate=WebAssembly.instantiate;
        WebAssembly.instantiate=(module,imports)=>{
            const pass=imports.gpu?.pass;
            if(pass)imports.gpu.pass=(id,...args)=>{
                if(isolateRain&&id===13){skipped++;return;}
                pass(id,...args);
            };
            return instantiate(module,imports);
        };
        let e;
        try{e=await createEngine(canvas,0,{backend});}
        finally{WebAssembly.instantiate=instantiate;}
        try {
            check(e.backend===backend&&e.device.hdr,"Requires "+backend+" with HDR");
            check(e.modules.includes("water"),"Missing water feature");
            if(e.mountSurfaces)await e.mountSurfaces({version:1,layers:[],materials:[[1,1,1,-1,.2,0,0,0,0,0,0,0]]},
                ()=>{throw Error("Unexpected material image")});
            e.setRenderScale?.(100);
            e.quality=2;e.resolution=1;e.taa=false;
            e.actors=[];e.camera=[0,102.2,12,0,-.17,55];
            const settings=e.settings;
            for(const i of [7,15,16,19,20,21,22,30,31,36,37,39])settings[i]=0;
            settings[2]=30;settings[3]=43;settings[4]=3;
            settings[9]=100;settings[10]=.9;settings[11]=.65;
            settings[17]=.5;settings[18]=.5;settings[38]=1;
            settings[32]=.02;settings[33]=.22;settings[34]=.3;
            function box(p,size,rgb,emission) {
                const a=e.createActor(0,p);
                a.splice(9,10,...size,...rgb,.35,0,emission,-1);
                e.addActor(a);
            }
            box([0,96.5,0],[60,1,70],[.5,.4,.3],0);
            box([-2,102,0],[2,4,2],[1,0,0],4);
            box([2.5,101,2],[1.5,2,2],[.02,.08,.8],1);
            // This bright submerged marker must never enter the reflection.
            box([0,98.8,2],[1.5,1.3,1.5],[0,1,0],6);
            const lamp=e.createActor(15,[2,102,3]);
            lamp.splice(12,3,.1,.4,1);lamp[17]=6;lamp[27]=5;
            e.addActor(lamp);
            e.updateActors();e.updateSettings();
            const images={};
            async function shot(key,dt=0,count=1) {
                for(let i=0;i<count;i++) {
                    if(key==="moving")e.camera[0]+=.025;
                    e.draw(dt);
                }
                images[key]=await read(e,19);
            }
            await shot("lake");
            images.mirror=await read(e,21);
            let red=0,leak=0;
            for(let i=0;i<images.mirror.length;i+=4) {
                const r=images.mirror[i],g=images.mirror[i+1];
                if(r>2&&r>g*4&&i>images.mirror.length/2)red++;
                if(g>3&&g>r*4)leak++;
            }
            check(red>40&&!leak,"Incorrect mirror projection or submerged marker leaked");
            // At quality 2 a fixed camera normally reuses its mirror for three frames.
            // A camera move must refresh immediately, even at a fixed clock.
            e.camera[0]=1.5;
            await shot("pan");
            images.panMirror=await read(e,21);
            check(difference(images.mirror,images.panMirror).mean>.03,"Stale planar camera");
            e.camera[0]=0;
            if(e.modules.includes("ocean")) {
                settings[38]=3;e.updateSettings();
                await shot("ocean");
            }
            const wet=images.ocean||images.lake;
            await shot("waves",1/30,5);
            settings[38]=0;e.updateSettings();
            await shot("dry");
            settings[38]=e.modules.includes("ocean")?3:1;e.updateSettings();
            e.quality=0;
            await shot("fallback");
            e.quality=1;e.camera[1]=98.5;
            await shot("under");
            const material=settings[38];
            settings[38]=0;e.updateSettings();
            await shot("underDry");
            settings[38]=material;e.updateSettings();
            e.camera[1]=102.2;e.camera[0]=1.8;
            canvas.width=354;canvas.height=202;
            await shot("resized");
            check(e.device.targets[21].width===118&&e.device.targets[21].height===67,"Stale planar target");
            images.movedMirror=await read(e,21);
            if(e.modules.includes("shadows")) {
                e.debug=6;await shot("shadows");e.debug=0;
            }
            if(e.modules.includes("taa")) {
                e.api.rewind_effects?.();e.setRenderScale?.(67);
                e.quality=2;e.taa=true;e.reset=true;
                await shot("moving",1/60,8);
                images.history=await read(e,18);
            }
            const signals={dry:difference(wet,images.dry),motion:difference(wet,images.waves),
                fallback:difference(images.waves,images.fallback),underside:difference(images.under,images.underDry)};
            check(signals.dry.mean>.04&&signals.dry.depth>.03,"No visible water intersection");
            check(signals.motion.mean>.0005,"Surface did not respond to elapsed time");
            check(signals.fallback.mean>.003,"Planar reflection was missing or never switched off");
            check(signals.underside.mean>.01,"Missing attenuation beneath the surface");
            if(images.ocean)signals.ocean=difference(images.ocean,images.lake);
            if(images.shadows) {
                let shadowed=0,lit=0;
                for(let i=images.shadows.length/2;i<images.shadows.length;i+=4) {
                    if(images.shadows[i]<.3)shadowed++;
                    if(images.shadows[i]>.7)lit++;
                }
                check(shadowed>200&&lit>1000,"Missing sunlight or shadow on the water plane");
                signals.shadows={shadowed,lit};
            }
            if(signals.ocean)check(signals.ocean.mean>.02&&signals.ocean.depth>.0003,
                "Swell did not displace the water plane");
            if(e.setSwell)signals.gerstner=await checkSwell(e,images,box);
            return {images,signals};
        } finally {e.dispose();}
    }
    const a=await run("webgl2"),b=await run("webgpu");
    const errors={};
    for(const key in a.images) {
        const error=errors[key]=difference(a.images[key],b.images[key]);
        const mirror=key==="mirror"||key.endsWith("Mirror");
        check(error.mean<.015&&error.large<.015,"HDR mismatch in "+key+" "+JSON.stringify(error));
        // Only the composed image and temporal history carry scene depth.
        if(mirror)delete error.depth;
        else check(error.depth<.001,"Incorrect water depth in "+key);
    }
    return {signals:b.signals,errors};
}

// Optional WebGPU timestamps, measured in the same compiled program with
// the legacy and displaced ocean alternating under identical sky settings.
async function benchmark(source){
    const url=URL.createObjectURL(new Blob([source],{type:"text/javascript"}));
    const {createEngine}=await import(url);
    URL.revokeObjectURL(url);
    const canvas=Object.assign(document.createElement("canvas"),{width:1280,height:720});
    const e=await createEngine(canvas,0,{backend:"webgpu"});
    const d=e.device,gpu=d.gpu;
    if(!e.setSwell||!gpu?.features.has("timestamp-query")){
        e.dispose();
        throw Error("Swell timer requires WebGPU timestamps and the profiling module");
    }
    const count=8,batches=5,bytes=count*48;
    const querySet=gpu.createQuerySet({type:"timestamp",count:count*6});
    const buffer=gpu.createBuffer({size:bytes,usage:GPUBufferUsage.QUERY_RESOLVE|GPUBufferUsage.COPY_SRC});
    const stage=gpu.createBuffer({size:bytes,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
    try{
        e.actors=[];e.updateActors();e.taa=true;
        e.camera=[0,6.45,8,0,-.15,56];e.resolution=1;
        const cases=[];
        async function sample(){
            let idx=0,first=true;
            d.profileTimer={
                stamp(pass){
                    const record={querySet};
                    if(first){first=false;record.beginningOfPassWriteIndex=idx;}
                    if(pass.label==="lighting"||pass.label==="resolve"){
                        const k=idx+(pass.label==="lighting"?1:3);
                        record.beginningOfPassWriteIndex=k;
                        record.endOfPassWriteIndex=k+1;
                    }
                    if(pass.label==="present")record.endOfPassWriteIndex=idx+5;
                    if(Object.keys(record).length>1)pass.timestampWrites=record;
                },
                resolve(enc){
                    first=true;idx+=6;
                    if(idx===count*6){
                        enc.resolveQuerySet(querySet,0,idx,buffer,0);
                        enc.copyBufferToBuffer(buffer,0,stage,0,bytes);
                    }
                }
            };
            for(let i=0;i<count;i++)e.draw(1/60);
            d.profileTimer=null;
            if(idx!==6*count)throw Error("GPU timestamps unavailable");
            await stage.mapAsync(GPUMapMode.READ);
            const data=new BigUint64Array(stage.getMappedRange()),ms=[0,0,0];
            for(let i=0;i<data.length;i+=6) {
                ms[0]+=Number(data[i+5]-data[i]);
                ms[1]+=Number(data[i+2]-data[i+1]);
                ms[2]+=Number(data[i+4]-data[i+3]);
            }
            stage.unmap();
            if(d.error)throw d.error;
            return ms.map(v=>v/count/1e6);
        }
        for(const [quality,storm] of [[0,false],[2,false],[3,false],[3,true]]){
            e.quality=quality;
            Object.assign(e.settings,{2:-21,3:21,4:storm?1.8:5.5,5:0,6:.72,7:.0028,8:210,9:4,
                10:.71,11:.53,12:-.47,13:1.10,14:1.03,15:.23,16:.25,17:0,18:0,19:0,
                28:storm?.81:1,29:storm?.24:.74,30:0,31:.24,32:.04,33:.23,34:.31,37:0,38:3,39:0});
            e.updateSettings();e.setWeather?.({clouds:storm?.96:.38,rain:storm?.49:0,mist:storm?.21:0,wind:[8,2],wetness:0});
            const samples=[[],[]];
            for(let i=-1;i<batches;i++)for(const active of [i&1,1-(i&1)]){
                e.setSwell(active?{intensity:storm?1:.4,time:1.5}:null);
                for(let j=0;j<(i<0?6:2);j++)e.draw(1/60);
                await gpu.queue.onSubmittedWorkDone();
                if(i>=0)samples[active].push(await sample());
            }
            const [ocean,swell]=samples.map(rows=>Object.fromEntries(["frame","lighting","resolve"].map((k,i)=>
                [k,rows.map(r=>r[i]).sort((a,b)=>a-b)[batches>>1]])));
            cases.push({quality,storm,ocean,swell});
        }
        return {device:d.name,width:canvas.width,height:canvas.height,batches,count,cases};
    }finally{
        d.profileTimer=null;stage.destroy();buffer.destroy();querySet.destroy();e.dispose();
    }
}

const source=bundle(),hardware=flags.includes("--hardware");
const args=["--ignore-gpu-blocklist","--enable-gpu","--use-angle=vulkan","--enable-features=Vulkan",
    "--disable-vulkan-surface","--enable-unsafe-webgpu"];
if(!hardware)args.push("--enable-unsafe-swiftshader","--use-vulkan=swiftshader");
const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,args});
try {
    const page=await browser.newPage();
    await page.route("http://127.0.0.1/**",r=>r.fulfill({contentType:"text/html",body:"<html/>"}));
    await page.goto("http://127.0.0.1/");
    const timing=flags.includes("--timing");
    if(timing&&!hardware)throw Error("Use --hardware for wave timings");
    const results=await page.evaluate(timing?benchmark:compare,source);
    console.log(timing?"WebGPU water timings":"WebGPU water passed",JSON.stringify(results,(_,v)=>typeof v==="number"?+v.toFixed(6):v));
} finally {await browser.close()}
