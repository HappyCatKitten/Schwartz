// End-to-end visibility and material check on Windward, including moving
// nonuniform transforms, mixed ordinary draws and changing residency.
//   node tests/visibility_buffer.mjs [--hardware] [--benchmark] [Windward.mjs]
// Add --microtriangles to compare hybrid and hardware visibility. Also
// pass --classic to use ordinary indexed draws as the hybrid reference.
// Add --batching to compare one packed hardware draw with per-page draws.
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
const batching=options.includes("--batching");
const micro=options.includes("--microtriangles"),classic=options.includes("--classic");
if(batching&&micro)throw new Error("Choose one reference comparison");
if(classic&&!micro)throw new Error("--classic requires --microtriangles");
const supplied=options.find(arg=>!arg.startsWith("--"));

async function exercise({hardware,benchmark,micro,classic,batching}){
    const sdk=await import("/windward.mjs");
    const check=(ok,message)=>{if(!ok)throw new Error(message)};
    const referenceIds=batching||micro&&!classic;
    const players=[],errors=[];
    const width=768,height=432;
    const pose=[0,100,14,0,0,60];
    const report={cases:[],timings:[]};
    const all=fn=>players.forEach(fn);
    const actor=(e,kind,x,y,z,size,color)=>{
        const row=e.createActor(kind,[x,y,z]);
        row.splice(9,10,...size,...color,.72,.08,.54,-1);
        e.addActor(row);
        return row;
    };
    const grid=(e,wall=true)=>{
        e.camera=pose.slice();
        e.actors=[];
        e.setGeometryBudget({pages:2,errorPx:0});
        for(let j=0;j<10;j++)for(let i=0;i<22;i++){
            const row=actor(e,101,(i-10.5)*.98,99.63+(j-4.5)*1.13,Math.sin(i*1.41+j)*.5,
                [.88,.95,.79],[.5+.45*Math.sin(i),.5+.45*Math.cos(j),.11]);
            row[7]=Math.sin(i+j)*73;
            if((i+j)%3===1)row[18]=(i+j)%7;
        }
        if(wall)actor(e,0,0,100,4,[23,14,.2],[.08,.26,.45]);
        e.updateActors();
    };
    // A repeat-wrapped 128x128 sRGB root tile with a colored gradient.
    function texture(){
        const bytes=132*132*4,data=new Uint8Array(68+bytes),header=new Uint32Array(data.buffer);
        data.set([83,67,84,73,76,69,0,1]);
        header.set([68,data.length,128,128,0,3,1,128,2,bytes],2);
        for(let y=0;y<132;y++)for(let x=0;x<132;x++){
            const u=(x-2)&127,v=(y-2)&127;
            data.set([16+u,96+v,30,255],68+4*(y*132+x));
        }
        const crc=parts=>{
            let value=-1;
            for(const bytes of parts)for(const byte of bytes){
                value^=byte;
                for(let i=0;i<8;i++)value=(value>>>1)^(-(value&1)&0xedb88320);
            }
            return ~value;
        };
        header[16]=crc([data.subarray(68)]);
        header[12]=crc([data.subarray(0,48),data.subarray(52,68)]);
        return data;
    }
    // Read the compute-produced point stream separately from the rendered
    // IDs. Prove that each software sample names exactly the pixel that won.
    async function verifyPoints(e,data,ids,grid){
        if(!data?.pixels)return;
        const {gpu,visibility}=e.device;
        const bytes=data.pixels*16;
        const buffer=gpu.createBuffer({size:bytes,usage:GPUBufferUsage.MAP_READ|GPUBufferUsage.COPY_DST});
        try{
            const encoder=gpu.createCommandEncoder();
            encoder.copyBufferToBuffer(visibility.micro.buffers.pixels,0,buffer,0,bytes);
            gpu.queue.submit([encoder.finish()]);
            await buffer.mapAsync(GPUMapMode.READ);
            const words=new Uint32Array(buffer.getMappedRange()),depth=new Float32Array(words.buffer);
            const stride=Math.ceil(grid.width/32)*64,used=new Set();
            for(let i=0;i<words.length;i+=4){
                const address=words[i],x=address%grid.width,y=Math.floor(address/grid.width);
                const index=y*stride+2*x;
                check(!used.has(address)&&depth[i+1]>0&&depth[i+1]<1,"Bad compute pixel or duplicate owner");
                check(ids[index]===words[i+2]&&ids[index+1]===words[i+3],"Software point missed its pixel");
                used.add(address);
            }
        }finally{buffer.destroy()}
    }
    // Validate the complete compacted draw stream, including pages that
    // are wholly occluded or do not contribute a single raster sample.
    async function verifySpans(e,r){
        const {gpu,visibility:v}=e.device;
        const {args,rows}=v.batching;
        const copy=gpu.createBuffer({size:16+rows.size,usage:GPUBufferUsage.MAP_READ|GPUBufferUsage.COPY_DST});
        try{
            const encoder=gpu.createCommandEncoder();
            encoder.copyBufferToBuffer(args,0,copy,0,16);
            encoder.copyBufferToBuffer(rows,0,copy,16,rows.size);
            gpu.queue.submit([encoder.finish()]);
            await copy.mapAsync(GPUMapMode.READ);
            const data=new Uint32Array(copy.getMappedRange());
            let spans=0;
            for(const cmd of r.commands)for(let j=0;j<cmd.count;j++){
                const row=cmd.first+j;
                for(let k=0;k<cmd.indices/3;k+=64){
                    const base=4+4*spans++;
                    const code=row|((k/64)<<13)|(Math.min(cmd.indices/3-k,64)<<23);
                    for(let c=0;c<4;c++){
                        const expected=c===2?code:v.map[row*4+c];
                        check(data[base+c]===expected,"Invalid span "+spans+" for row "+row+" at "+k);
                    }
                }
            }
            check(data[0]===192&&data[1]===spans&&!data[2]&&!data[3],"Wrong indirect span count");
            return spans;
        }finally{copy.destroy()}
    }
    async function capture(e){
        e.draw(0);
        const {gpu,context,textures,visibility}=e.device;
        const stats=e.visibilityBufferStats();
        const sources=[context.getCurrentTexture(),...textures.slice(6,9).map(t=>t.tex)];
        if(stats.active)sources.push(visibility.ids);
        const encoder=gpu.createCommandEncoder();
        const copies=sources.map(tex=>{
            const bpp=tex===visibility.ids?8:4;
            const stride=Math.ceil(tex.width*bpp/256)*256,size=stride*tex.height;
            const buffer=gpu.createBuffer({size,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
            encoder.copyTextureToBuffer({texture:tex},{buffer,bytesPerRow:stride},[tex.width,tex.height]);
            return buffer;
        });
        gpu.queue.submit([encoder.finish()]);
        try{
            const [r,hybrid]=await Promise.all([e.readGpuGeometry(),micro?e.readMicroTriangles():null,
                ...copies.map(b=>b.mapAsync(GPUMapMode.READ))]);
            check(!e.device.error&&!errors.length,e.device.error?.message||errors[0]);
            check(e.device.calls===e.stats[0]&&e.device.triangles===e.stats[1],"Primary counters changed");
            const [color,base,surface,tags,ids]=copies.map((b,i)=>i===4?
                new Uint32Array(b.getMappedRange()).slice():new Uint8Array(b.getMappedRange()).slice());
            await verifyPoints(e,hybrid,ids,sources[1]);
            const spans=stats.batching?.active?await verifySpans(e,r):null;
            return {r,stats,hybrid,spans,color,base,surface,tags,ids,viewport:sources[0],grid:sources[1]};
        }finally{for(const b of copies)b.destroy()}
    }
    function inspect(trial,isolated){
        const {stats,r,tags,ids}=trial;
        const rows=[];
        const pages=new Set(),triangles=new Set();
        for(const c of r.commands){
            let j=c.first;
            for(let i=c.first;i<c.first+c.capacity;i++){
                const n=r.nodes[i];
                if(n.selected)rows[j++]={key:(n.slot<<18)+n.page+1,object:n.object,limit:c.indices/3};
            }
            check(j===c.first+c.count,"Incorrect compacted row count");
        }
        let pixels=0,tracked=0;
        const stride=Math.ceil(stats.width/32)*64,tagStride=Math.ceil(stats.width/64)*256;
        for(let y=0;y<stats.height;y++)for(let x=0;x<stats.width;x++){
            const k=y*stride+2*x,t=y*tagStride+4*x;
            const key=ids[k],packed=ids[k+1],tag=tags[t]+256*tags[t+1];
            if(!key){
                check(!packed&&(!isolated||!tag),"Missing visible ID");
                continue;
            }
            const n=rows[packed>>>16];
            check(n?.key===key&&(packed&65535)<n.limit,"Page or triangle outside indirect range");
            if(isolated)check(tag===n.object,"Screen ID disagrees with compacted transform");
            pixels++;
            if(tags[t+3]>2)tracked++;
            pages.add(key);
            triangles.add(packed);
        }
        return {pixels,tracked,visiblePages:pages.size,visibleTriangles:triangles.size};
    }
    function error(a,b,{width,height},channels=4){
        check(a.length===b.length,"Attachment dimensions changed");
        const stride=Math.ceil(width/64)*256;
        let s=0,peak=0,large=0;
        for(let y=0;y<height;y++)for(let x=0;x<width;x++)for(let i=0;i<channels;i++){
            const j=y*stride+4*x+i;
            const d=Math.abs(a[j]-b[j]);
            s+=d*d;
            peak=Math.max(peak,d);
            large+=d>8;
        }
        return {rms:Math.sqrt(s/(width*height*channels)),peak,large};
    }
    async function compare(name,{isolated=false,active=true,hybrid=micro&&active}={}){
        const [ref,trial]=await Promise.all(players.map(capture));
        const {r,stats}=trial;
        if(!referenceIds)check(!ref.stats.enabled&&!ref.stats.active&&!ref.stats.workspaceBytes,
            "Disabled path allocated");
        check(!ref.hybrid&&!!trial.hybrid===hybrid,name+" unexpected compute status");
        if(hybrid){
            const q=trial.hybrid;
            check(q.triangles===r.triangles&&q.frame===r.frame&&q.workspaceBytes>0,
                name+" incorrect compute workload");
            check(q.hardware+q.uncovered+q.hidden+q.pixels===q.triangles&&q.hidden>=0&&q.uncovered>=0&&
                q.hardware===q.clipped+q.large+q.uncertain+q.multiSample+q.depthFallback,
                name+" unaccounted triangle");
        }
        check(stats.active===active,name+" active mismatch "+stats.reason);
        check(JSON.stringify(r?.nodes)===JSON.stringify(ref.r?.nodes)&&
            JSON.stringify(r?.commands)===JSON.stringify(ref.r?.commands),name+" changed cut");
        if(active)check(r?.active&&stats.frame===r.frame&&stats.indirectCalls===(stats.batching?.active?1:r.commands.length)&&
            stats.resolveCalls===1&&stats.pageBytes<=stats.atlasBytes,"Bad visibility counters");
        const tags=error(ref.tags,trial.tags,trial.grid);
        check(!tags.peak,name+" object/motion tags "+JSON.stringify(tags));
        const sample={name,triangles:r?.triangles,pages:r?.pages,occluded:r?.occluded,
            copied:stats.copiedBytes,upload:stats.uploadBytes,memory:stats.workspaceBytes,
            ...(active?inspect(trial,isolated):{reason:stats.reason})};
        sample.color=error(ref.color,trial.color,trial.viewport,3);
        sample.base=error(ref.base,trial.base,trial.grid);
        sample.surface=error(ref.surface,trial.surface,trial.grid);
        // Native interpolators and shader barycentrics differ by subtexels.
        // Packed octahedral normals also have a seam on the rear hemisphere.
        check(sample.color.rms<1.5&&sample.base.rms<1.2&&sample.surface.rms<6,
            name+" attachment regression "+JSON.stringify(sample));
        if(referenceIds&&active){
            check(ref.ids?.length===trial.ids.length&&trial.ids.every((k,i)=>k===ref.ids[i]),
                name+" different visibility IDs");
            check(!sample.base.peak&&!sample.surface.peak,name+" changed material resolve");
        }
        if(batching){
            check(!ref.stats.batching.enabled&&!ref.stats.batching.workspaceBytes,"Reference allocated spans");
            if(active)check(!sample.color.peak,name+" changed displayed colors");
            sample.batching=stats.batching;
            sample.spans=trial.spans;
        }
        if(micro)sample.compute=trial.hybrid;
        report.cases.push(sample);
        return {...sample,r,stats};
    }
    // Keep diagnostic timestamps out of the CPU and queue-drained wall
    // measurements. One extra batch measures the full frame and the region
    // from the first packing dispatch (or ordinary ID pass) to the last ID.
    async function clock(e,count){
        const d=e.device,gpu=d.gpu;
        if(!gpu.features.has("timestamp-query"))return [null,null];
        const size=count*32;
        const querySet=gpu.createQuerySet({type:"timestamp",count:count*4});
        const result=gpu.createBuffer({size,usage:GPUBufferUsage.QUERY_RESOLVE|GPUBufferUsage.COPY_SRC});
        const read=gpu.createBuffer({size,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
        let k=0,start,id;
        try{
            d.profileTimer={
                stamp(pass){
                    const stamp={querySet};
                    if(!start){start=true;stamp.beginningOfPassWriteIndex=k;}
                    if(!id&&(pass.label==="visibility IDs"||pass.label==="pack visibility")){
                        id=true;stamp.beginningOfPassWriteIndex=k+1;
                    }
                    if(pass.label==="visibility IDs")stamp.endOfPassWriteIndex=k+2;
                    if(pass.label==="present")stamp.endOfPassWriteIndex=k+3;
                    if("beginningOfPassWriteIndex" in stamp||"endOfPassWriteIndex" in stamp)
                        pass.timestampWrites=stamp;
                },
                resolve(encoder){
                    check(id,"Missing visibility pass");
                    k+=4;start=id=false;
                    if(k!==count*4)return;
                    encoder.resolveQuerySet(querySet,0,k,result,0);
                    encoder.copyBufferToBuffer(result,0,read,0,size);
                }
            };
            for(let i=0;i<count;i++)e.draw(0);
            check(k===count*4,"Benchmark SDK needs profiling");
            await read.mapAsync(GPUMapMode.READ);
            const ticks=new BigUint64Array(read.getMappedRange());
            let frame=0,region=0;
            for(let i=0;i<ticks.length;i+=4){
                check(ticks[i]>0n&&ticks[i]<=ticks[i+1]&&ticks[i+1]<=ticks[i+2]&&ticks[i+2]<=ticks[i+3],
                    "Invalid GPU clock sequence");
                frame+=Number(ticks[i+3]-ticks[i]);
                region+=Number(ticks[i+2]-ticks[i+1]);
            }
            return [frame/count/1e6,region/count/1e6];
        }finally{
            d.profileTimer=null;
            querySet.destroy();result.destroy();read.destroy();
        }
    }
    async function time(name){
        if(!benchmark)return;
        const count=micro?12:24,warm=count,pairs=micro?8:12;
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
            const elapsed=(performance.now()-start)/count;
            const clocks=batching?await clock(e,count):[];
            series[i].push([(submitted-start)/count,elapsed,...clocks]);
        }
        const median=a=>{
            a.sort((x,y)=>x-y);
            return (a[pairs/2-1]+a[pairs/2])/2;
        };
        report.timings.push({name,count,warm,pairs,runs:series.map((values,i)=>({
            visibility:referenceIds||!!i,compute:micro&&!!i,
            ...(batching?{batching:players[i].visibilityBufferStats().batching.active,
                calls:players[i].visibilityBufferStats().indirectCalls,
                gpuMs:values[0][2]===null?null:median(values.map(v=>v[2])),
                visibilityGpuMs:values[0][3]===null?null:median(values.map(v=>v[3]))}:{}),
            submitMs:median(values.map(v=>v[0])),elapsedMs:median(values.map(v=>v[1]))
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
            check(!e.visibilityBufferStats().enabled,"Visibility must be opt-in");
            if(enabled||referenceIds)e.setVisibilityBuffer(true);
            if(batching){
                check(!e.visibilityBufferStats().batching.enabled,"Batching must be opt-in");
                if(enabled)e.setVisibilityBatching(true);
            }
            if(micro){
                check(!e.microTriangleStats().enabled&&!e.microTriangleStats().workspaceBytes,
                    "Compute coverage must be opt-in");
                if(enabled)e.setMicroTriangles(true);
            }
            e.setGeometryBudget({pages:2,errorPx:0});
        }
        let sample=await compare("Windward coarse");
        check(sample.copied===sample.stats.pageBytes&&sample.visiblePages===2,"Missing initial archive");
        sample=await compare("Windward stationary");
        check(!sample.copied&&!sample.upload,"Stationary geometry was copied again");
        if(batching)check(!sample.batching.active&&!sample.batching.workspaceBytes,"Small plan should bypass packing");
        await time("Windward coarse");
        async function settle(budget){
            all(e=>e.setGeometryBudget(budget));
            for(const e of players){
                for(let i=0;i<180;i++){
                    e.draw(0);
                    const c=e.geometryStats();
                    if(!c.requested&&!c.pending&&!c.fallbacks)break;
                    check(!c.faults&&i<179,"Geometry did not settle");
                    await new Promise(resolve=>requestAnimationFrame(resolve));
                }
            }
        }
        await settle({pages:384,errorPx:1.75,uploads:16});
        sample=await compare("Windward streamed");
        check(sample.visiblePages>8&&sample.r.splits&&!sample.copied,"No resident refinement");
        if(batching)check(sample.batching.active&&sample.spans,"No streamed spans");
        await time("Windward streamed");
        if(batching){
            for(const [name,budget] of [
                ["Windward high",{pages:768,triangles:800000,errorPx:.65,bytes:48<<20,uploads:16}],
                ["Windward finest",{pages:2048,triangles:1500000,errorPx:0,bytes:60<<20,uploads:16}]
            ]){
                await settle(budget);
                sample=await compare(name);
                check(sample.batching.active&&sample.spans>3000,"Missing long scan");
                await time(name);
            }
            sample=await compare("stable layout");
            check(sample.batching.layoutReused,"Repeated layout rebuilt");
            const e=players[1],b=e.device.visibility.batching;
            const limit=b.limit;
            try{
                b.limit=16;
                sample=await compare("span refusal");
                check(!sample.batching.active&&sample.batching.reason==="Visibility span limit","Storage refusal");
            }finally{b.limit=limit}
            e.setVisibilityBatching(false);
            check(!e.visibilityBufferStats().batching.workspaceBytes,"Leaked spans on disable");
            await compare("batching off");
            e.setVisibilityBatching(true);
            // Exercise the same shader on tiny synthetic plans below the
            // normal crossover, including zero instances and coplanar ties.
            b.minimum=1;
        }
        all(e=>e.setGeometryMode(true,true,false));
        await compare("cluster colors");
        all(e=>{e.setGeometryMode(true,false,false);grid(e,false)});
        sample=await compare("open grid",{isolated:true});
        check(sample.pixels>10000&&sample.visibleTriangles>1000&&sample.r.commands.length>1,
            "No visible multi-batch geometry");
        if(!batching)await time("open grid");

        // Two replicas with distinct actor IDs and exactly identical depth.
        all(e=>{
            e.actors[1].splice(3,9,...e.actors[0].slice(3,12));
            e.updateActors();
        });
        await compare("coplanar placements",{isolated:true});

        // A stress case for expensive opaque overdraw. Draw the farthest
        // textured outcrop first so every layer passes the evolving depth test.
        all(e=>{
            e.actors=[];
            for(let i=0;i<16;i++){
                const row=actor(e,101,0,94,-8+i*.55,[18,13,1.3],[.58,.87,.91]);
                row[18]=i%7;
            }
            e.updateActors();
        });
        sample=await compare("16 textured layers",{isolated:true});
        check(sample.pixels>32000&&sample.pages===16,"Missing layered overdraw");
        if(!batching)await time("16 textured layers");

        if(micro){
            // Two different real root meshes pushed toward subpixel sizes.
            // Their triangle counts exercise long prefix scans and tails.
            for(const [kind,name,size] of [[101,"dense outcrops",[.48,.5,.5]],
                                          [100,"dense headlands",[.009,.030,.037]]]){
                all(e=>{
                    e.actors=[];
                    for(let j=0;j<16;j++)for(let i=0;i<32;i++){
                        const row=actor(e,kind,(i-15.5)*.8,99.63+(j-7.5)*.78,Math.sin(i*1.41+j)*.5,
                            size,[.56,.11,.08]);
                        row[18]=(i+j)%7;
                    }
                    e.updateActors();
                });
                sample=await compare(name,{isolated:true});
                const q=sample.compute;
                check(q.triangles>300000&&q.pixels>1000&&q.uncovered>100000&&q.depthFallback>0,
                    "No substantial hybrid workload");
                await time(name);
            }
            all(e=>{e.camera[0]=.077;e.camera[3]=-.008;e.actors[130][7]=123;e.updateActors()});
            await compare("dense subpixel motion",{isolated:true});
            const engine=players[1],worker=engine.device.visibility.micro;
            const cap=worker.limit;
            worker.limit=16;
            try{
                await compare("compute storage refusal",{hybrid:false});
                check(engine.microTriangleStats().reason==="Compute workspace limit","Missing compute bypass");
            }finally{worker.limit=cap}
            engine.setMicroTriangles(false);
            check(!engine.microTriangleStats().workspaceBytes,"Compute workspace leak");
            await compare("compute disabled",{hybrid:false});
            engine.setMicroTriangles(true);
        }

        all(e=>{e.setGpuGeometry(true,true);grid(e)});
        sample=await compare("covered");
        check(sample.occluded===220&&!sample.pixels,"Occluded pages wrote pixels");
        all(e=>{e.actors.at(-1)[3]=6;e.updateActors()});
        sample=await compare("partial occlusion");
        check(sample.pixels&&sample.occluded&&sample.r.commands.some(c=>c.count&&c.count<c.capacity),
            "No partially compacted command");
        all(e=>{e.camera=[0,100,-14,Math.PI,0,60]});
        sample=await compare("180 degree camera cut");
        check(sample.pixels&&!sample.occluded,"Stale visibility on cut");
        all(e=>{
            grid(e,false);
            e.actors[0].splice(3,3,0,99.62,13.43);
            e.actors[1].splice(3,3,0,99.62,14.01);
            e.updateActors();
        });
        await compare("near plane and eye",{isolated:true});
        all(e=>{
            grid(e,false);
            e.canvas.width=786;e.canvas.height=442;e.taa=true;e.reset=true;
        });
        let tracked=0;
        for(let i=0;i<12;i++){
            all(e=>{
                if(i===4)e.setRenderScale(67);
                if(i===8)e.setRenderScale(50);
                e.camera[0]=Math.sin(i*.631)*.85;
                e.actors[93][5]=Math.sin(i*.913)*6;
                e.actors[93][7]=i*23;
                e.updateActors();
            });
            sample=await compare("motion "+i,{isolated:true});
            tracked+=sample.tracked;
        }
        check(tracked>0,"No temporal motion records");
        const trial=players[1],v=trial.device.visibility,limit=v.limit;
        v.limit=16;
        try{
            sample=await compare("storage refusal",{active:false});
            check(sample.stats.reason==="Page storage limit","Missing storage fallback");
        }finally{v.limit=limit}
        all(e=>{e.setGpuGeometry(false);e.taa=false;e.reset=true});
        await compare("CPU fallback",{active:false});
        all(e=>{e.setGpuGeometry(true);e.setRenderScale(100)});
        trial.setVisibilityBuffer(false);
        check(!trial.visibilityBufferStats().workspaceBytes,"Visibility workspace leak");
        if(micro)check(!trial.microTriangleStats().workspaceBytes,"Nested workspace leak");
        await compare("disabled",{active:false});
        trial.setVisibilityBuffer(true);
        sample=await compare("re-enabled",{isolated:true});
        check(sample.copied&&sample.upload,"No refresh after reactivation");
        for(const e of players){
            const src=e.virtual.sources.get(1).source;
            const data=await src.get(0,src.size);
            await e.mountGeometry(1,data);
        }
        sample=await compare("same-handle remount",{isolated:true});
        check(sample.copied&&!sample.upload,"Stale reused page");
        if(trial.mountTexture){
            all(e=>{for(const a of e.actors)a[18]=-6;e.updateActors()});
            const before=await capture(trial);
            const tile=texture();
            for(const e of players)await e.mountTexture(tile);
            sample=await compare("UV texture stream",{isolated:true});
            const after=await capture(trial);
            check(error(before.base,after.base,after.grid).rms>8,"UV tile had no effect");
        }
        check(!errors.length,errors[0]);
        return report;
    }finally{
        for(const e of players){
            const v=e.device.visibility;
            e.dispose();
            check(!v.stats().workspaceBytes,"Visibility workspace leak after disposal");
            if(micro)check(!v.micro.stats().workspaceBytes,"Compute workspace leak after disposal");
        }
    }
}

const temp=mkdtempSync(join(tmpdir(),"schwartz-visibility-"));
try{
    const path=supplied?resolve(supplied):join(temp,"windward.mjs");
    if(!supplied)execFileSync(PYTHON||"python3",["build.py","--game","games/windward/game.toml",
        "--modules",(micro?"microtriangles":batching?"visibility_batching,profiling":"visibility_buffer")+
            ",upscale,textures,texture_stream,shadows",
        "--sdk-only","--compact","--sdk",path],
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
        const result=await page.evaluate(exercise,{hardware,micro,classic,batching,benchmark:options.includes("--benchmark")});
        console.log(JSON.stringify(result,null,2));
    }finally{await browser.close()}
}finally{rmSync(temp,{recursive:true,force:true})}
