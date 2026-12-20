// End-to-end local lighting, comparing scene-linear HDR before and after SSR.
//   node tests/local_lighting_webgpu.mjs [--hardware] [--sector path/to/lower-sector] [--graph | --adaptive | --horizon <out> [--day] [--timings] [--hd]]
// The optional directory is an unpacked showcase scene with index.html and chunks/.
import {chooseMode} from "./render_policy.mjs";
import {measureHorizonSector} from "./horizon_sector.mjs";
import {measureAdaptiveSector} from "./adaptive_sector.mjs";
import {execFileSync} from "node:child_process";
import {createHash} from "node:crypto";
import {mkdirSync,mkdtempSync,readFileSync,rmSync,writeFileSync} from "node:fs";
import {tmpdir} from "node:os";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";
import {gunzipSync} from "node:zlib";

const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const args=process.argv.slice(2);
const hardware=args.includes("--hardware");
const sector=args.includes("--sector")?resolve(args[args.indexOf("--sector")+1]):null;
const adaptive=args.includes("--adaptive");
const horizon=args.includes("--horizon")?resolve(args[args.indexOf("--horizon")+1]):null;
const day=!!horizon&&args.includes("--day");
const timings=args.includes("--timings");
const evidence=process.env.SCHWARTZ_GRAPH_EVIDENCE;
const graph=args.includes("--graph")||adaptive||!!horizon;
if(graph&&!sector)throw Error("--graph, --adaptive and --horizon require --sector path/to/lower-sector");
const root=fileURLToPath(new URL("../",import.meta.url));
const dir=mkdtempSync(join(tmpdir(),"schwartz-panels-"));

// The room fixture is single-layer. A published compact scene may use either
// format, independently of whether we are measuring panels, probes or AO.
function cardModule(bytes){
    const magic=bytes?.toString("latin1",0,8);
    if(magic==="SCCARDS1")return "";
    if(magic==="SCCARDS2")return ",layered_cards";
    throw Error("Missing or unsupported Lower Sector surface cache");
}

// Read the same byte ranges as the gallery. The checkout builds both
// renderers from source. Only --horizon loads the local film presets.
function unpack(folder,resources){
    const text=readFileSync(join(folder,"index.html"),"utf8");
    const {meta,pack,network}=JSON.parse(text.match(/<script id="stage" type="application\/json">(.*?)<\/script>/s)[1]);
    const version=network.compact, buffers=[];
    const capture=day?network.reflections.day:network.reflections.night;
    for(const [hash,size,spans] of [...network.shared,...version.chunks,...capture.chunks]){
        if(!/^[a-f0-9]{64}$/.test(hash))throw Error("Invalid scene chunk name");
        const block=readFileSync(join(folder,"chunks",hash+".bin"));
        if(block.length!==size||createHash("sha256").update(block).digest("hex")!==hash)
            throw Error("Damaged showcase chunk");
        let p=0;
        for(const [id,offset,n] of spans){
            const bytes=buffers[id]??=Buffer.alloc(network.lengths[id]);
            bytes.set(block.subarray(p,p+n),offset);
            p+=n;
        }
    }
    for(const [file,id] of Object.entries(version.files))
        resources.set("/"+file,file.endsWith(".webp")?buffers[id]:gunzipSync(buffers[id]));
    resources.set(day?"/day.scre":"/night.scre",gunzipSync(buffers[capture.id]));
    resources.set("/scene.json",Buffer.from(JSON.stringify({meta,pack})));
    const level=join(dir,"stage.scw");
    writeFileSync(level,gunzipSync(buffers[network.sdk.project]));
    return {level,cache:cardModule(resources.get("/"+meta.surfaceCache.file))};
}

async function exercise({name,sector,hardware,graph,timings,evidence,hd}){
    const readFrame=graph?(await import("/frames.mjs")).readFrame:null;
    const displayed=new Map();
    const {createEngine}=await import("/"+name+".mjs");
    const check=(ok,message)=>{if(!ok)throw new Error(message)};
    const width=sector?(hd&&graph?1920:576):320,height=width*9/16;
    const cases={},reference={},results={width,height,quality:2};
    const bytes=async file=>new Uint8Array(await (await fetch("/"+file)).arrayBuffer());
    const errors=[];
    const precision=x=>+x.toPrecision(4);
    // Compare every RGB component after a fixed x/(x+0.18) compression,
    // keeping the check sensitive to dim highlights without clipping HDR.
    function compare(a,b){
        let mae=0,mse=0,peak=0,changed=0;
        for(let i=0;i<a.length;i++){
            const d=Math.abs(a[i]-b[i]);
            mae+=d;mse+=d*d;peak=Math.max(peak,d);changed+=d>.01;
        }
        check(Number.isFinite(mse),"Invalid HDR value");
        return {mean:precision(mae/a.length),rms:precision(Math.sqrt(mse/a.length)),
                peak:precision(peak),changed};
    }
    // Read the two half-float targets immediately after drawing. WebGL's
    // framebuffer origin is lower left. WebGPU's copy direction is top down.
    async function read(e,id,measure=true){
        const {targets,gl,gpu,textures}=e.device;
        const t=targets[id],w=t.width,h=t.height;
        check(w===width&&h===height,"Unexpected resolution");
        let data;
        if(gl){
            data=new Float32Array(w*h*4);
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,t.fbo);
            gl.readPixels(0,0,w,h,gl.RGBA,gl.FLOAT,data);
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,null);
            check(gl.getError()===gl.NO_ERROR,"WebGL readback error");
        }else{
            const buffer=gpu.createBuffer({size:w*h*8,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
            try{
                const encoder=gpu.createCommandEncoder();
                encoder.copyTextureToBuffer({texture:textures[id].tex},{buffer,bytesPerRow:w*8},[w,h]);
                gpu.queue.submit([encoder.finish()]);
                await buffer.mapAsync(GPUMapMode.READ);
                data=new Float16Array(buffer.getMappedRange()).slice();
            }finally{buffer.destroy()}
            check(!e.device.error&&!errors.length,e.device.error?.message||errors[0]);
        }
        if(!measure){
            for(let i=0;i<data.length;i+=4)for(let c=0;c<3;c++){
                const v=data[i+c];
                check(v>=0&&Number.isFinite(v),"Invalid radiance");
            }
            return {raw:new Uint8Array(data.buffer,data.byteOffset,data.byteLength)};
        }
        const image=new Float32Array(w*h*3);
        for(let y=0;y<h;y++)for(let x=0;x<w;x++){
            const i=4*((gl?h-y-1:y)*w+x),j=3*(y*w+x);
            for(let c=0;c<3;c++){
                const v=data[i+c];
                check(v>=0&&Number.isFinite(v),"Invalid radiance");
                image[j+c]=v/(.18+v);
            }
        }
        if(graph)image.raw=new Uint8Array(data.buffer,data.byteOffset,data.byteLength);
        return image;
    }
    // An asymmetric atlas with gradients across every face and mip, plus
    // three overlapping boxes and independent radial depth in each.
    function archive(){
        const side=128,tile=side+4,count=3,w=6*tile,h=2*tile*count;
        const off=16+count*32,data=new Uint8Array(off+4*w*h);
        data.set([83,67,82,69]);
        new Uint32Array(data.buffer,4,3).set([1,count,side]);
        for(let i=0;i<count;i++)new Float32Array(data.buffer,16+i*32,8)
            .set([(i-1)*3,10,1.3,6,5,4,5,.3]);
        for(let y=0;y<h;y++)for(let x=0;x<w;x++){
            const i=(y*w+x)*4+off;
            data[i]=30+180*x/w;
            data[i+1]=20+180*y/h;
            data[i+2]=193-1.1*(x%tile);
            data[i+3]=12+24*(y%tile)/tile;
        }
        return data;
    }
    async function run(backend,enabled=false){
        const canvas=Object.assign(document.createElement("canvas"),{width,height});
        const e=await createEngine(canvas,0,{backend});
        try{
            check(e.backend===backend&&e.device.hdr,"Requested renderer unavailable");
            if(hardware)check(!/swiftshader|llvmpipe/i.test(e.device.name)&&!e.device.gpu?.adapterInfo?.isFallbackAdapter,
                "Requested hardware, got "+e.device.name);
            e.device.gpu?.addEventListener("uncapturederror",event=>errors.push(event.error.message));
            results[backend]=e.device.name;
            e.quality=2;e.taa=graph;e.setRenderScale(100);
            if(graph){
                e.setRenderGraph(enabled);
                e.setRenderGraphBatching(enabled);
                e.setRadiosity(2);
                e.setHierarchicalReflections(true);
            }
            const shots={};
            const draw=async key=>{
                e.draw(0);
                const stats=e.lightingStats();
                // The graph reuses t11, so compare the resolved HDR and both
                // temporal histories without pinning a full-size intermediate.
                const slots=graph?[17,19,18]:[11,19];
                const pixels=graph?readFrame(e):null;
                const deltaShot=graph&&["cached","noCapture","noShadow","cone"].includes(key);
                const pair=await Promise.all(slots.map((id,i)=>read(e,id,!graph||deltaShot&&i===1)));
                if(graph){
                    const rgba=await pixels;
                    if(enabled){
                        const original=displayed.get(key);
                        check(original.length===rgba.length&&rgba.every((v,i)=>v===original[i]),"Presentation changed at "+key);
                        displayed.delete(key);
                    }else displayed.set(key,rgba);
                    if(evidence&&(key==="street"||key==="route49")){
                        const output=Object.assign(document.createElement("canvas"),{width,height});
                        const ctx=output.getContext("2d"),im=ctx.createImageData(width,height);
                        im.data.set(rgba);ctx.putImageData(im,0,0);
                        const suffix=enabled?"after":"before";
                        (results.previews??={})[key+"-"+suffix]=output.toDataURL().split(",")[1];
                    }
                }
                // Retain every raw byte until comparison, but keep float RGB
                // copies only for the four lighting difference measurements.
                if(!graph)shots[key]=pair;
                else if(deltaShot)shots[key]=[null,pair[1]];
                if(graph&&enabled){
                    const {active,logicalBytes,allocatedBytes,savedBytes,prefix,merged,attachmentBytes}=e.renderGraphStats();
                    check(active&&savedBytes>=width*height*16,key+" insufficient graph reuse");
                    for(let i=0;i<slots.length;i++){
                        const a=reference[key][i].raw,b=pair[i].raw;
                        check(a.length===b.length&&a.every((v,j)=>v===b[j]),key+" graph mismatch at "+slots[i]);
                    }
                    const panels=prefix.filter(n=>n.stage==="panel").length;
                    if(key==="street")check(panels===9&&merged>=8&&attachmentBytes>=8*8*1536*1536,
                        "Expected all nine local shadow tiles in one pass");
                    if(key==="cached")check(!panels,"Warm frame encoded extra shadow tiles");
                    if(key.startsWith("route"))check(panels===9&&merged>=8,"Lost moving shadows");
                    cases[key]={matched:[0,...slots],logicalBytes,allocatedBytes,savedBytes,merged,attachmentBytes};
                    delete reference[key];
                }
                else if(graph)reference[key]=pair.map(x=>({raw:x.raw}));
                else if(backend==="webgl2")reference[key]=pair;
                else{
                    const trial=cases[key]={lighting:compare(pair[0],reference[key][0]),
                                             resolve:compare(pair[1],reference[key][1])};
                    for(const value of Object.values(trial))check(
                        value.mean<(sector?.004:.0015)&&value.rms<(sector?.024:.009),
                        key+" rendering mismatch "+JSON.stringify(trial));
                }
                return stats;
            };
            const delta=(key,other,stage=graph?1:0)=>compare(shots[key][stage],shots[other][stage]);
            if(sector){
                const {meta,pack}=await (await fetch("/scene.json")).json();
                if(!graph){
                    const opaque=new Map(meta.glassFallback.map(a=>[a[0],a]));
                    e.actors=e.actors.map(a=>opaque.get(a[0])??a);
                    e.updateActors();
                }
                Object.assign(e.settings,{3:-5.5,4:0,6:.89,7:.033,8:26,11:0});
                e.updateSettings();
                await e.mountSurfaces(pack,bytes);
                e.configureRadiance({...meta.radiance,maps:await bytes(meta.radiance.file)});
                e.setSurfaceCache(await bytes(meta.surfaceCache.file));
                const capture=await bytes("night.scre");
                const pose=(x,y,z,a,b,c,fov)=>[x,y,z,Math.atan2(a-x,z-c),Math.atan2(b-y,Math.hypot(a-x,c-z)),fov];
                e.camera=pose(-13,.48,-16.55,-6.58,4.27,3.8,42);
                e.setReflectionMaps(capture);
                const first=await draw("street");
                check(first.panels.lights===9&&first.panels.refreshed===9,"Missing imported emitters");
                check(first.reflectionMaps.count>0&&first.surfaceCache.cards>0,"Missing Lower Sector data");
                const second=await draw("cached");
                check(second.panels.refreshed===0,"Static shadows re-rendered");
                e.setReflectionMaps(null);
                await draw("noCapture");
                e.setReflectionMaps(capture);
                e.setRectLights(true,false);
                await draw("noShadow");
                e.setRectLights(false);
                await draw("cone");
                e.setRectLights(true);
                e.camera=pose(-10.5,10.43,18.05,1.38,4.96,.89,36);
                e.reset=true;
                await draw("bridge");
                const change=results[backend+"Changes"]={
                    maps:delta("noCapture","cached"),shadows:delta("noShadow","cached"),panels:delta("cone","noShadow")};
                check(change.maps.mean>.002&&change.shadows.changed>50&&change.panels.changed>100,
                    "Imported local lighting lost a contribution");
                if(graph){
                    // The same 64-pose street loop on both paths. Move all nine
                    // lights between adjacent heights so every tile is dirty.
                    const lights=e.actors.filter(a=>a[1]===15&&(a[2]&512)).map(a=>[a,a[4]]);
                    const move=i=>{
                        const phase=(i&63)*Math.PI/32;
                        e.camera=pose(-13+.55*Math.sin(phase),.48+.05*Math.sin(phase*2),
                            -16.55+.45*Math.cos(phase),-6.58,4.27,3.8,42);
                        for(const [a,base] of lights)a[4]=base+((i&1)?.01:-.01);
                        e.updateActors();
                    };
                    e.reset=true;
                    for(const i of [0,17,32,49]){
                        move(i);
                        const s=await draw("route"+i);
                        check(s.panels.refreshed===9,"Moving route missed a shadow refresh");
                    }
                    if(enabled&&timings){
                        const frame=async(i,fused)=>{
                            e.setRenderGraphBatching(fused);
                            move(i);
                            e.draw(0);
                            await e.device.gpu.queue.onSubmittedWorkDone();
                        };
                        results.timings=[];
                        for(let i=32;i<64;i++)await frame(i,!!(i&1));
                        // Four balanced pairs of complete, identical loops.
                        // The sequence off/on, on/off controls order effects.
                        for(let run=0;run<4;run++){
                            for(const fused of run&1?[true,false]:[false,true]){
                                e.startProfile({capacity:64});
                                for(let i=0;i<64;i++){
                                    await frame(i,fused);
                                    check(e.lightingStats().panels.refreshed===9&&
                                        e.device.renderGraph.prefix.mergedAtlas===(fused?8:0),
                                        "Panel refresh changed during the benchmark");
                                }
                                const {samples,metrics}=e.stopProfile();
                                const {cpu_ms,gpu_ms}=metrics;
                                check(samples.length===64&&!e.device.error&&!errors.length,
                                    e.device.error?.message||errors[0]||"Missing profiler rows");
                                results.timings.push({run,fused,merged:fused?8:0,cpu_ms,gpu_ms});
                            }
                        }
                    }
                }

                return;
            }
            Object.assign(e.settings,{4:0,6:0,7:0,11:0});
            e.updateSettings();
            e.camera=[0,10,8,0,0,50];
            e.actors=[];
            const actor=(kind,pos,size,color,rough=.52,metal=0)=>{
                const a=e.createActor(kind,[pos[0],10+pos[1],pos[2]]);
                a.splice(9,10,...size,...color,rough,metal,0,-1);
                e.addActor(a);return a;
            };
            const wall=actor(0,[0,0,-.2],[15,9,.4],[.72,.71,.67]);
            const box=actor(0,[.18,.39,1.56],[.48,1.25,.42],[.5,.5,.5]);
            e.updateActors();
            const empty=await draw("empty");
            check(!empty.panels.lights&&empty.reflectionMaps.allocatedBytes===4,"Missing fallback textures");
            const panel=(x,y,z,glow)=>{
                const a=actor(15,[x,y,z],[2.25,.42,.02],[1,.81,.62]);
                a[2]=512;a[17]=glow;a[27]=14;
                return a;
            };
            const light=panel(1.6,.1,3.8,45);
            e.updateActors();
            const first=await draw("panel"),second=await draw("still");
            check(first.panels.tileSize===384&&first.panels.refreshed===1&&second.panels.refreshed===0,
                "Broken shadow cache");
            e.setRectLights(true,false);
            const unshadowed=await draw("unshadowed");
            check(!unshadowed.panels.resident&&unshadowed.panels.lights===1,"Unshadowed option");
            e.setRectLights(false);
            check((await draw("cone")).panels.lights===0,"Cone fallback");
            light[7]=180;
            e.updateActors();e.setRectLights(true);
            await draw("back");
            light[7]=0;box[3]=-.76;light[4]=11.7;
            e.updateActors();
            await draw("moved");
            light[2]|=4;
            e.updateActors();
            check((await draw("flag")).panels.resident===0,"Per-light shadow flag");
            light[2]=512;
            for(let i=0;i<17;i++)panel(-4.3+(i%6)*1.71,-2.62+Math.floor(i/6)*2.12,3+i*.043,1.4);
            e.updateActors();
            const all=await draw("capacity");
            check(all.panels.lights===18&&all.panels.resident===16&&all.panels.refreshed===16,
                "Incorrect local atlas capacity");
            light[3]=-.2;
            e.updateActors();
            check((await draw("partial")).panels.refreshed===1,"Unchanged tiles lost on a partial update");
            check(delta("partial","capacity").mean>.01,"Moving a panel had no effect");
            e.quality=1;
            const resized=await draw("resize");
            check(resized.panels.tileSize===256&&resized.panels.refreshed===16,"Atlas resize");
            e.quality=2;
            e.actors=[wall,box];
            wall[15]=.15;wall[16]=1;box[15]=.23;box[16]=1;
            e.updateActors();
            await draw("mirror");
            const archiveData=archive();
            e.setReflectionMaps(archiveData);
            const atlas=await draw("capture");
            check(atlas.reflectionMaps.count===3&&atlas.reflectionMaps.width===792,"Unexpected SCRE size");
            let rejected=false;
            try{e.setReflectionMaps(archiveData.subarray(0,-1))}catch{rejected=true}
            check(rejected,"Accepted a truncated atlas");
            await draw("retained");
            e.setReflectionMaps(archiveData,.23);
            await draw("gain");
            wall[15]=.48;box[15]=.68;
            e.updateActors();
            await draw("coarse");
            wall[15]=.95;box[15]=.99;
            e.updateActors();
            await draw("rough");
            e.setReflectionMaps(null);
            check((await draw("clear")).reflectionMaps.allocatedBytes===4,"Reflection atlas stayed allocated");
            // The local environment must be replaced, not added a second
            // time, where the mirror can see the emissive strip in-frame.
            e.actors=[];
            actor(0,[0,-1.3,1],[18,.2,14],[.94,.97,.99],.115,1);
            const strip=actor(0,[0,.35,-1],[4.5,1.25,1],[1,.23,.04],.93);
            strip[17]=3;
            e.updateActors();e.camera=[0,11.3,7,0,-.17,54];
            e.setReflectionMaps(archiveData);
            await draw("composite");
            e.setReflectionMaps(null);
            await draw("hits");
            const replace=compare(...shots.composite);
            let restored=0;
            for(let i=0;i<shots.composite[0].length;i++){
                if(Math.abs(shots.composite[0][i]-shots.hits[0][i])>.2&&
                   Math.abs(shots.composite[1][i]-shots.hits[1][i])<.015)restored++;
            }
            const change=results[backend+"Changes"]={replace,restored,local:delta("panel","empty"),shadow:delta("panel","unshadowed"),
                cone:delta("cone","unshadowed"),cached:delta("panel","still"),back:delta("back","empty"),
                maps:delta("capture","mirror"),gain:delta("capture","gain"),post:delta("capture","mirror",1),
                invalid:delta("retained","capture"),rough:delta("rough","clear")};
            check(change.local.mean>.15&&change.shadow.mean>.003&&change.cone.mean>.01,"Lost panel or shadow");
            check(!change.cached.peak&&!change.back.peak,"Unstable cache or backface emission");
            check(change.maps.mean>.4&&change.gain.mean>.13&&change.post.mean>.4,"Missing HDR map contribution");
            check(!change.invalid.peak&&!change.rough.peak,"Invalid atlas replaced live data or roughness gate failed");
            check(replace.changed>3000&&restored>3500,"Screen hit did not replace the mapped environment");
        }finally{e.dispose()}
    }
    await run(graph?"webgpu":"webgl2");
    await run("webgpu",true);
    if(graph)check(displayed.size===0&&Object.keys(reference).length===0,"Uncompared graph outputs");
    return {...results,cases};
}
async function main(){
    const resources=new Map();
    if(graph)resources.set("/frames.mjs",readFileSync(join(root,"tests/webgpu_web.mjs")));
    const modules="webgpu,rect_lights,reflection_maps,upscale"+(adaptive?",adaptive_probes":"")+
        (timings&&graph&&!adaptive&&!horizon?",profiling":"");
    const build=(name,features,extra=[])=>{
        const file=join(dir,name+".mjs");
        execFileSync(PYTHON||"python3",["build.py","--modules",features,...extra,
            "--sdk-only","--compact","--sdk",file],{cwd:root,stdio:"inherit"});
        resources.set("/"+name+".mjs",readFileSync(file));
    };
    if(!graph)build("test",modules);
    if(horizon){
        mkdirSync(horizon,{recursive:true});
        const film=readFileSync(join(root,"examples/lower-sector/film.js"),"utf8");
        resources.set("/film.mjs",Buffer.from(film+"\nexport {prepareTour,createTour};"));
        resources.set("/read.mjs",readFileSync(join(root,"tests/indirect_gpu.mjs")));
    }
    const extra=horizon?",render_graph,horizon_ao,profiling,transmission,volumetrics,weather,shadows,bloom":
        graph?",render_graph,radiosity,card_guides,transmission,volumetrics,hierarchical_reflections":"";
    if(sector){
        const {level,cache}=unpack(sector,resources);
        build("city",modules+extra+cache+",skies,surfaces,surface_cache,radiance,indirect,cinematic,exposure",
            ["--level",level]);
    }
    const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
        args:["--enable-gpu","--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-features=Vulkan",
            ...(hardware?["--use-angle=vulkan","--use-vulkan=native"]:
                ["--use-angle=swiftshader","--use-vulkan=swiftshader","--enable-unsafe-swiftshader"])]});
    try{
        const page=await browser.newPage();
        page.on("console",m=>console.log(m.type(),m.text().slice(0,1200)));
        page.on("pageerror",error=>console.error(error));
        await page.route("http://127.0.0.1/**",route=>{
            const path=new URL(route.request().url()).pathname;
            if(path==="/")return route.fulfill({contentType:"text/html",body:"<html/>"});
            const body=resources.get(path);
            if(!body)return route.abort();
            return route.fulfill({body,contentType:path.endsWith(".mjs")?"text/javascript":"application/octet-stream"});
        });
        if(horizon)await page.exposeFunction("savePng",(file,value)=>{
            if(!/^[a-z-]+\.png$/.test(file))throw Error("Invalid image name");
            writeFileSync(join(horizon,file),Buffer.from(value.split(",")[1],"base64"));
        });
        await page.goto("http://127.0.0.1/"+(day?"?light=day":""));
        for(const name of graph?["city"]:sector?["test","city"]:["test"]){
            const result=await page.evaluate(horizon?measureHorizonSector:adaptive?measureAdaptiveSector:exercise,
                {name,sector:name==="city",hardware,graph,day,timings,evidence:!!evidence,hd:args.includes("--hd")});
            if(graph&&!horizon&&!adaptive&&result.timings)result.recommendation=chooseMode(result.timings,"fused");
            for(const [key,png] of Object.entries(result.previews??{})){
                if(!/^(street|route49)-(after|before)$/.test(key))throw Error("Invalid graph image name");
                mkdirSync(evidence,{recursive:true});
                writeFileSync(join(evidence,"panels-"+key+".png"),Buffer.from(png,"base64"));
            }
            delete result.previews;
            console.log(name,JSON.stringify(result));
        }
    }finally{await browser.close()}
}
try{await main()}finally{rmSync(dir,{recursive:true,force:true})}
