// A real mirrored actor, cascaded directional shadow and six-face probe.
// The runner uses a one-page source mesh as an independent control.
import assert from "node:assert/strict";
import {createHash} from "node:crypto";
import {mkdirSync,readFileSync,writeFileSync} from "node:fs";
import {join,resolve} from "node:path";
import {pathToFileURL} from "node:url";
import {parseArgs} from "node:util";
import {png} from "./showcase/rgba.mjs";

const {values:arg}=parseArgs({options:{
    ...Object.fromEntries(["sdk","fixture","out","review","summary"].map(k=>[k,{type:"string"}])),
    hardware:{type:"boolean"},"check-inputs":{type:"boolean"}
}});
if(arg.review){
    verify(JSON.parse(readFileSync(arg.review,"utf8")));
    process.exit(0);
}
assert(arg.sdk&&arg.fixture,"Use --sdk test.mjs --fixture DIR");
const inputs=new Map([["/sdk.mjs",resolve(arg.sdk)],["/reader.mjs",resolve("tests/webgpu_web.mjs")],
    ...["full","roof"].map(name=>["/"+name,join(resolve(arg.fixture),name+".scmesh")])]);
const hash=bytes=>createHash("sha256").update(bytes).digest("hex");
const hashes=Object.fromEntries([...inputs].map(([key,path])=>[key,hash(readFileSync(path))]));
assert.notEqual(hashes["/full"],hashes["/roof"]);
if(arg["check-inputs"]){console.log(hashes);process.exit(0)}
const width=960,height=540;

async function proof({width,height,hardware}){
    const {createEngine}=await import("/sdk.mjs");
    const {readFrame}=await import("/reader.mjs");
    const assert=(ok,message)=>{if(!ok)throw new Error(message)};
    const load=async file=>new Uint8Array(await (await fetch("/"+file)).arrayBuffer());
    const full=await load("full"),roof=await load("roof");
    const e=await createEngine(Object.assign(document.createElement("canvas"),{width,height}),0,{backend:"webgpu"});
    const d=e.device,gpu=d.gpu,errors=[];
    const result={device:d.name,positions:{},route:{},frames:{},comparisons:{},shots:{}};
    const tick=()=>new Promise(resolve=>requestAnimationFrame(resolve));
    const pipelines={};
    // depth24plus cannot be copied as raw depth. Read the actual resolved
    // texels in a diagnostic GPU pass, preserving the sampled f32 bit pattern.
    async function plane(id){
        const {tex,view}=d.textures[id],{width:w,height:h}=tex;
        const mode=id===4?"depth":id===24?"id":"copy";
        const step=id===21?8:4,row=w*step,stride=mode==="copy"?Math.ceil(row/256)*256:row,size=stride*h;
        const usage=GPUBufferUsage;
        const buffer=gpu.createBuffer({size,usage:usage.MAP_READ|usage.COPY_DST});
        let storage;
        try{
            const encoder=gpu.createCommandEncoder();
            if(mode==="copy"){
                encoder.copyTextureToBuffer({texture:tex},{buffer,bytesPerRow:stride},[w,h]);
            }else{
                storage=gpu.createBuffer({size,usage:usage.STORAGE|usage.COPY_SRC});
                if(!pipelines[mode]){
                    const depth=mode==="depth";
                    const module=gpu.createShaderModule({code:
                        "@group(0) @binding(0) var source: "+(depth?"texture_depth_2d":"texture_2d<f32>")+";"+
                        "@group(0) @binding(1) var<storage,read_write> dest: array<u32>;"+
                        "@compute @workgroup_size(8,8) fn read(@builtin(global_invocation_id) p:vec3u){"+
                        "let size=textureDimensions(source); if(any(p.xy>=size)){return;}"+
                        "let value=textureLoad(source,vec2i(p.xy),0);"+
                        "dest[p.y*size.x+p.x]="+(depth?"bitcast<u32>(value)":"pack4x8unorm(value)")+";}"});
                    pipelines[mode]=await gpu.createComputePipelineAsync({layout:"auto",compute:{module,entryPoint:"read"}});
                }
                const pipeline=pipelines[mode];
                const pass=encoder.beginComputePass();
                pass.setPipeline(pipeline);
                pass.setBindGroup(0,gpu.createBindGroup({layout:pipeline.getBindGroupLayout(0),
                    entries:[{binding:0,resource:view},{binding:1,resource:{buffer:storage}}]}));
                pass.dispatchWorkgroups(Math.ceil(w/8),Math.ceil(h/8));pass.end();
                encoder.copyBufferToBuffer(storage,0,buffer,0,size);
            }
            gpu.queue.submit([encoder.finish()]);
            await buffer.mapAsync(GPUMapMode.READ);
            const mapped=new Uint8Array(buffer.getMappedRange());
            const bytes=new ArrayBuffer(row*h),out=new Uint8Array(bytes);
            for(let y=0;y<h;y++)out.set(mapped.subarray(y*stride,y*stride+row),y*row);
            if(id===4)return new Float32Array(bytes);
            if(id===21)return new Float16Array(bytes);
            if(id===24)return new Uint32Array(bytes);
            return new Uint8Array(bytes);
        }finally{storage?.destroy();buffer.destroy()}
    }
    function compare(a,b,components,tolerance=0){
        assert(a.length===b.length,"Attachment dimensions changed");
        let sum=0,max=0,changed=0;
        for(let i=0;i<a.length;i+=components){
            let peak=0;
            for(let j=0;j<components;j++){
                const v=Math.abs(a[i+j]-b[i+j]);
                peak=Math.max(peak,v);sum+=v;
            }
            max=Math.max(max,peak);
            if(peak>tolerance)changed++;
        }
        assert(Number.isFinite(sum),"Nonfinite renderer output");
        return {pixels:a.length/components,changed,max,mae:sum/a.length};
    }
    const compareAll=(a,b)=>({
        final:compare(a.final,b.final,4),mirror:compare(a.mirror,b.mirror,4,.001),
        nearShadow:compare(a.nearShadow,b.nearShadow,1,.00001),
        capture:compare(a.capture,b.capture,4),mask:compare(a.mask,b.mask,1),
    });
    function preview(linear){
        // Diagnostic mirror preview only. Final images and numerical comparisons
        // always use unchanged readbacks.
        const out=new Uint8Array(linear.length);
        for(let i=0;i<linear.length;i++){
            const l=Math.max(0,linear[i]);
            out[i]=i%4===3?255:Math.round(255*Math.pow(l/(1+l),1/2.2));
        }
        return out.toBase64();
    }
    const stats=()=>e.geometryStats();
    const draw=async()=>{
        await tick();e.draw(0);
        const s=stats();
        assert(!d.error&&!errors.length&&!s.faults,d.error?.message||errors[0]||s.lastError||"Page fault");
        assert(s.resident<=s.budget.pages&&s.gpuBytes<=s.budget.bytes,"Cache overflow");
        return s;
    };
    async function settle(){
        let quiet=0;
        for(let i=0;i<120;i++){
            const state=await draw();
            quiet=state.pending||state.requested?0:quiet+1;
            if(quiet>=4)return;
        }
        throw new Error("Unsettled "+JSON.stringify(stats()));
    }
    function actor(kind,pos,size,color,glow=0,flags=0){
        const row=e.createActor(kind,[pos[0],pos[1]+water,pos[2]]);
        row.splice(9,10,...size,...color,.28,.24,glow,-1);
        row[2]=flags;row[19]=row[23]=row[25]=0;
        e.addActor(row);return row[0];
    }
    const reference={};
    // The empty-scene prefab includes a solid plane at y=0. Keep it below
    // the water surface so its top cannot occlude reflected geometry.
    const water=4;
    const visible=[0,water+2.1,10,0,-.10,60],hidden=[0,water+2.1,10,0,-.415,40];
    result.positions={visible,hidden};
    try{
        assert(e.backend==="webgpu"&&(!hardware||!(/swiftshader|llvmpipe|software/i.test(d.name)||
            gpu.adapterInfo?.isFallbackAdapter)),"Unexpected GPU "+d.name);
        gpu.addEventListener("uncapturederror",event=>errors.push(event.error.message));
        e.taa=false;e.quality=2;
        e.setGpuGeometry(true,false);e.setGeometryResidency(true);
        e.setGeometryTraversal?.(true,true);
        e.setGeometryBudget({pages:192,bytes:16<<20,triangles:100000,errorPx:0,uploads:8,transferBytes:512<<10});
        Object.assign(e.settings,{2:38,3:52,4:6.5,6:1,7:.001,9:water,10:0,11:0,12:-.15,15:.18,19:0,37:0,38:1});
        e.updateSettings();
        let roofId;
        function pavilion(){
            e.actors=[];
            roofId=actor(100,[0,6,-6],[1,1,1],[1,1,1],.15);
            const timber=[.32,.074,.022],gold=[1,.52,.11],stone=[.31,.3,.28];
            actor(0,[0,.06,-5.4],[13,.65,6],stone);
            actor(0,[0,.4,-5.4],[12.6,.18,5.6],[.51,.44,.33]);
            for(const z of [-7.5,-4.5])for(const x of [-3.35,3.35]){
                actor(0,[x,3.1,z],[.2,5.3,.24],timber);
                actor(0,[x,.74,z],[.42,.5,.5],stone);
                actor(0,[x,5.64,z],[.57,.14,.56],gold);
            }
            for(const z of [-7.5,-4.5])actor(0,[0,5.81,z],[7.9,.13,.31],timber);
            for(const x of [-2.64,-1.32,0,1.32,2.64]){
                actor(0,[x,5.25,-4.5],[.025,1,.025],timber);
                actor(1,[x,4.6,-4.5],[.34,.51,.34],[1,.25,.04],5);
                actor(15,[x,4.72,-5.45],[.25,.25,.25],[1,.57,.23],4.5);
            }
            actor(1,[0,1.4,-5.5],[.6,.6,.6],[.84,.93,.97],0,8);
            for(const x of [-5,5]){
                actor(0,[x,.94,-5.4],[.16,1.2,5.5],timber);
                actor(0,[x,1.6,-5.4],[.22,.12,5.75],gold);
            }
            e.updateActors();e.setProbe(false);e.setProbe(true);
        }
        async function record(mode,pose){
            await settle();await tick();e.draw(0);
            const final=await readFrame(e);
            const mirror=await plane(21),nearShadow=await plane(4),capture=await plane(31),ids=await plane(24);
            const mask=Uint8Array.from(ids,x=>+(roofId===(x&65535)));
            const roofPixels=mask.reduce((n,x)=>n+x,0);
            const scene={final,mirror,nearShadow,capture,mask};
            const key=mode+"-"+pose;
            const stat=stats();
            const traversal=e.gpuGeometryStats().traversal;
            result.frames[key]={roofPixels,stat,probe:e.probeStats(),traversalActive:!!traversal?.active};
            console.log(key,"mirror samples",roofPixels);
            if(mode==="full")reference[pose]=scene;
            else{
                result.comparisons[key]=compareAll(scene,reference[pose]);
                console.log(key,JSON.stringify(result.comparisons[key]));
            }
            result.shots[key]={final:final.toBase64(),mirror:preview(mirror)};
        }
        for(const mode of ["full","before","after"]){
            await e.mountGeometry(0,mode==="full"?full:roof);
            e.setGeometryViews(mode==="after");
            e.setGeometryMode(true,false,true);
            pavilion();
            e.camera=visible.slice();e.reset=true;
            await record(mode,"visible");
            const route=result.route[mode]=[];
            let firstOffscreen=null;
            for(let i=1;i<=16;i++){
                e.camera[4]=visible[4]+(hidden[4]-visible[4])*i/16;
                e.camera[5]=visible[5]+(hidden[5]-visible[5])*i/16;
                const s=await draw();
                const ids=await plane(24);
                const mirrorPixels=ids.reduce((n,x)=>n+Number((x&65535)===roofId),0);
                route.push({cameraInstances:s.instances,mirrorPixels,resident:s.resident});
                if(!s.instances&&firstOffscreen===null)firstOffscreen=i;
            }
            e.camera=hidden.slice();
            await record(mode,"hidden");
            result.frames[mode+"-hidden"].firstOffscreen=firstOffscreen;
        }
        // Cold start with only the mirror, shadows and capture able to request detail.
        e.setGeometryMode(true,false,true);e.setProbe(false);e.setProbe(true);
        await record("cold","hidden");
        const pages=new DataView(roof.buffer).getUint32(8,true);
        await e.mountGeometry(1,roof);
        e.setGeometryBudget({pages:pages+1,uploads:2});
        actor(101,[0,.62,6.6],[.2,.2,.2],[1,1,1]);
        e.updateActors();
        await settle();
        const pressure=result.pressure=stats();
        console.log("pressure",JSON.stringify(pressure));

        assert(!d.error&&!errors.length,d.error?.message||errors[0]);
        return result;
    }finally{e.dispose()}
}

assert(arg.out,"Choose a new --out capture directory");
const out=resolve(arg.out);mkdirSync(out);
const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,args:[
    "--enable-gpu","--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-features=Vulkan",
    "--use-angle=vulkan","--disable-vulkan-surface",...(arg.hardware?
    ["--use-vulkan=native"]:["--use-vulkan=swiftshader","--enable-unsafe-swiftshader","--use-webgpu-adapter=swiftshader"])]});
try{
    const page=await browser.newPage({viewport:{width,height}});
    const errors=[];
    page.on("pageerror",error=>errors.push(error.message));
    page.on("console",message=>console.log(message.text()));
    await page.route("http://localhost/**",route=>{
        const file=new URL(route.request().url()).pathname;
        if(file==="/")return route.fulfill({contentType:"text/html",body:"<html/>"});
        if(!inputs.has(file))return route.abort();
        return route.fulfill({path:inputs.get(file),contentType:file.endsWith(".mjs")?"text/javascript":"application/octet-stream"});
    });
    await page.goto("http://localhost/");
    const data=await page.evaluate(proof,{width,height,hardware:!!arg.hardware});
    for(const [name,shots] of Object.entries(data.shots))for(const [id,pixels] of Object.entries(shots)){
        const file=join(out,name+"-"+id+".png"),div=id==="mirror"?2:1;
        writeFileSync(file,png(Buffer.from(pixels,"base64"),width/div,height/div));
    }
    delete data.shots;
    const report={browser:browser.version(),hardware:!!arg.hardware,width,height,hashes,...data};
    writeFileSync(join(out,"views.json"),JSON.stringify(report,null,2)+"\n");
    assert.deepEqual(errors,[]);
    verify(report);
}finally{await browser.close()}

function verify(data){
    const rows=data.comparisons,baseline=rows["before-hidden"],pressure=data.pressure;
    for(const mode of ["full","before","after","cold"]){
        const r=data.frames[mode+"-hidden"];
        assert(!r.stat.instances&&r.roofPixels>400&&r.probe.active,"Offscreen proof invalid "+JSON.stringify(r));
    }
    for(const mode of ["full","before","after"]){
        const start=data.frames[mode+"-visible"];
        assert(start.stat.instances===1&&start.roofPixels>400,"Roof absent at route start");
        assert(data.route[mode].every(s=>s.mirrorPixels>400),"Mirror dropped the roof in motion");
        assert(data.frames[mode+"-hidden"].firstOffscreen>0);
    }
    assert.equal(data.route.after.length,16);
    assert.equal(data.frames["after-hidden"].firstOffscreen,data.frames["full-hidden"].firstOffscreen);
    assert.deepEqual(data.route.after.map(s=>s.mirrorPixels),data.route.full.map(s=>s.mirrorPixels),
        "Reflected silhouette diverged during movement");
    const warm=data.frames["after-hidden"].stat;
    const cold=data.frames["cold-hidden"].stat;
    assert(cold.views.issued===0&&cold.views.shared>0&&cold.views.reflection>0&&cold.views.capture>0&&
        cold.views.shadow>0&&cold.resident>1,"Missing multi-view demand "+JSON.stringify(cold));
    assert.equal(warm.received,data.frames["after-visible"].stat.received,"Moving away reloaded retained pages");
    assert.equal(cold.totalEvictions-warm.totalEvictions,warm.resident-1,"Cold control retained optional pages");
    assert(cold.received>warm.received&&cold.views.shared===warm.resident-1&&
        cold.views.camera===0&&cold.views.resident===cold.views.shared,"Cold acquisition did not reload shared pages");
    assert.equal(cold.gpuBytes,warm.gpuBytes);
    assert.equal(pressure.resident,pressure.budget.pages);
    assert(pressure.instances===1&&pressure.triangles===pressure.sourceTriangles&&pressure.views.limited>0,
        "A cold visible mesh lost detail to secondary data "+JSON.stringify(pressure));
    for(const key of ["final","mirror","nearShadow","capture","mask"]){
        assert(baseline[key].changed>10,key+" insensitive to refinement");
        for(const phase of ["after-hidden","cold-hidden"]){
            assert(rows[phase][key].changed<=baseline[key].changed*.01,phase+" "+key+" regression");
        }
    }
    for(const name of ["after-visible","after-hidden","cold-hidden"]){
        for(const [plane,values] of Object.entries(rows[name]))
            assert.equal(values.max,0,"Non-identical "+name+" "+plane);
    }
    if(arg.summary){
        const {device,width,height,hardware,positions}=data;
        const summary={device,width,height,hardware,positions,
            traversalActive:data.frames["after-visible"].traversalActive,
            firstOffscreen:data.frames["after-hidden"].firstOffscreen,
            reflectedSamples:Object.fromEntries(Object.entries(data.route).map(([k,v])=>[k,v.map(f=>f.mirrorPixels)])),
            changedPixels:Object.fromEntries(Object.entries(rows).map(([k,v])=>[k,
                Object.fromEntries(Object.entries(v).map(([attachment,r])=>[attachment,r.changed]))])),
            cold:{shared:cold.views.shared,camera:cold.views.camera,gpuBytes:cold.gpuBytes,
                reloadedBytes:cold.received-warm.received},
            pressure:{resident:pressure.resident,pageBudget:pressure.budget.pages,
                triangles:pressure.triangles,sourceTriangles:pressure.sourceTriangles,
                camera:pressure.views.camera,limited:pressure.views.limited}};
        writeFileSync(arg.summary,JSON.stringify(summary,null,2)+"\n");
    }
    console.log("Passed offscreen roof, cold acquisition and competing-camera checks.");
}
