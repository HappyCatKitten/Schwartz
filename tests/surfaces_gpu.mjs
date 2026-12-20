// Generate a UV mesh and two cutout panels. The actual Rust cooker writes
// their cluster archive. No showcase media, server or CDN is required.
//   node tests/surfaces_gpu.mjs [--hardware] [--batching] [--layers] [--work PATH] [--sdk SDK]
//   node tests/surfaces_gpu.mjs --before-sdk OLD --sdk NEW --panels OUTPUT
import {execFileSync} from "node:child_process";
import {createHash} from "node:crypto";
import {mkdirSync,mkdtempSync,readFileSync,rmSync,writeFileSync} from "node:fs";
import {tmpdir} from "node:os";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";
import {parseArgs} from "node:util";
import {png} from "./showcase/rgba.mjs";

const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const root=fileURLToPath(new URL("../",import.meta.url));
const {values:options}=parseArgs({options:{
    hardware:{type:"boolean"},batching:{type:"boolean"},layers:{type:"boolean"},work:{type:"string"},sdk:{type:"string"},
    panels:{type:"string"},"before-sdk":{type:"string"}
}});
const {hardware=false,batching=false}=options;
const path=name=>options[name]?resolve(options[name]):null;
const work=path("work"),provided=path("sdk"),baseline=path("before-sdk"),panels=path("panels");
if(!!baseline!==!!panels)throw Error("--before-sdk and --panels must be provided together");
const scratch=mkdtempSync(join(tmpdir(),"schwartz-surface-"));
const sdkPath=provided??join(scratch,"sdk.mjs");
const hash=bytes=>createHash("sha256").update(bytes).digest("hex");

function saveCapture(out,{report,frames,format,width,height},inputs,sdk){
    if(!["bgra8unorm","rgba8unorm"].includes(format))throw Error("Unexpected canvas format");
    const hashes={};
    mkdirSync(out,{recursive:true});
    for(const phase of ["noEmission","stationary","moving","stopped"]){
        for(const [i,key] of ["display","base","normal","identity","irradiance"].entries()){
            const bytes=Buffer.from(frames[phase][i],"base64");
            if(i===0&&format==="bgra8unorm"){
                for(let j=0;j<bytes.length;j+=4){
                    const r=bytes[j+2];bytes[j+2]=bytes[j];bytes[j]=r;
                }
            }
            const name=phase+"-"+key+".png",data=png(bytes,width,height);
            writeFileSync(join(out,name),data);
            hashes[name]=hash(data);
        }
    }
    const capture={version:1,width,height,format,batching,fixture:hash(readFileSync(new URL(import.meta.url))),
        sdk:hash(readFileSync(sdk)),inputs,...report,hashes};
    writeFileSync(join(out,"capture.json"),JSON.stringify(capture,null,2)+"\n");
}

// SCWORLD v1, two transformed instances of one surface and a solid
// background seen through the alpha test. UV1 is zero for this rigid
// model. The authored lightmap rectangle selects a fixed test location.
function buildFixture(){
    const actor=(id,kind,p,size,color)=>{
        const row=new Float32Array(32);
        row.set([id,kind,0,...p,0,0,0,...size,...color,.5,0,0,-1,0,1]);row[27]=1;
        return row;
    };
    const props=[3,0,42,15,7.6,0,1,.0039,59,0,.64,.71,-.23,1.11,1.095,.25,
        .27,1.18,.87,.28,0,0,0,2000,16,4.7,6.6,1,.85,.95,1,.31,.045,.32,.37,26,0,0,0,0];
    const vertices=[],indices=[];
    const width=24,height=16;
    for(let y=0;y<=height;y++)for(let x=0;x<=width;x++){
        const u=x/width,v=y/height;
        vertices.push(2*u-1,2*v-1,0,0,0,1,u,v,0,0,4,32);
        const i=y*(width+1)+x,up=i+width+1;
        if(x<width&&y<height)indices.push(i,i+1,up,i+1,up+1,up);
    }
    const parts=[Buffer.from("SCWORLD\x01"),new Uint32Array([3,0,1]),
        new Float32Array([...props,0,0,4,0,0,55]),
        actor(41,100,[-1.35,0,0],[1.15,1.36,1],[1,.85,1]),
        actor(42,100,[1.35,0,0],[1.12,1.17,1],[.80,1,.92]),
        actor(43,0,[0,0,-.8],[8,5,.3],[.08,.16,.34]),
        new Uint32Array([vertices.length/12,indices.length]),
        new Float32Array(vertices),new Uint32Array(indices)];
    const file=join(scratch,"test.scw");
    writeFileSync(file,Buffer.concat(parts.map(p=>Buffer.from(p.buffer,p.byteOffset,p.byteLength))));
    execFileSync("cargo",["run","--quiet","--release","--example","cook","--no-default-features",
        "--features","clusters,partition,levels,models,surfaces","--",file,
        "--out",join(scratch,"pages"),"--pages","all","--leaf","128"],{cwd:root});
}

async function exercise({hardware,real,batching,capture,legacy,layered}){
    const sdk=await import("/sdk.mjs");
    const check=(test,msg)=>{if(!test)throw new Error(msg)};
    const bytes=async path=>{
        const response=await fetch(path);
        if(!response.ok)throw new Error("Missing "+path);
        return new Uint8Array(await response.arrayBuffer());
    };
    const report={},frames={};
    function snapshot(phase,data){
        if(capture)frames[phase]=data.slice(0,5).map(bytes=>bytes.toBase64());
    }
    const canvas=Object.assign(document.createElement("canvas"),{width:384,height:224});
    document.body.appendChild(canvas);
    const e=await sdk.createEngine(canvas,0,{backend:"webgpu"});
    const d=e.device,{gpu}=d;
    const queue=gpu.queue;
    report.adapter=d.name;
    check(hardware?!/swiftshader/i.test(d.name):/swiftshader/i.test(d.name),"Unexpected adapter "+d.name);
    const errors=[];
    gpu.addEventListener("uncapturederror",event=>errors.push(event.error.message));
    const valid=()=>check(!d.error&&!errors.length,d.error?.message||errors[0]);
    const setup=()=>{
        e.quality=2;e.taa=false;e.setRenderScale(100);
        e.setCanopy({motion:0,edge:0});
        e.setGeometryBudget({pages:256,bytes:32<<20,triangles:900000,errorPx:0,uploads:16,transferBytes:1<<20});
        e.setGpuGeometry(true,true);
    };
    async function settle(){
        for(let i=0;i<16;i++){
            e.draw(0);
            await queue.onSubmittedWorkDone();
            valid();
            const g=e.geometryStats();
            if(i>=2&&!g.pending&&!g.requested&&!g.uploads){
                check(!g.faults&&!g.lastError,"Geometry streaming failed");
                return;
            }
        }
        throw new Error("Streaming did not settle");
    }
    async function draw(resolve){
        e.setVisibilityBuffer(resolve);
        // Keep indirect lighting and shadow refresh on identical phases.
        if(batching&&!e.taa)e.api.rewind_effects();
        e.draw(0);
        const v=e.visibilityBufferStats(),g=e.gpuGeometryStats();
        check(g.active&&v.active===resolve,v.reason||g.reason||"Visibility path mismatch");
        if(resolve)check(v.resolveCalls===1&&v.indirectCalls>0,"Missing visibility resolve");
        const encoder=gpu.createCommandEncoder();
        const textures=[d.context.getCurrentTexture(),...[6,7,8,39].map(i=>d.textures[i].tex)];
        if(batching&&resolve)textures.push(d.visibility.ids);
        const copies=textures.map(tex=>{
            check(tex.width%64===0&&tex.width===canvas.width&&tex.height===canvas.height,"Unexpected capture dimensions");
            const stride=tex.width*(tex.format==="rg32uint"?8:4);
            const buffer=gpu.createBuffer({size:stride*tex.height,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
            encoder.copyTextureToBuffer({texture:tex},{buffer,bytesPerRow:stride},[tex.width,tex.height]);
            return buffer;
        });
        queue.submit([encoder.finish()]);
        try {
            const data=await Promise.all(copies.map(async b=>{
                await b.mapAsync(GPUMapMode.READ);
                return new Uint8Array(b.getMappedRange()).slice();
            }));
            valid();
            return {data,calls:g.indirectCalls,candidates:g.candidates,hz:g.depthActive};
        } finally {for(const b of copies)b.destroy();}
    }
    async function compare(name){
        await settle();
        const a=await draw(false),b=await draw(true);
        if(batching){
            // Even the two cutout panels should take the condensed path.
            d.visibility.batching.minimum=1;
            e.setVisibilityBatching(true);
            const packed=await draw(true);
            const v=e.visibilityBufferStats();
            check(v.batching.active&&v.indirectCalls===1,"No compacted surface draw");
            for(let i=0;i<packed.data.length;i++)
                check(packed.data[i].every((x,j)=>x===b.data[i][j]),name+" changed attachment "+i);
            e.setVisibilityBatching(false);
        }
        const mae={};
        for(const [i,key] of ["color","albedo","normal","identity","irradiance"].entries()){
            const x=a.data[i],y=b.data[i];
            let sum=0;
            for(let j=0;j<x.length;j++)sum+=Math.abs(x[j]-y[j]);
            mae[key]=Math.round(10000*sum/x.length)/10000;
            check(mae[key]<(i===3?.18:1.5),name+" "+key+" differs by "+mae[key]+"/255");
        }
        report[name]={mae,calls:b.calls,candidates:b.candidates,hz:b.hz};
        e.setVisibilityBuffer(false);
        check(!e.visibilityBufferStats().workspaceBytes,"Visibility workspace leaked");
        return b.data;
    }

    // Read mips through textureLoad so production surface arrays never
    // need readback usage. Linear data and transparency are independent.
    async function probe(slot,layer){
        const {tex,view}=d.textures[slot],levels=tex.mipLevelCount;
        const module=gpu.createShaderModule({code:
            "@group(0) @binding(0) var t:texture_2d_array<f32>;"+
            "@group(0) @binding(1) var<storage,read_write> outp:array<vec4f>;"+
            "@compute @workgroup_size(1) fn sampleMip(@builtin(global_invocation_id) id:vec3u){"+
            "outp[id.x]=textureLoad(t,vec2i(0),"+layer+",i32(id.x));}"});
        const pipe=await gpu.createComputePipelineAsync({layout:"auto",compute:{module,entryPoint:"sampleMip"}});
        const size=levels*16;
        const output=gpu.createBuffer({size,usage:GPUBufferUsage.STORAGE|GPUBufferUsage.COPY_SRC});
        const read=gpu.createBuffer({size,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
        try {
            const group=gpu.createBindGroup({layout:pipe.getBindGroupLayout(0),entries:[
                {binding:0,resource:view},{binding:1,resource:{buffer:output}}]});
            const encoder=gpu.createCommandEncoder(),pass=encoder.beginComputePass();
            pass.setPipeline(pipe);pass.setBindGroup(0,group);pass.dispatchWorkgroups(levels);pass.end();
            encoder.copyBufferToBuffer(output,0,read,0,size);queue.submit([encoder.finish()]);
            await read.mapAsync(GPUMapMode.READ);
            return Array.from(new Float32Array(read.getMappedRange()),x=>Math.round(x*255));
        } finally {output.destroy();read.destroy();}
    }
    try {
        e.loadLevel(await bytes("/test.scw"));
        setup();
        await e.mountGeometry(0,await bytes("/slot.scmesh"));
        const maps=new Map();
        async function image(name,pixel,w=8,h=8){
            // Canvas export can perturb low RGB bits on partially transparent texels.
            const rgba=new Uint8Array(4*w*h);
            for(let i=0;i<w*h;i++)rgba.set(pixel(i%w,Math.floor(i/w)),i*4);
            const encoded=await window.fixturePng(name,w,h,Array.from(rgba));
            maps.set(name,new Blob([new Uint8Array(encoded)],{type:"image/png"}));
        }
        await image("a",()=>[196,128,64,220]);
        await image("b",x=>[x%2?70:186,128,67,76]);
        await image("c",x=>[16,112,192,x>=2&&x<=3?0:255]);
        await image("mask",x=>[16,112,x%2?0:192,128]);
        await image("normal",x=>[x===4?238:128,128,51,255],5,3);
        await image("ink",()=>[190,235,255,255]);
        await image("atlas",()=>[48,96,32,144]);
        await image("sky",()=>[90,128,141,255]);
        await image("weight",()=>[255,0,0,0]);
        const pack={version:1,
            layers:[{a:"a",b:"b",c:"c"},{a:"a",b:"b",c:"mask",transmission:[2,2],
                coverage:{"8x8":[1,.5,1.5,1]}},{a:"a",b:"b",c:"mask"},{a:"a",b:"b",c:"mask"}],
            materials:[[1,1,1,0,1,.8,.65,0,1|128|512,.5,1,1]],
            instances:[{id:41,rect:[.5,.5,0,0],map:0,refs:[0]}],
            decals:[[0,0,1,0,2,0,0,2.7,0,2,0,0,.15,.6,1,0,.1,.4,1.3,-1,4,1,0,0]],
            images:["ink"],lightmaps:["atlas"],auxiliary:["sky","weight"],groundScales:[1,2,3,4],
            environment:{spin:.3,strength:1,saturation:1,solarY:.55,sh:Array.from({length:9},()=>[.1,.12,.15])}};
        const read=name=>maps.get(name);
        await e.mountSurfaces(pack,read);
        const before=d.textures[38].tex;
        const bad=structuredClone(pack);
        bad.layers[2].b="normal";
        let rejected=false;
        try {await e.mountSurfaces(bad,read);}catch(err){rejected=/Mismatched/.test(err.message);}
        check(rejected&&d.textures[38].tex===before&&!e.loadingSurfaces,"Mount did not roll back");
        const mask=await probe(35,1),other=await probe(35,2),normal=await probe(34,0);
        const expected=[128,64,192,128];
        for(let k=0;k<4;k++){
            check(Math.abs(mask[k*4+3]-expected[k])<=2,"Coverage drift "+mask);
            check(Math.abs(mask[k*4+2]-(k?128:255))<=2,"Incorrect transmission "+mask);
            check(Math.abs(other[k*4+3]-128)<=1,"Layer cross-talk "+other);
        }
        check(normal[6]>normal[2]+30&&Math.abs(normal[7]-normal[3])<=1,"Normal mip variance or metal lost "+normal);
        const data=await compare("panels");
        let decal=0,baked=0,plant=0,open=0;
        const [,base,,ids,light]=data;
        for(let i=0;i<ids.length;i+=4){
            const id=ids[i]+256*ids[i+1];
            if(id===41&&ids[i+2]>12&&base[i+2]>base[i])decal++;
            if(id===41&&Math.abs(light[i]-48)<=2&&Math.abs(light[i+1]-96)<=2&&
                Math.abs(light[i+2]-32)<=2&&Math.abs(light[i+3]-72)<=2)baked++;
            if(id===42&&ids[i+3]===1&&light[i]>0&&light[i+3]===0)plant++;
            if(id===43&&Math.abs((i/4)%384-118)<38&&Math.abs(Math.floor(i/1536)-112)<46)open++;
        }
        report.pixels={decal,baked,plant,open};
        check(decal>500&&baked>3000&&plant>3000&&open>500,"Missing surface feature "+JSON.stringify(report.pixels));

        // The blue emission map must leave both red panels red in the
        // albedo attachment. One has a lightmap and one is a free actor.
        const signs=structuredClone(pack);
        signs.materials[0][7]=2;
        signs.materials[0][8]=1;
        signs.instances[0].refs=[];
        e.setCanopy({motion:0,edge:0,transmission:0});
        if(capture){
            const control=structuredClone(signs);
            control.materials[0][7]=0;
            await e.mountSurfaces(control,read);
            snapshot("noEmission",await compare("noEmission"));
        }
        if(layered&&!legacy){
            const panels=structuredClone(signs);
            panels.materials[0][7]=0;
            panels.instances[0].refs=[0];
            panels.decals[0][22]=.75;
            panels.decals[0][23]=1;
            await e.mountSurfaces(panels,read);
            await settle();
            const control=(await draw(false)).data;
            panels.surfaceLayers=[{coat:.79,coatRoughness:.2,anisotropy:-.7,direction:.125,
                detail:2,repeat:[3.75,2],detailStrength:.38,coverage:.29,contrast:.7,
                baseHeight:.24,wetness:.38}];
            const invalid=structuredClone(panels);
            invalid.surfaceLayers[0].detail=4;
            const mounted=d.textures[38].tex;
            let reads=0,rejected=false;
            try{await e.mountSurfaces(invalid,name=>{reads++;return read(name)});}
            catch(err){rejected=/Invalid surface table/.test(err.message);}
            check(rejected&&!reads&&d.textures[38].tex===mounted,"Invalid layer was not rejected atomically");
            await e.mountSurfaces(panels,read);
            await settle();
            report.layers={};
            for(const resolve of [false,true]){
                const [,base,normals,ids,extra]=(await draw(resolve)).data;
                let optical=0,atlas=0,painted=0,perturbed=0,wet=0;
                for(let i=0;i<ids.length;i+=4){
                    const id=ids[i]+256*ids[i+1];
                    if(id===41){
                        if(extra[i+3]>=2)atlas++;
                        if(ids[i+2]>12&&base[i+2]>base[i])painted++;
                    }
                    if(id!==42)continue;
                    const code=extra[i]|(extra[i+1]<<8)|(extra[i+2]<<16);
                    if(extra[i+3]===1&&(code&31)&&((code>>10)&31)&&((code>>15)&3))optical++;
                    if(Math.abs(normals[i]-control[2][i])+Math.abs(normals[i+1]-control[2][i+1])>2)perturbed++;
                    if(base[i]+4<control[1][i])wet++;
                }
                check(optical>3000&&atlas>3000&&painted>500&&perturbed>1000&&wet>1000,
                    "Missing layers, detail, decal or baked lighting "+[optical,atlas,painted,perturbed,wet]);
                report.layers[resolve?"visibility":"raster"]={optical,atlas,painted,perturbed,wet};
            }
            e.setVisibilityBuffer(false);
        }
        await e.mountSurfaces(signs,read);
        function checkSigns(data,moving){
            const [,base,,ids,light]=data;
            let baked=0,free=0;
            for(let i=0;i<ids.length;i+=4){
                if(ids[i+2]<10)continue;
                const id=ids[i]+256*ids[i+1];
                if(id!==41&&id!==42)continue;
                check(base[i]>base[i+2]+80,"Emission changed base colour on panel "+id);
                const code=ids[i+3];
                if(id===41){
                    check(code>=195&&code<=254&&light[i+3]>0,"Lost baked emission or irradiance");
                    baked++;
                }else{
                    check(moving?code>=3&&code<=194:code===0,"Unexpected motion code "+code);
                    check(light[i+2]===255&&light[i]<50&&light[i+1]>30&&light[i+3]===0,
                          "Lost emission hue on unbaked actor");
                    free++;
                }
            }
            check(baked>3000&&free>3000,"Missing luminous panels");
            return {baked,free};
        }
        function inspect(phase,data){
            snapshot(phase,data);
            // Only the pre-fix SDK may lack the new emission encoding.
            if(!legacy)report[phase+"Emitters"]=checkSigns(data,phase==="moving");
        }
        inspect("stationary",await compare("emitters"));
        e.taa=true;
        await draw(false);
        await draw(false);
        const actor=e.actors[1];
        actor[3]+=.12;
        e.buffer().set(actor);
        check(e.api.set_actor(1),"Failed to update emissive actor");
        inspect("moving",(await draw(false)).data);
        check(e.lightingStats().motion.moving===1,"Emission displaced the motion transform");
        if(capture)report.motion=e.lightingStats().motion;
        inspect("stopped",(await draw(false)).data);
        e.taa=false;

        const odd={version:1,materials:[[1,1,1,0,1,1,1,0,0,0,1,1]],layers:[{a:"a",b:"normal",c:"c"}]};
        await e.mountSurfaces(odd,read);
        check(d.textures[38].tex!==before,"Table did not swap");
        const tail=await probe(34,0);
        check(tail.length===12&&tail[8]>142&&tail[10]>80,"Odd last column lost: "+tail);

        if(real){
            const read=name=>bytes("/work/cove/"+name);
            e.loadLevel(await read("cooked/stage.scw"));
            setup();
            const pack=await (await fetch("/work/cove/cooked/pack.json")).json();
            await e.mountSurfaces(pack,path=>read(path.replace(/^materials\//,"materials/compact/")));
            for(const slot of [9,12,15,24])await e.mountDetailGeometry(slot,await read("cooked/geometry/"+slot+".scmesh"));
            e.mountInstances(new Float32Array((await read("cooked/field.bin")).buffer));
            e.camera=[145,15,65,0,-.2495869254,48];
            await compare("cove");
            check(report.cove.hz&&report.cove.candidates>=10,"Expected the detailed rock view");
        }
        valid();
        return {report,frames,format:d.format,width:canvas.width,height:canvas.height};
    }finally{e.dispose();}
}

try {
    buildFixture();
    if(!provided)execFileSync(PYTHON||"python3",["build.py","--modules",
        (options.layers?"material_layers,":"")+"levels,canopy,instancing,shadow_pages,upscale,indirect,reflections,"+(batching?"visibility_batching":"visibility_buffer"),
        "--compact","--sdk-only","--sdk",sdkPath],{cwd:root});
    const args=["--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-gpu",
        "--use-angle=vulkan","--enable-features=Vulkan"];
    if(!hardware)args.push("--enable-unsafe-swiftshader","--use-vulkan=swiftshader","--use-webgpu-adapter=swiftshader");
    const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,args});
    async function run(sdk,legacy){
        const page=await browser.newPage();
        const serve={
            "/sdk.mjs":sdk,
            "/test.scw":join(scratch,"test.scw"),
            "/slot.scmesh":join(scratch,"pages","slot-000.scmesh")
        };
        const inputs={level:hash(readFileSync(serve["/test.scw"])),
            mesh:hash(readFileSync(serve["/slot.scmesh"])),textures:{}};
        await page.exposeFunction("fixturePng",(name,w,h,bytes)=>{
            const data=png(Buffer.from(bytes),w,h);
            inputs.textures[name]=hash(data);
            return Array.from(data);
        });
        await page.route("http://127.0.0.1/**",r=>{
            const {pathname}=new URL(r.request().url());
            if(pathname==="/")return r.fulfill({contentType:"text/html",body:"<html/>"});
            if(work&&/^\/work\/cove\/(?:materials\/compact|bake|cooked(?:\/geometry)?)\/[\w.-]+$/.test(pathname)){
                return r.fulfill({path:join(work,pathname.slice(6))});
            }
            if(!Object.hasOwn(serve,pathname))return r.abort();
            return r.fulfill({path:serve[pathname],contentType:pathname.endsWith(".mjs")?
                "text/javascript":"application/octet-stream"});
        });
        await page.goto("http://127.0.0.1/");
        const result=await page.evaluate(exercise,{hardware,real:!!work&&!legacy,batching,capture:!!panels,legacy,layered:!!options.layers});
        if(panels)saveCapture(join(panels,legacy?"before":"after"),result,inputs,sdk);
        await page.close();
        return result.report;
    }
    try{
        if(baseline)await run(baseline,true);
        console.log(JSON.stringify(await run(sdkPath,false),null,2));
    }finally{await browser.close();}
}finally{rmSync(scratch,{recursive:true,force:true});}
