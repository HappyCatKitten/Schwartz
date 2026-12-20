// Compare byte-for-byte output and independent live WebGPU texture counts.
//   node tests/render_graph.mjs [--hardware] [--timings] [--lightwell] [--extended] [path/to/sdk.mjs]
import {execFileSync} from "node:child_process";
import {mkdtempSync,rmSync} from "node:fs";
import {tmpdir} from "node:os";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";

const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const hardware=process.argv.includes("--hardware");
const timings=process.argv.includes("--timings");
const supplied=process.argv.slice(2).find(arg=>!arg.startsWith("--"));
const root=fileURLToPath(new URL("../",import.meta.url));

async function graphTest({hardware,timings}){
    const {createEngine}=await import("/sdk.mjs");
    const check=(ok,message)=>{if(!ok)throw new Error(message)};
    const canvas=()=>Object.assign(document.createElement("canvas"),{width:384,height:216});
    const gl=await createEngine(canvas(),0,{backend:"webgl2"});
    try{
        gl.setRenderGraph(true,[11]);
        gl.draw(0);
        const s=gl.renderGraphStats();
        check(!s.supported&&!s.enabled&&!s.allocatedBytes,"Unexpected WebGL render graph");
    }finally{gl.dispose()}

    // Inspect actual GPU allocations independently of the graph's slot map.
    const live=new Map(),owners=new WeakMap();
    const create=GPUDevice.prototype.createTexture,destroy=GPUTexture.prototype.destroy;
    GPUDevice.prototype.createTexture=function(desc){
        const tex=create.call(this,desc);
        if(/^(target [0-9]+|graph [0-9]+x[0-9]+|glass depth)$/.test(desc.label)){
            if(!live.has(this))live.set(this,new Set());
            live.get(this).add(tex);owners.set(tex,this);
        }
        return tex;
    };
    GPUTexture.prototype.destroy=function(){
        live.get(owners.get(this))?.delete(this);
        return destroy.call(this);
    };
    const reference=await createEngine(canvas(),0,{backend:"webgpu"});
    const trial=await createEngine(canvas(),0,{backend:"webgpu"});
    const engines=[reference,trial],gpu=trial.device.gpu,errors=[];
    const report={device:trial.device.name,frames:0,comparedBytes:0,checks:{}};
    const settings={4:2.1,6:.8,7:.001,11:0,15:.4,17:.7,18:.3,19:.12,35:0,36:0,37:.1,38:1,39:.4};
    const scene=(e,glass=true)=>{
        e.actors=[];
        function box(position,size,tint,pane=false){
            const row=e.createActor(0,position);
            row[2]=4|(pane?1024:0);
            row.splice(9,10,...size,...tint,...(pane?[.12,.55,1.52]:[.25,.78,3]),-1);
            row[27]=pane?20:.03;
            e.addActor(row);
        }
        box([0,100,-2],[24,10,.1],[.3,.55,.64]);
        for(let i=0;i<8;i++)box([-3+i*.8,100,-1.7],[.15,5,.1],[1,.35+i*.06,.1]);
        box([-1,100,3],[.25,1,.1],[1,.05,.05]);
        if(glass){
            box([0,100,0],[6,3,.02],[.55,.98,.98],true);
            box([0,100,2],[4,2,.02],[.98,.65,.98],true);
            if(glass===4){
                box([0,100,1],[5,3,.02],[.72,.92,.99],true);
                box([0,100,3],[3,2,.02],[.92,.88,.84],true);
            }
        }
        e.updateActors();
    };
    const both=fn=>engines.forEach(fn);
    const healthy=()=>both(e=>check(!e.device.error&&!errors.length,e.device.error?.message||errors[0]));
    const stats=()=>trial.renderGraphStats();
    try{
        both(e=>{
            const h=e.device;
            check(!hardware||!(/swiftshader|llvmpipe/i.test(h.name)||h.gpu.adapterInfo?.isFallbackAdapter),
                "Requested hardware, got "+h.name);
            h.gpu.addEventListener("uncapturederror",event=>errors.push(event.error.message));
            e.quality=2;e.taa=true;e.setRenderScale(100);
            e.setRadiance?.(false);
            e.setProbe?.(false);
            e.setHierarchicalReflections?.(true);
            e.setExposure({strength:.75});
            Object.assign(e.settings,settings);
            e.updateSettings();
            e.camera=[0,100,6,0,0,46];
            scene(e);
            check(!e.renderGraphStats().enabled,"Expected opt-in graph");
        });
        // Include final presentation, both temporal histories, exposure and
        // main HDR. Optional pins must also preserve post-frame readback.
        async function capture(e,extra){
            e.draw(0);
            const h=e.device,gpu=h.gpu;
            const slots=[0,8,17,18,19,47,48,...extra];
            for(const id of [6,7,21,39,40,54,56,57,59,60])
                if(h.textures[id]?.tex.usage&GPUTextureUsage.COPY_SRC)slots.push(id);
            const encoder=gpu.createCommandEncoder();
            let bytes=0;
            const copies=slots.map(slot=>{
                const tex=slot?h.textures[slot].tex:h.context.getCurrentTexture();
                const row=tex.width*(tex.format==="rgba16float"?8:4);
                const stride=Math.ceil(row/256)*256;
                const offset=bytes;
                bytes+=stride*tex.height;
                return {tex,slot,offset,stride,row};
            });
            const buffer=gpu.createBuffer({size:bytes,usage:GPUBufferUsage.MAP_READ|GPUBufferUsage.COPY_DST});
            try{
                for(const {tex,offset,stride} of copies)
                    encoder.copyTextureToBuffer({texture:tex},{buffer,offset,bytesPerRow:stride},[tex.width,tex.height]);
                gpu.queue.submit([encoder.finish()]);
                await buffer.mapAsync(GPUMapMode.READ);
                const data=new Uint8Array(buffer.getMappedRange());
                return copies.map(({tex,slot,offset,stride,row})=>{
                    const value=new Uint8Array(row*tex.height);
                    for(let i=0;i<tex.height;i++)value.set(data.subarray(offset+i*stride,offset+i*stride+row),i*row);
                    return {slot,value};
                });
            }finally{buffer.destroy()}
        }
        function accounting(e,label){
            const s=e.renderGraphStats(),h=e.device,allocated=live.get(h.gpu);
            let sum=0;
            for(const tex of allocated)sum+=tex.width*tex.height*(tex.format==="rgba16float"?8:4);
            check(s.physicalTargets===allocated.size&&s.allocatedBytes===sum,
                label+" counter mismatch "+JSON.stringify({s,size:allocated.size,sum}));
            for(const t of h.targets)if(t)for(const slot of t.slots)
                check(allocated.has(h.textures[slot].tex),label+" stale allocation "+slot);
            check(s.savedBytes===s.logicalBytes-s.allocatedBytes&&s.savedBytes>=0,label+" byte total");
            if(!s.active)check(!s.savedBytes,label+" standalone resources shared storage");
            for(const a of s.lifetimes)for(const b of s.lifetimes){
                if(a.slot>=b.slot)continue;
                const same=h.textures[a.slot].tex===h.textures[b.slot].tex;
                check(same===(a.physical===b.physical),label+" unexpected physical alias");
                if(same)check(a.last<b.first||b.last<a.first,label+" read/write overlap");
            }
        }
        async function compare(label,extra=[]){
            const [a,b]=await Promise.all(engines.map(e=>capture(e,extra)));
            healthy();
            for(let k=0;k<a.length;k++){
                const {slot,value:x}=a[k],y=b[k].value;
                check(x.length===y.length,label+" different size at "+slot);
                for(let i=0;i<x.length;i++)if(x[i]!==y[i])
                    throw Error(label+" differs at target "+slot+" byte "+i+" values "+x[i]+" and "+y[i]);
                report.comparedBytes+=x.length;
            }
            report.frames++;
            both(e=>accounting(e,label));
            const s=stats(),ref=reference.renderGraphStats();
            check(s.logicalBytes===ref.allocatedBytes,label+" incompatible equal-size reference");
            check(trial.device.calls===reference.device.calls-s.pruned,label+" incorrect physical draw count");
            for(const k of [0,5])check(trial.stats[k]===reference.stats[k]-s.pruned,label+" incorrect profiler counters");
            return s;
        }
        const enable=(pins=[])=>trial.setRenderGraph(true,pins);
        const summary=s=>({logical:s.logicalBytes,physical:s.allocatedBytes,saved:s.savedBytes,
            aliases:s.lifetimes.filter(r=>r.slot!==r.physical).map(r=>[r.slot,r.physical]),
            inactive:s.inactive,pruned:s.pruned});
        enable();
        const first=await compare("cold");
        report.checks.cold=summary(first);
        check(first.active&&first.savedBytes>=384*216*16&&first.copiedBytes>=40,"Expected two recycled images and two glass layers");
        for(let i=0;i<6;i++){
            both(e=>{e.camera[0]=.035*(i+1)});
            const s=await compare("motion "+i);
            check(s.lifetimes.some(r=>r.slot===11&&r.physical===17+(i+1)%2),"Borrowed the wrong history");
        }
        check(stats().reused>0,"No plan reuse");
        // These effects can retire a compute buffer without replacing the
        // main attachments. Exercise both cached history destinations.
        if(trial.setHierarchicalReflections||trial.setShadowFeedback){
            for(const on of [false,true,false,true]){
                both(e=>{
                    e.setHierarchicalReflections?.(on);
                    e.setShadowFeedback?.(on);
                });
                await compare("optional buffers "+on);
                await compare("optional buffers alternate "+on);
            }
            both(e=>e.setShadowFeedback?.(false));
        }
        enable([11,13,45]);
        report.checks.pinned=summary(await compare("pinned lighting, fog and glass",[11,13,45]));
        check(!stats().lifetimes.some(r=>[11,13,45].includes(r.slot)&&r.physical!==r.slot),"Pinned texture was reused");
        enable();
        both(e=>{e.debug=6});
        report.checks.debug=summary(await compare("debug visibility",[11]));
        check(stats().pruned===5,"Expected unused indirect, atmosphere and bloom passes to be pruned");
        enable([16]);
        check((await compare("debug bloom pin",[11,14,15,16])).pruned===2,"Missing pinned bloom producers");
        enable();
        both(e=>{e.debug=3});
        check((await compare("ambient occlusion",[10,11])).pruned===4,"AO diagnostic lost its producer");
        both(e=>{e.debug=0;e.setRenderScale(67)});
        const reduced=await compare("lower resolution");
        report.checks.reduced=summary(reduced);
        check(!reduced.lifetimes.some(r=>r.physical===17||r.physical===18),"Mixed render and display sizes");
        for(const q of [0,1,2,3]){
            both(e=>{e.quality=q;e.taa=!!(q&1);e.canvas.width=419+q*7;e.canvas.height=233+q*3});
            await compare("quality and resize "+q);
        }
        both(e=>{
            Object.assign(e.settings,{15:0,17:0,18:0,19:0,37:0,38:0,39:0});
            e.updateSettings();e.setExposure(null);scene(e,false);e.setRenderScale(100);
        });
        const off=await compare("inactive resources");
        report.checks.off=summary(off);
        check([10,13,14,15,16,45,46].every(id=>off.inactive.includes(id)),"Unused intermediates allocated");
        trial.setRenderGraph(false);
        await compare("restored individual allocations",[11]);
        enable();
        both(e=>{Object.assign(e.settings,settings);e.updateSettings();e.setExposure({strength:.75});scene(e)});
        await compare("reactivate");
        const pins=[10,11,13,14,15,16,45,46];
        enable(pins);
        await compare("capture all",pins);
        trial.setRenderGraph(false);
        await compare("release pins",pins);
        // Force a new or unknown tail program. The full logical path must
        // remain available with all storage unshared and no discarded passes.
        enable();
        const graph=trial.device.renderGraph,compiler=graph.constructor,original=compiler.compile;
        const build=ops=>original(ops,trial.device.targets,0,new Set());
        const rejected=(ops,pattern)=>{
            try{build(ops)}catch(e){if(pattern.test(e.message))return;throw e}
            throw new Error("Missing DAG validation for "+pattern);
        };
        rejected([[3,11],[6,19],[8,14,0,14],[9,0,0,19]],/sample its attachment/);
        rejected([[3,11],[9,0,0,19]],/Missing transient producer/);
        check(!build([[3,11],[6,19],[7,17,0,17],[9,0,0,17]]),"Unsafe history read");
        check(!build([[3,11],[31,61],[6,19],[9,0,0,19]]),"Unrecognized command must use standalone targets");
        try{
            compiler.compile=()=>null;
            const s=await compare("unrecognized graph fallback",[11,45]);
            check(s.enabled&&!s.active&&!s.savedBytes&&!s.pruned,"Fallback reused storage");
        }finally{compiler.compile=original}
        check((await compare("resume compiled")).active,"Never resumed optimization");

        if(timings){
            both(e=>{
                scene(e,4);
                e.canvas.width=384;e.canvas.height=216;
            });
            await compare("four layers");
            check(stats().copiedBytes>=80,"Expected all four glass layers");
            // Alternate engine order, synchronizing outside the measured CPU
            // submit interval. Cold runs intentionally miss the graph cache.
            const frame=async i=>{
                const order=(i&1)?[trial,reference]:engines;
                for(const e of order){
                    e.draw(0);
                    await e.device.gpu.queue.onSubmittedWorkDone();
                }
            };
            for(let i=0;i<16;i++)await frame(i);
            report.timings={};
            for(const name of ["steady","recompile"]){
                both(e=>e.startProfile({capacity:128}));
                for(let i=0;i<128;i++){
                    if(name==="recompile")graph.plans.clear();
                    await frame(i);
                }
                report.timings[name]=engines.map(e=>{
                    const {cpu_ms,gpu_ms}=e.stopProfile().metrics;
                    return {enabled:e.renderGraphStats().enabled,cpu_ms,gpu_ms};
                });
                healthy();
            }
            // One real 1080p allocation, independently accounted in each mode.
            // Avoid two simultaneous full-size swapchain and readback sets.
            trial.canvas.width=1920;trial.canvas.height=1080;
            trial.draw(0);
            await gpu.queue.onSubmittedWorkDone();
            healthy();
            accounting(trial,"full HD");
            const hd=stats();
            report.checks.fullHD=summary(hd);
            check(hd.savedBytes>=1920*1080*16,"Insufficient full-resolution reuse");
            trial.setRenderGraph(false);
            trial.draw(0);
            await gpu.queue.onSubmittedWorkDone();
            healthy();
            accounting(trial,"full HD standalone");
            check(stats().allocatedBytes===hd.logicalBytes,"Inconsistent restored resources at 1080p");
        }
        return report;
    }finally{
        both(e=>e.dispose());
        for(const textures of live.values())check(!textures.size,"Render targets survived disposal");
        GPUDevice.prototype.createTexture=create;
        GPUTexture.prototype.destroy=destroy;
    }
}
async function cardChecks(dir,browser){
    const command=(name,...args)=>execFileSync(name,args,{cwd:root,stdio:"inherit"});
    const room=join(dir,"card-room.mjs");
    command("cargo","run","--release","--example","card_room","--features","levels","--",dir);
    for(const name of ["open","closed"])
        command("cargo","run","--release","--example","surface_cards","--features","radiance,surfaces,levels",
            "--",join(dir,name+".scw"),"-",join(dir,name+".bin"),"--center","0","1.875",".875",
            "--dims","144","80","104","--pitch",".0625");
    command(PYTHON||"python3","build.py","--modules","render_graph,surface_cache,reflections,upscale",
        "--level",join(dir,"open.scw"),"--sdk-only","--compact","--sdk",room);
    const page=await browser.newPage();
    await page.route("http://127.0.0.1/**",route=>{
        const path=new URL(route.request().url()).pathname;
        if(path==="/")return route.fulfill({contentType:"text/html",body:"<html/>"});
        if(path==="/sdk.mjs")return route.fulfill({contentType:"text/javascript",path:room});
        if(path==="/tests/card_gpu.mjs"||path==="/web/actors.mjs")
            return route.fulfill({contentType:"text/javascript",path:join(root,path)});
        if(/^\/(open|closed)\.(bin|scw)$/.test(path))
            return route.fulfill({contentType:"application/octet-stream",path:join(dir,path)});
        return route.abort();
    });
    await page.goto("http://127.0.0.1/");
    return page.evaluate(async()=>{
        const {verifyCardGpu}=await import("/tests/card_gpu.mjs");
        const sdk=await import("/sdk.mjs");
        const bytes=async path=>new Uint8Array(await(await fetch(path)).arrayBuffer());
        const room=async path=>({level:await bytes(path+".scw"),cards:await bytes(path+".bin")});
        const rooms={open:await room("open"),closed:await room("closed")};
        let count=0;
        const {diagnostics}=await verifyCardGpu({
            async createEngine(...args){
                const e=await sdk.createEngine(...args);
                e.setRenderGraph(true,[11,55]);
                const draw=e.draw.bind(e);
                e.draw=dt=>{
                    draw(dt);
                    if(!e.renderGraphStats().active)throw Error("Graph fallback in Lightwell");
                    count++;
                };
                return e;
            }
        },rooms);
        return {count,diagnostics};
    });
}

async function main(dir){
    const file=supplied?resolve(supplied):join(dir,"graph.mjs");
    let modules="render_graph,transmission,cinematic,volumetrics,exposure,reflections,indirect,water,particles,profiling";
    if(process.argv.includes("--extended"))modules+=",visibility_buffer,geometry_traversal,radiosity,card_guides"+
        ",shadow_feedback,rect_lights,reflection_maps,surfaces,card_occluders,hierarchical_reflections,probes";
    if(!supplied)execFileSync(PYTHON||"python3",["build.py","--modules",modules,
        "--sdk-only","--compact","--sdk",file],{cwd:root,stdio:"inherit"});
    const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
        args:["--enable-gpu","--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-features=Vulkan",
            ...(hardware?["--use-angle=vulkan","--use-vulkan=native"]:
                ["--use-angle=swiftshader","--use-vulkan=swiftshader","--enable-unsafe-swiftshader"])]});
    try{
        const page=await browser.newPage();
        await page.route("http://127.0.0.1/**",route=>{
            const path=new URL(route.request().url()).pathname;
            if(path==="/")return route.fulfill({contentType:"text/html",body:"<html/>",
                headers:{"Cross-Origin-Opener-Policy":"same-origin","Cross-Origin-Embedder-Policy":"require-corp"}});
            if(path==="/sdk.mjs")return route.fulfill({contentType:"text/javascript",path:file});
            return route.abort();
        });
        await page.goto("http://127.0.0.1/");
        const report=await page.evaluate(graphTest,{hardware,timings});
        await page.close();
        if(process.argv.includes("--lightwell"))report.lightwell=await cardChecks(dir,browser);
        console.log(JSON.stringify(report));
    }finally{await browser.close()}
}
const directory=mkdtempSync(join(tmpdir(),"schwartz-graph-"));
try{await main(directory)}finally{rmSync(directory,{recursive:true,force:true})}
