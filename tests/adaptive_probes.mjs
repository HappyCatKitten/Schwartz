// Verify adaptive diffuse probes against real opaque geometry and an
// independently traced 3x regular grid. See docs/adaptive_probes.md.
import {execFileSync} from "node:child_process";
import {mkdirSync,mkdtempSync,rmSync,writeFileSync} from "node:fs";
import {tmpdir} from "node:os";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";

const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const root=fileURLToPath(new URL("../",import.meta.url));
const args=process.argv.slice(2);
const hardware=args.includes("--hardware"),timings=args.includes("--timings");
const images=args.includes("--images")?resolve(args[args.indexOf("--images")+1]):null;
const extended=args.includes("--extended");

function build(dir){
    const command=(name,...args)=>execFileSync(name,args,{cwd:root,stdio:"inherit"});
    command("cargo","run","--release","--example","card_room","--features","levels","--",dir);
    for(const name of ["open","closed"])
        command("cargo","run","--release","--example","surface_cards","--features","radiance,surfaces,levels",
            "--",join(dir,name+".scw"),"-",join(dir,name+".bin"),"--center","0","1.875",".875",
            "--dims","144","80","104","--pitch",".0625");
    const modules="webgpu,adaptive_probes,card_guides,profiling"+
        (extended?",render_graph,radiosity,card_occluders,reflections":"");
    command(PYTHON||"python3","build.py","--modules",modules,"--level",join(dir,"open.scw"),
        "--sdk-only","--compact","--sdk",join(dir,"engine.mjs"));
}

async function measure({backend,hardware,timings,capture}){
    const {createEngine}=await import("/engine.mjs");
    const bytes=async path=>new Uint8Array(await(await fetch(path)).arrayBuffer());
    const level=await bytes("/open.scw"),open=await bytes("/open.bin"),closed=await bytes("/closed.bin");
    const check=(ok,message)=>{if(!ok)throw new Error(backend+" "+message)};
    const frames={},errors=[];
    const width=640,height=360;
    const rails=Array.from({length:20},(_,i)=>80+25*i);
    const mean=values=>values.reduce((sum,v)=>sum+v,0)/values.length;
    const error=(row,ref)=>mean(row.map((v,i)=>Math.abs(v-ref[i])));
    async function read(h,id){
        const {targets,gl,gpu,textures}=h;
        const {width:w,height:y,fbo}=targets[id];
        const data=new Float32Array(w*y*4);
        if(gl){
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,fbo);
            gl.readPixels(0,0,w,y,gl.RGBA,gl.FLOAT,data);
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,null);
            check(gl.getError()===gl.NO_ERROR,"WebGL readback failed at "+id);
        }else{
            const stride=Math.ceil(w/32)*256;
            const buffer=gpu.createBuffer({size:stride*y,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
            try{
                const encoder=gpu.createCommandEncoder();
                encoder.copyTextureToBuffer({texture:textures[id].tex},{buffer,bytesPerRow:stride},[w,y]);
                gpu.queue.submit([encoder.finish()]);
                await buffer.mapAsync(GPUMapMode.READ);
                const values=new Float16Array(buffer.getMappedRange());
                for(let row=0;row<y;row++)data.set(values.subarray(row*stride/2,row*stride/2+w*4),row*w*4);
            }finally{buffer.destroy()}
        }
        check(!h.error&&!errors.length,h.error?.message||errors[0]);
        for(let i=0;i<data.length;i++)if(!Number.isFinite(data[i]))throw Error("Nonfinite target "+id);
        return {data,w,y};
    }

    async function render(scale,enabled){
        const canvas=Object.assign(document.createElement("canvas"),{width:width*scale,height:height*scale});
        const e=await createEngine(canvas,0,{backend}),h=e.device;
        const draw=(n=1)=>{for(let i=0;i<n;i++)e.draw(0)};
        const probes=()=>e.lightingStats().adaptiveProbes;
        const cache=()=>e.lightingStats().surfaceCache;
        function setup(tilted=false){
            e.loadLevel(level);
            e.quality=2;e.taa=false;
            e.setRenderGraph?.(true,[11,55]);
            e.setAdaptiveProbes(enabled);
            e.setRadiance(false);
            e.setSurfaceCache(open);
            e.configureSurfaceCache({specular:0});
            e.camera=[0,1.64,2.14,0,0,58];
            const d=tilted?3.595:1.86;
            const pixel=2*d*Math.tan(29*Math.PI/180)/height;
            for(const [i,x] of rails.entries()){
                const row=e.createActor(0,[(x-width/2)*pixel,1.64,2.14-d-(tilted?.002:.035)]);
                row[2]=4;
                if(tilted)row[7]=x<width/2?48:-48;
                row.splice(9,10,(tilted?8.15:5.4)*pixel,(222+Math.abs(10-i)*3)*pixel,
                    tilted?.004:.07,.9,.9,.9,.8,0,0,-1);
                e.addActor(row);
            }
            e.updateActors();
            return pixel;
        }
        // The middle two columns of each rail are unaffected by either edge.
        // This vertical interval is symmetric about the eye in both APIs.
        async function sample(target=19,shift=0){
            const {data,w}=await read(h,target);
            return rails.map(x=>{
                let sum=0,count=0;
                for(let j=120*scale;j<240*scale;j++)
                    for(let k=(x-1-shift)*scale;k<(x+1-shift)*scale;k++){
                        const p=4*(j*w+k);
                        sum+=data[p]*.2126+data[p+1]*.7152+data[p+2]*.0722;
                        count++;
                    }
                return sum/count;
            });
        }
        async function occupancy(history=0){
            const {probeWidth:base,probeHeight:rows}=cache();
            const {capacity,extraBytes}=probes();
            const {data,w}=await read(h,55);
            const columns=w-base;
            check(columns===Math.ceil(capacity/rows)&&extraBytes===columns*rows*40,"Incorrect budget");
            const filtered=history?await read(h,history):null;
            let traced=0;
            for(let j=0;j<rows;j++)for(let i=base;i<w;i++){
                const address=data[4*(j*w+i)+3];
                if(address>0){
                    traced++;
                    const key=Math.round(address*255)-1;
                    const span=[0,12,10,8][e.quality];
                    check(key>=0&&key%16<span&&(key>>4)<span,"Invalid intra-tile address");
                }
                if(filtered){
                    const info=4*(j*filtered.w+i+columns);
                    check(filtered.data[info]===address,"Location did not survive filtering");
                    const depth=filtered.data[4*(j*filtered.w+i)+3];
                    check((depth>0)===(address>0),"Mismatched side-probe depth");
                }
            }
            check(traced<=capacity,"Exceeded the extra-probe quota");
            return traced;
        }
        async function profile(){
            e.startProfile({capacity:64});
            for(let i=0;i<64;i++){
                draw();
                if(h.gpu)await h.gpu.queue.onSubmittedWorkDone();
                else await new Promise(resolve=>setTimeout(resolve,2));
            }
            const {cpu_ms,gpu_ms}=e.stopProfile().metrics;
            return {cpu_ms,gpu_ms};
        }
        try{
            check(!hardware||!(/swiftshader|llvmpipe/i.test(h.name)||h.gpu?.adapterInfo?.isFallbackAdapter),
                "Requested hardware, got "+h.name);
            h.gpu?.addEventListener("uncapturederror",event=>errors.push(event.error.message));
            check(!probes().active,"Probes must be opt-in");
            const pixel=setup();
            draw(24);
            const key=enabled?"adaptive":scale===1?"regular":"reference";
            if(capture)frames[key]={
                png:canvas.toDataURL(),
                webp:canvas.toDataURL("image/webp",.96)
            };
            const straight=await sample();
            const direct=await sample(11);
            check(Math.max(...direct)<.0001,"Direct illumination invalidates this test");
            const traced=await occupancy();
            const moves=[];
            if(scale===1){
                for(let shift=1;shift<=10;shift++){
                    e.camera[0]=pixel*shift;
                    draw();
                    moves.push(await sample(19,shift));
                }
            }
            const time=timings&&scale===1?await profile():null;
            if(enabled){
                check(traced>0&&traced<probes().capacity,"No geometric selectivity");
                e.setSurfaceCache(closed);
                draw();
                check(!cache().history,"Stale history after cache replacement");
                const first=Math.max(...await sample(19,10));
                draw(8);
                const settled=Math.max(...await sample(19,10));
                check(first<.0001&&settled<.0001,"Light leaked behind the closed shutter");
            }
            setup(true);
            draw(24);
            const slats=await sample();
            if(enabled){
                const updated=cache().updates;
                for(const limit of [701,1,2303,32768]){
                    e.setAdaptiveProbes(true,limit);
                    draw();
                    const budget=Math.min(limit,2304);
                    check(!cache().history&&cache().updates===updated,"Changed the card lighting on a quota edit");
                    check(probes().rayLimit===budget*12&&probes().capacity===budget,"Bad cut budget");
                    await occupancy(56);
                    draw();
                    check(cache().history&&probes().rayLimit===budget*6,"Bad settled budget");
                    await occupancy(57);
                }
                e.configureSurfaceCache({view:1});
                draw();
                const diagnostic=await read(h,19);
                check(diagnostic.data.some((v,i)=>i%4===0&&v===1),"Missing extra-probe markers");
                e.configureSurfaceCache({view:0});
                for(const q of [1,3]){
                    e.quality=q;canvas.width=631+q;canvas.height=349+q;draw();
                    check(!cache().history&&probes().active,"History survived a resize");
                    await occupancy();
                }
                e.quality=0;draw();
                check(!probes().capacity&&h.targets[55].width===1,"Active work at quality zero");
                e.quality=2;draw();
                e.setAdaptiveProbes(false);draw();
                check(!probes().active&&h.targets[55].width===cache().probeWidth,"Failed to restore the grid");
                e.setAdaptiveProbes(true);draw();
                e.setSurfaceCache(null);draw();
                check(!probes().active&&h.targets[57].width===1,"Probe resources survived cache removal");
            }
            return {straight,slats,moves,traced,time,device:h.name};
        }finally{e.dispose()}
    }
    const regular=await render(1,false);
    const adaptive=await render(1,true);
    const reference=await render(3,false);
    const metrics=v=>({
        straight:error(v.straight,reference.straight),
        slats:error(v.slats,reference.slats),
        motion:mean(v.moves.map(row=>error(row,reference.straight))),
        missing:v.straight.filter(l=>l<.01).length,
        extra:v.traced,time:v.time
    });
    const base=metrics(regular),result=metrics(adaptive);
    check(base.missing>=8&&result.missing===0,"Unreliable rail coverage");
    check(result.straight<base.straight*.3&&result.motion<base.motion*.5,"Thin-surface error not reduced");
    check(result.slats<base.slats*.5,"Tilted-surface error not reduced");
    check(reference.straight.every(v=>v>.09),"Empty reference");
    return {backend,device:regular.device,base,result,frames};
}

async function main(dir){
    build(dir);
    if(images)mkdirSync(images,{recursive:true});
    const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
        args:["--enable-gpu","--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-features=Vulkan",
            ...(hardware?["--use-angle=vulkan","--use-vulkan=native"]:
                ["--use-angle=swiftshader","--use-vulkan=swiftshader","--enable-unsafe-swiftshader"])]});
    try{
        const page=await browser.newPage();
        await page.route("http://127.0.0.1/**",route=>{
            const path=new URL(route.request().url()).pathname;
            if(path==="/")return route.fulfill({contentType:"text/html",body:"<html/>"});
            if(path==="/engine.mjs")return route.fulfill({contentType:"text/javascript",path:join(dir,path)});
            if(/^\/(open|closed)\.(bin|scw)$/.test(path))
                return route.fulfill({contentType:"application/octet-stream",path:join(dir,path)});
            return route.abort();
        });
        await page.goto("http://127.0.0.1/");
        for(const backend of ["webgpu","webgl2"]){
            const {frames,...report}=await page.evaluate(measure,{backend,hardware,timings,capture:!!images});
            if(images)for(const [view,files] of Object.entries(frames))
                for(const [format,image] of Object.entries(files)){
                    const file=join(images,backend+"-"+view+"."+format);
                    writeFileSync(file,Buffer.from(image.split(",")[1],"base64"));
                }
            console.log(JSON.stringify(report));
        }
    }finally{await browser.close()}
}
const dir=mkdtempSync(join(tmpdir(),"schwartz-adaptive-"));
try{await main(dir)}finally{rmSync(dir,{recursive:true,force:true})}
