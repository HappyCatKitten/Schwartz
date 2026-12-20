// End-to-end WebGPU hierarchy check. Run from the repository root with
//   node tests/gpu_geometry_hiz.mjs [--hardware] [--benchmark] [Windward.mjs]
// Both paths use the real engine, page decoder, compute LOD and draw commands.
// A temporary Windward SDK is built when one isn't supplied.
import {execFileSync} from "node:child_process";
import {mkdtempSync,rmSync} from "node:fs";
import {tmpdir} from "node:os";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";

const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const options=process.argv.slice(2);
const hardware=options.includes("--hardware");
const supplied=options.find(arg=>!arg.startsWith("--"));

async function exercise({hardware,benchmark}){
    const sdk=await import("/windward.mjs");
    const check=(ok,message)=>{if(!ok)throw new Error(message)};
    const players=[],errors=[];
    const width=1024,height=576;
    const pose=[0,100,14,0,0,60];
    const report={cases:[],timings:[]};
    const all=fn=>players.forEach(fn);
    const actor=(e,kind,x,y,z,size,color)=>{
        const row=e.createActor(kind,[x,y,z]);
        row.splice(9,10,...size,...color,.72,.08,.54,-1);
        e.addActor(row);
        return row;
    };
    const grid=(e,virtual=false)=>{
        e.camera=pose.slice();
        e.actors=[];
        e.setGeometryBudget({pages:2,errorPx:0});
        const columns=virtual?8:32,rows=virtual?8:16;
        for(let j=0;j<rows;j++)for(let i=0;i<columns;i++){
            const row=actor(e,virtual?100:101,(i-(columns-1)/2)*.8,
                99.63+(j-(rows-1)/2)*.78,Math.sin(i*1.41+j)*.5,
                virtual?[.026,.072,.089]:[.74,.72,.74],[.56,.11,.08]);
            if(!virtual)row[7]=Math.sin(i+j)*73;
        }
        if(virtual)actor(e,101,0,75,4,[90,60,.2],[.08,.26,.45]);
        else actor(e,0,0,100,4,[23,14,.2],[.08,.26,.45]);
        e.updateActors();
    };
    function wall(x,z=4){
        all(e=>{
            const b=e.actors.at(-1);
            b[3]=x;b[5]=z;
            e.updateActors();
        });
    }
    // Read the displayed image and the per-sample object/motion tags. A
    // missing rock can't be masked by tonemapping or by reconstructed history.
    async function capture(e){
        e.draw(0);
        const {gpu,context,textures}=e.device;
        const sources=[context.getCurrentTexture(),textures[8].tex];
        const encoder=gpu.createCommandEncoder();
        const copies=sources.map(tex=>{
            const stride=Math.ceil(tex.width/64)*256;
            const size=stride*tex.height;
            const buffer=gpu.createBuffer({size,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
            encoder.copyTextureToBuffer({texture:tex},{buffer,bytesPerRow:stride},[tex.width,tex.height]);
            return buffer;
        });
        gpu.queue.submit([encoder.finish()]);
        try{
            const [r]=await Promise.all([e.readGpuGeometry(),...copies.map(b=>b.mapAsync(GPUMapMode.READ))]);
            check(!e.device.error&&!errors.length,e.device.error?.message||errors[0]);
            check(r?.active&&r.pages+r.occluded<=r.candidates,"Missing live indirect diagnostics");
            check(e.device.calls===e.stats[0]&&e.device.triangles===e.stats[1],"Primary counters changed");
            const [color,tags]=copies.map(b=>new Uint8Array(b.getMappedRange()).slice());
            return {r,color,tags};
        }finally{for(const b of copies)b.destroy()}
    }
    async function compare(name){
        const [reference,trial]=await Promise.all(players.map(capture));
        const base=reference.r,r=trial.r;
        check(r.hierarchicalZ&&!base.hierarchicalZ&&!base.depthActive&&!base.depthBytes,
            name+": optional depth state leaked");
        for(const key of ["color","tags"]){
            check(reference[key].length===trial[key].length,name+": different capture sizes");
            const index=reference[key].findIndex((byte,i)=>trial[key][i]!==byte);
            check(index===-1,name+": "+key+" mismatch at byte "+index);
        }
        check(r.pages+r.occluded===base.pages&&r.triangles+r.occludedTriangles===base.triangles,
            name+": incorrect workload accounting");
        check(r.nodes.length===base.nodes.length,name+": different page tables");
        for(const [i,n] of r.nodes.entries()){
            const prior=base.nodes[i];
            for(const k of ["page","object","slot","generation","depth","parent","visible","split","terminal","prior"])
                check(prior[k]===n[k],name+": changed LOD or identity at node "+i+" field "+k);
            check(!(n.selected&&n.occluded)&&(n.selected||n.occluded)===prior.selected,
                name+": extra page or unexplained rejection");
        }
        for(const cmd of r.commands){
            let mask=cmd.mask,count=0;
            while(mask){mask&=mask-1;count++}
            check(count===cmd.count&&count<=cmd.capacity,name+": compacted mask");
        }
        const subjects=new Uint8Array(60001);
        for(const actor of players[0].actors)
            if(actor[1]===players[0].actors[0][1])subjects[actor[0]]=1;
        let visible=0;
        for(let i=0;i<trial.tags.length;i+=4){
            const id=trial.tags[i]+256*trial.tags[i+1];
            visible+=subjects[id]??0;
        }
        const {pages,occluded,triangles,occludedTriangles,earlyCalls,earlyTriangleLimit,depthSkip,depthBytes}=r;
        report.cases.push({name,pages,occluded,triangles,occludedTriangles,visible,earlyCalls,
            earlyTriangleLimit,depthSkip,depthBytes});
        return {r,visible};
    }
    async function time(name){
        if(!benchmark)return;
        const count=24,warm=24,pairs=12;
        const series=players.map(()=>[]);
        for(const e of players){
            for(let f=0;f<warm;f++)e.draw(0);
            await e.device.gpu.queue.onSubmittedWorkDone();
        }
        for(let n=0;n<pairs;n++)for(const i of [n%2,1-(n%2)]){
            const e=players[i];
            const start=performance.now();
            for(let f=0;f<count;f++)e.draw(0);
            const submitted=performance.now();
            await e.device.gpu.queue.onSubmittedWorkDone();
            series[i].push([(submitted-start)/count,(performance.now()-start)/count]);
        }
        const median=a=>{
            a.sort((x,y)=>x-y);
            return (a[pairs/2-1]+a[pairs/2])/2;
        };
        report.timings.push({name,count,warm,pairs,runs:series.map((values,i)=>({
            hierarchicalZ:!!i,submitMs:median(values.map(v=>v[0])),elapsedMs:median(values.map(v=>v[1]))
        }))});
    }
    try{
        for(const enabled of [false,true]){
            const canvas=Object.assign(document.createElement("canvas"),{width,height});
            const e=await sdk.createEngine(canvas,0,{backend:"webgpu"});
            players.push(e);
            e.device.gpu.addEventListener("uncapturederror",event=>errors.push(event.error.message));
            report.adapter=e.device.name;
            check(!hardware||!(/swiftshader|llvmpipe/i.test(report.adapter)||e.device.gpu.adapterInfo?.isFallbackAdapter),
                "Requested hardware, got "+report.adapter);
            e.quality=2;e.taa=false;e.setRenderScale(100);
            if(enabled)e.setGpuGeometry(true,true);
            e.setGeometryBudget({pages:2,errorPx:0});
        }
        await compare("original Windward camera");
        all(e=>grid(e));
        let sample=await compare("covered");
        check(sample.r.occluded===512&&sample.r.pages===0&&sample.visible===0&&
            sample.r.earlyTriangleLimit===12,"Opaque wall did not hide all roots");
        await time("covered");
        wall(6);
        sample=await compare("partially covered");
        check(sample.r.occluded>0&&sample.r.pages>0&&sample.visible>0,"No partial rejection");
        check(sample.r.commands.some(c=>c.count&&c.count<c.capacity),"No mixed page batch");
        await time("partially covered");
        wall(0,-3);
        sample=await compare("wall behind geometry");
        check(sample.r.depthActive&&!sample.r.occluded&&sample.visible>0,"Open view lost geometry");
        await time("wall behind geometry");
        wall(60);
        sample=await compare("no seed");
        check(!sample.r.depthActive&&sample.r.pages===512&&sample.r.depthSkip,"Expected cheap no-seed path");
        await time("no seed");
        wall(0);
        await compare("re-occluded");
        all(e=>{e.camera=[0,100,-14,Math.PI,0,60]});
        sample=await compare("180 degree camera cut");
        check(!sample.r.occluded&&sample.r.pages===512&&sample.visible>0,"Stale depth after cut");

        // Every level must preserve a gap even when neighboring samples are
        // covered, first at a tile seam and then at the last partial tile.
        all(e=>{
            e.camera=pose.slice();
            const unit=2*9.9*Math.tan(Math.PI/6)/height;
            const left=e.actors.at(-1);
            left[3]=-6;left[9]=12;
            actor(e,0,6+unit,100,4,[12,14,.2],[.08,.26,.45]);
            e.updateActors();
        });
        sample=await compare("one pixel opening");
        check(sample.r.occluded>0&&sample.r.pages>0&&sample.visible>0,"Filled a one-pixel opening");
        all(e=>{
            grid(e);
            e.canvas.width=1034;e.canvas.height=582;
            const unit=2*Math.tan(Math.PI/6)/582;
            const wallUnit=9.9*unit,rockUnit=14*unit;
            e.actors[0].splice(3,9,516.5*rockUnit+.336,100-290.5*rockUnit-1.285,0,0,0,0,3,3,.12);
            e.actors.at(-1)[3]=516*wallUnit-11.5;
            actor(e,0,0,107-290*wallUnit,4,[23,14,.2],[.08,.26,.45]);
            e.updateActors();
        });
        sample=await compare("bottom right sample");
        check(sample.r.occluded>0&&sample.visible===1,"Lost final covered pixel in partial tile");
        all(e=>{
            grid(e);
            e.canvas.width=width;e.canvas.height=height;
            e.actors[0].splice(3,9,0,99.63,4.1-(.9151670336723328-.033273845911026)*.74,
                0,0,0,.74,.72,.74);
            e.actors[1].splice(3,3,0,99.62,13.43);
            e.actors[2].splice(3,3,0,99.62,14.01);
            e.updateActors();
        });
        sample=await compare("equal depth, near plane and eye");
        for(const id of [1,2,3])check(sample.r.nodes.some(n=>n.object===id&&n.selected),
            "Unsafe near or equal depth rejection "+id);

        // A synchronous scratch-allocation refusal must keep the original
        // GPU cut intact, without routing the wrong rows to indirect draws.
        const jobs=players[1].device.geometryJobs,bind=jobs.depthBindings;
        jobs.depthBindings=()=>{throw new RangeError("test depth refusal")};
        try{
            sample=await compare("depth unavailable");
            check(!sample.r.depthActive&&sample.r.depthSkip==="test depth refusal","No bypass");
        }finally{jobs.depthBindings=bind}
        all(e=>{
            grid(e);
            e.canvas.width=1034;e.canvas.height=582;
            e.taa=true;e.reset=true;
        });
        for(let i=0;i<16;i++){
            all(e=>{
                if(i===5)e.setRenderScale(67);
                if(i===10)e.setRenderScale(50);
                e.camera[0]=Math.sin(i*.631)*.85;
                e.actors[72][5]=Math.sin(i*.913)*6;
                e.actors[72][7]=i*23;
            });
            wall(12*Math.cos(.53*i));
            await compare("motion "+i);
        }
        all(e=>{
            e.canvas.width=width;e.canvas.height=height;
            e.setRenderScale(100);e.taa=false;e.reset=true;
            grid(e,true);
        });
        sample=await compare("virtual occluder");
        check(sample.r.earlyCalls===1&&sample.r.occluded===64&&sample.r.pages===1&&sample.visible===0,
            "A selected virtual batch did not occlude");
        wall(0,-3);
        check(!(await compare("virtual occluder moved")).r.occluded,"Stale virtual depth");

        // Keep the 32×16 layout but use the denser headland archive.
        all(e=>{
            grid(e);
            for(const row of e.actors)if(row[1]===101){
                row[1]=100;
                row.splice(9,3,.021,.077,.097);
            }
            e.updateActors();
        });
        sample=await compare("dense covered");
        check(sample.r.occluded===512&&sample.r.occludedTriangles>1000000,"Dense workload");
        await time("dense covered");
        wall(6);
        await compare("dense partially covered");
        await time("dense partially covered");
        wall(0,-3);
        sample=await compare("dense wall behind geometry");
        check(!sample.r.occluded&&sample.visible>0,"Dense workload lost coverage");
        await time("dense wall behind geometry");

        // Pin a terminal parent while the rest of the real archive is still
        // unavailable, then compare a refined, multi-level resident cut.
        all(e=>{
            grid(e);e.actors.splice(1,511);
            e.actors[0].splice(3,3,0,99,0);
            e.actors[0].splice(9,3,3,3,3);
            e.updateActors();
            e.setGeometryBudget({pages:128,uploads:8,errorPx:0});
        });
        sample=await compare("missing children");
        check(sample.r.nodes.some(n=>n.terminal&&n.depth===0),"Missing root fallback");
        for(const e of players){
            for(let i=0;i<160;i++){
                e.draw(0);
                const c=e.geometryStats();
                if(!c.requested&&!c.pending&&!c.fallbacks)break;
                check(!c.faults&&i<159,"Geometry did not settle");
                await new Promise(resolve=>requestAnimationFrame(resolve));
            }
        }
        sample=await compare("refined behind wall");
        check(sample.r.splits>0&&sample.r.occluded>0,"No refined rejection");
        wall(0,-5);
        sample=await compare("refined revealed");
        check(sample.r.pages>1&&sample.visible>0,"Missing refined coverage");
        all(e=>e.setGeometryMode(true,true,false));
        wall(11);
        await compare("refined debug colors");
        players[1].setGpuGeometry(true);
        check(!players[1].gpuGeometryStats().depthBytes,"Hierarchy retained after disabling");
        check(!errors.length,errors[0]);
        return report;
    }finally{
        for(const e of players){
            const jobs=e.device.geometryJobs;
            e.dispose();
            check(!jobs.stats().workspaceBytes,"Geometry workspace leak");
        }
    }
}

const temp=mkdtempSync(join(tmpdir(),"schwartz-hiz-"));
try{
    const path=supplied?resolve(supplied):join(temp,"windward.mjs");
    if(!supplied)execFileSync(PYTHON||"python3",["build.py","--game","games/windward/game.toml",
        "--modules","gpu_geometry,upscale","--sdk-only","--compact","--sdk",path],
        {cwd:fileURLToPath(new URL("../",import.meta.url))});
    const args=["--ignore-gpu-blocklist","--enable-gpu","--use-angle=vulkan",
        "--enable-features=Vulkan","--disable-vulkan-surface","--enable-unsafe-webgpu"];
    if(!hardware)args.push("--enable-unsafe-swiftshader","--use-vulkan=swiftshader");
    const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,args});
    try{
        const page=await browser.newPage();
        // Keep the run offline and give WebGPU its required secure origin.
        await page.route("http://127.0.0.1/**",r=>r.request().url().endsWith("/windward.mjs")?
            r.fulfill({contentType:"text/javascript",path}):r.fulfill({contentType:"text/html",body:"<html/>"}));
        await page.goto("http://127.0.0.1/");
        const result=await page.evaluate(exercise,{hardware,benchmark:options.includes("--benchmark")});
        console.log(JSON.stringify(result,null,2));
    }finally{await browser.close()}
}finally{rmSync(temp,{recursive:true,force:true})}
