// Compare production WebGPU SSR against an independent reflected ray intersection
// with narrow lamps on a known plane. No external level or assets required.
//   node tests/hierarchical_reflections.mjs [--hardware] [--timings] [--save=folder] [path/to/reflections.mjs]
import {execFileSync} from "node:child_process";
import {mkdirSync,mkdtempSync,rmSync,readFileSync,writeFileSync} from "node:fs";
import {tmpdir} from "node:os";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";

const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const hardware=process.argv.includes("--hardware");
const timings=process.argv.includes("--timings");
const save=process.argv.find(arg=>arg.startsWith("--save="))?.slice(7);
const supplied=process.argv.slice(2).find(arg=>!arg.startsWith("--"));
const root=fileURLToPath(new URL("../",import.meta.url));

async function tracingTest({hardware,timings,save}){
    const {createEngine,WGSL}=await import("/sdk.mjs");
    const check=(ok,message)=>{if(!ok)throw new Error(message)};
    const width=768,height=432;
    const canvas=()=>Object.assign(document.createElement("canvas"),{width,height});
    const fallback=await createEngine(canvas(),0,{backend:"webgl2"});
    try{
        fallback.setHierarchicalReflections(true);
        fallback.draw(0);
        const s=fallback.hierarchicalReflectionStats();
        check(!s.supported&&!s.enabled&&!s.allocatedBytes,"WebGL must retain classic reflections");
    }finally{fallback.dispose()}
    const e=await createEngine(canvas(),0,{backend:"webgpu"});
    const h=e.device,gpu=h.gpu,pipe=h.reflectionDepth,errors=[];
    const stats=()=>e.hierarchicalReflectionStats();
    const images={},report={device:h.name,images,comparisons:[]};
    try{
        check(!hardware||!(/swiftshader|llvmpipe/i.test(h.name)||gpu.adapterInfo?.isFallbackAdapter),
            "Requested hardware, got "+h.name);
        gpu.addEventListener("uncapturederror",event=>errors.push(event.error.message));
        const healthy=()=>check(!errors.length&&!h.error,h.error?.message||errors[0]||"GPU error");
        check(stats().supported&&!stats().workspaceBytes&&!stats().enabled,"Expected opt-in hierarchy");
        e.quality=2;e.taa=false;e.setRenderScale?.(100);
        e.setRadiance?.(false);
        Object.assign(e.settings,{4:0,6:0,7:0,11:0,17:0,18:0,37:0,38:0});
        e.updateSettings();

        // Test-only shader calls the same production tracer on this frame's
        // buffers. The oracle instead intersects a world plane at z = -24
        // and asks if an emissive front face is visible at that projection.
        const diagnostics=WGSL.frame+"\n"+WGSL.lighting+`
fn isLamp(uv: vec2f) -> bool {
    if any(uv<vec2f(0)) || any(uv>=vec2f(1)) {return false;}
    let c = textureLoad(source,screenPixel(uv),0).rgb;
    return c.r>1.0 && c.r>5.0*c.b;
}
@fragment fn classify(s: Screen) -> @location(0) vec4f {
    let pixel = vec2i(s.pos.xy);
    let z = textureLoad(depthTex,pixel,0);
    let m = textureLoad(normalTex,pixel,0);
    let n = unpackNormal(m.xy);
    let point = reconstruct(s.uv,z);
    let view = safeUnit(g.eye.xyz-point);
    if z>=0.9999999 || m.a<0.92 || dot(n,view)<0.025 || distance(g.eye.xyz,point)>=70.0 {
        return vec4f(-1);
    }
    let ray = reflect(-view,n);
    let t = (-24.0-point.z)/min(ray.z,-1.e-6);
    let exact = g.clip*vec4f(point+t*ray,1);
    let uv = 0.5+vec2f(0.5,-0.5)*exact.xy/max(exact.w,1.e-6);
    let expect = ray.z<0.0 && t>0.0 && t<31.0 && isLamp(uv);
    let hit = traceReflection(s,z,ray,m.b);
    let accepted = hit.confidence>0.05;
    let lamp = accepted && isLamp(hit.uv);
    return vec4f(f32(expect),f32(lamp),hit.confidence,hit.travel);
}
`;
        const module=gpu.createShaderModule({label:"analytic reflection oracle",code:diagnostics});
        const info=await module.getCompilationInfo();
        check(!info.messages.some(m=>m.type==="error"),info.messages.map(m=>m.message).join("\n"));
        const classifier=await gpu.createRenderPipelineAsync({layout:"auto",vertex:{module,entryPoint:"fullScreen"},
            fragment:{module,entryPoint:"classify",targets:[{format:"rgba16float"}]}});
        function populate(axis=0,count=12,block=false,thickness=.078){
            e.actors=[];
            function box(position,size,color,metal,glow){
                const row=e.createActor(0,position);
                row.splice(9,10,...size,...color,metal ? .048 : .68,metal,glow,-1);
                row[19]=row[23]=row[25]=0;
                e.addActor(row);
            }
            e.camera=[0,27.5,0,0,0,60];
            // axis=0 reflects vertically. The two upright mirrors trace
            // opposite horizontal directions. The lamps project to 1–2 px.
            const mirror=[.92,.93,.95],lamp=[1,.085,.025];
            if(axis)box([axis*2.6,27.5,-15],[.2,36,29],mirror,1,0);
            else box([0,24.9,-15],[45,.2,29],mirror,1,0);
            for(let i=0;i<count;i++){
                const y=3.12+i*.472;
                if(axis)box([-axis*(y-2.5),27.5,-24.015],[thickness,18,.03],lamp,0,6);
                else box([0,25+y,-24.015],[29,thickness,.03],lamp,0,6);
            }
            if(block)box([0,28.6,-2.8],[.9,1.9,.05],[0,0,1],0,6);
            e.updateActors();
        }
        const readback=async(texture)=>{
            const {width:w,height:y}=texture;
            const stride=Math.ceil(w/32)*256;
            const buffer=gpu.createBuffer({size:stride*y,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
            try{
                const encoder=gpu.createCommandEncoder();
                encoder.copyTextureToBuffer({texture},{buffer,bytesPerRow:stride},[w,y]);
                gpu.queue.submit([encoder.finish()]);
                await buffer.mapAsync(GPUMapMode.READ);
                healthy();
                const data=new Float16Array(buffer.getMappedRange());
                const image=new Float16Array(w*y*4);
                for(let row=0;row<y;row++)image.set(data.subarray(row*stride/2,row*stride/2+w*4),row*w*4);
                return image;
            }finally{buffer.destroy()}
        };
        function snapshot(name,raw,w,y){
            if(!save)return;
            const canvas=Object.assign(document.createElement("canvas"),{width:w,height:y});
            const ctx=canvas.getContext("2d"),image=ctx.createImageData(w,y);
            for(let i=0;i<raw.length;i+=4){
                for(let c=0;c<3;c++)image.data[i+c]=255*(raw[i+c]/(.65+raw[i+c]))**.45;
                image.data[i+3]=255;
            }
            ctx.putImageData(image,0,0);
            images[name]=canvas.toDataURL();
        }
        // Isolate the two compute dispatches and the normal full-screen
        // lighting resolve. Neither readback nor JS submission is inside
        // the GPU timestamp pairs. Run the same view in both modes.
        async function measure(){
            if(!gpu.features.has("timestamp-query"))return null;
            const count=21,table=pipe.table;
            const stride=table?4:2;
            const bytes=count*stride*8;
            const querySet=gpu.createQuerySet({type:"timestamp",count:count*stride});
            const resolve=gpu.createBuffer({size:bytes,usage:GPUBufferUsage.QUERY_RESOLVE|GPUBufferUsage.COPY_SRC});
            const read=gpu.createBuffer({size:bytes,usage:GPUBufferUsage.MAP_READ|GPUBufferUsage.COPY_DST});
            const output=gpu.createTexture({size:[width,height],format:"rgba16float",usage:GPUTextureUsage.RENDER_ATTACHMENT});
            const stamp=i=>({querySet,beginningOfPassWriteIndex:i,endOfPassWriteIndex:i+1});
            try{
                const view=output.createView();
                const encoder=gpu.createCommandEncoder();
                for(let i=0;i<count;i++){
                    if(table){
                        const pass=encoder.beginComputePass({timestampWrites:stamp(i*stride)});
                        pass.setPipeline(pipe.fine);pass.setBindGroup(0,table.fine);
                        pass.dispatchWorkgroups(table.tilesX*4,table.tilesY*4);
                        pass.setPipeline(pipe.coarse);pass.setBindGroup(0,table.coarse);
                        pass.dispatchWorkgroups(table.tilesX,table.tilesY);
                        pass.end();
                    }
                    const pass=encoder.beginRenderPass({colorAttachments:[{view,loadOp:"clear",storeOp:"store"}],
                        timestampWrites:stamp(i*stride+stride-2)});
                    pass.setPipeline(h.pipelines.resolve);
                    pass.setBindGroup(0,h.group("resolve"));pass.draw(3);pass.end();
                }
                encoder.resolveQuerySet(querySet,0,count*stride,resolve,0);
                encoder.copyBufferToBuffer(resolve,0,read,0,bytes);
                gpu.queue.submit([encoder.finish()]);
                await read.mapAsync(GPUMapMode.READ);
                healthy();
                const values=new BigUint64Array(read.getMappedRange());
                const median=(start,end)=>Array.from({length:count},(_,i)=>
                    Number(values[i*stride+end]-values[i*stride+start])/1e6).sort((a,b)=>a-b)[count>>1];
                return {buildMs:table?median(0,1):0,resolveMs:median(stride-2,stride-1),totalMs:median(0,stride-1)};
            }finally{output.destroy();read.destroy();resolve.destroy();querySet.destroy()}
        }
        // The game normally rounds camera dimensions to even pixels.
        // Exercise the production hierarchy separately on true odd extents
        // and compare every entry, including padding, with CPU reductions.
        async function checkPyramid(){
            const module=gpu.createShaderModule({code:`
                @vertex fn seed(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
                    return vec4f(vec2f(f32((i<<1u)&2u),f32(i&2u))*2.0-1.0,0.0,1.0);
                }
                @fragment fn pattern(@builtin(position) p: vec4f) -> @builtin(frag_depth) f32 {
                    let i=vec2u(p.xy);
                    return f32((i.x*47u+i.y*149u+31u)%1024u)/1024.0;
                }`});
            const seed=await gpu.createRenderPipelineAsync({layout:"auto",vertex:{module,entryPoint:"seed"},
                fragment:{module,entryPoint:"pattern",targets:[]},
                depthStencil:{format:"depth32float",depthWriteEnabled:true,depthCompare:"always"}});
            const host={gpu,bindings:{},textures:[]},test=new pipe.constructor(host);
            test.fine=pipe.fine;test.coarse=pipe.coarse;
            test.setEnabled(true);
            let checked=0;
            try{
                for(const [w,y] of [[1,1],[9,17],[73,55],[127,129],[1025,577]]){
                    const depth=gpu.createTexture({size:[w,y],format:"depth32float",
                        usage:GPUTextureUsage.RENDER_ATTACHMENT|GPUTextureUsage.TEXTURE_BINDING});
                    const item=host.textures[9]={tex:depth,view:depth.createView()};
                    const encoder=host.encoder=gpu.createCommandEncoder();
                    const pass=encoder.beginRenderPass({colorAttachments:[],depthStencilAttachment:{
                        view:item.view,depthLoadOp:"clear",depthClearValue:1,depthStoreOp:"store"}});
                    pass.setPipeline(seed);pass.draw(3);pass.end();
                    test.mode(3,0);
                    test.encode();
                    const {size,buffer,tilesX,tilesY}=test.table;
                    const pitch=tilesX*64,rows=tilesY*64;
                    const read=gpu.createBuffer({size,usage:GPUBufferUsage.MAP_READ|GPUBufferUsage.COPY_DST});
                    try{
                        encoder.copyBufferToBuffer(buffer,0,read,0,size);
                        gpu.queue.submit([encoder.finish()]);
                        await read.mapAsync(GPUMapMode.READ);
                        healthy();
                        const values=new Float32Array(read.getMappedRange());
                        let cells=new Float32Array(pitch*rows).fill(1),pos=0;
                        for(let row=0;row<y;row++)for(let col=0;col<w;col++)
                            cells[row*pitch+col]=((col*47+row*149+31)%1024)/1024;
                        for(let level=1;level<=6;level++){
                            const step=pitch>>(level-1),next=new Float32Array(cells.length/4);
                            for(let i=0;i<next.length;i++){
                                const j=((i*2)%step)+Math.floor(i*2/step)*2*step;
                                const d=Math.min(cells[j],cells[j+1],cells[j+step],cells[j+step+1]);
                                if(values[pos++]!==d)throw Error("Wrong minimum in level "+level+" at "+i+" for "+w+"x"+y);
                                next[i]=d;
                            }
                            cells=next;
                        }
                        check(pos*4===size&&pitch%64===0&&rows%64===0,"Incorrect hierarchy stride");
                        checked+=pos;
                    }finally{depth.destroy();read.destroy()}
                }
            }finally{test.dispose()}
            return checked;
        }
        const capture=async (label,enabled)=>{
            e.setHierarchicalReflections(enabled);
            e.draw(0);
            const {width:w,height:y}=h.textures[19].tex;
            const status=stats();
            check(status.active===enabled&&(!enabled||(status.width===w&&status.height===y&&status.levels===6)),
                label+" hierarchy state "+JSON.stringify(status));
            const test=gpu.createTexture({size:[w,y],format:"rgba16float",
                usage:GPUTextureUsage.RENDER_ATTACHMENT|GPUTextureUsage.COPY_SRC});
            try{
                const group=gpu.createBindGroup({layout:classifier.getBindGroupLayout(0),entries:[
                    {binding:0,resource:{buffer:h.globals}},
                    {binding:2,resource:h.textures[7].view},
                    {binding:4,resource:h.textures[9].view},
                    {binding:13,resource:h.textures[11].view},
                    {binding:102,resource:{buffer:pipe.table?.buffer??pipe.fallback}}
                ]});
                const encoder=gpu.createCommandEncoder();
                const pass=encoder.beginRenderPass({colorAttachments:[{view:test.createView(),loadOp:"clear",storeOp:"store"}]});
                pass.setPipeline(classifier);pass.setBindGroup(0,group);pass.draw(3);pass.end();
                gpu.queue.submit([encoder.finish()]);
                const [hits,image]=await Promise.all([readback(test),readback(h.textures[19].tex)]);
                let rays=0,accepted=0,expected=0,recovered=0,errors=0,red=0,blue=0;
                for(let i=0;i<hits.length;i+=4){
                    for(let k=i;k<i+4;k++)if(!Number.isFinite(hits[k])||!Number.isFinite(image[k]))
                        throw Error(label+" non-finite ray or resolved lighting");
                    if(hits[i]<0)continue;
                    rays++;
                    const truth=hits[i]>.5,found=hits[i+1]>.5,ok=hits[i+2]>.05;
                    accepted+=ok;
                    expected+=truth;
                    recovered+=truth&&found;
                    errors+=!truth&&found;
                    if(truth)red+=image[i];
                    if(image[i+2]>1&&image[i+2]>image[i]*4)blue++;
                }
                check(rays>1000&&accepted<=rays,label+" missing glossy surface");
                snapshot(label+(enabled?"-hierarchical":"-classic"),image,w,y);
                const cost=timings&&label==="floor"?await measure():undefined;
                return {rays,accepted,rejected:rays-accepted,expected,recovered,errors,blue,red:red/Math.max(1,expected),cost};
            }finally{test.destroy()}
        };
        const compare=async(label)=>{
            const a=await capture(label,false);
            const b=await capture(label,true);
            const summary=label+" "+JSON.stringify({a,b});
            check(a.rays===b.rays&&a.expected===b.expected,"Comparison scene changed "+summary);
            if(label==="bare"){
                check(!a.accepted&&!b.accepted,"Self-hit on a bare mirror "+summary);
            }else{
                // With depth24plus a sample on a pixel edge can move one
                // of fifteen narrow rows to the adjacent row on some GPUs.
                check(b.expected>1000&&b.recovered>=.90*b.expected,"Lost reflected strips "+summary);
                check(b.errors<.09*b.expected&&b.red>3.5,"Excess stray or dim reflections "+summary);
                check(!b.blue,"Reflected an occluder behind the mirror "+summary);
                if(label!=="broad"){
                    check(b.recovered>a.recovered*3&&b.red>a.red*3,"Expected better narrow-strip recovery "+summary);
                }
            }
            report.comparisons.push({label,classic:a,hierarchical:b});
            return [a,b];
        };
        populate();await compare("floor");
        populate(1);await compare("right");
        populate(-1);await compare("left");
        populate(0,12,true);await compare("obstacle");
        populate();
        e.camera[0]=1.8;e.camera[3]=.16;e.camera[4]=-.12;
        await compare("diagonal");
        e.quality=3;
        e.camera[0]=-1.45;e.camera[3]=-.2;e.camera[4]=.017;
        await compare("reverse");
        populate(0,9,false,.24);await compare("broad");
        populate(0,0);await compare("bare");
        report.pyramidChecks=await checkPyramid();
        populate();
        const sizes=report.sizes=[];
        for(const [w,y,factor] of [[513,289,devicePixelRatio],[711,401,.67],[127,71,1]]){
            e.canvas.width=w;e.canvas.height=y;e.resolution=factor;
            e.draw(0);
            await gpu.queue.onSubmittedWorkDone();
            healthy();
            const t=stats();
            const expectW=Math.ceil(h.textures[9].tex.width/64)*64;
            const expectH=Math.ceil(h.textures[9].tex.height/64)*64;
            check(t.width===h.textures[9].tex.width&&t.height===h.textures[9].tex.height&&
                t.workspaceBytes===expectW*expectH/4096*5460,"Incorrect storage on resize");
            sizes.push([w,y,factor,t.width,t.height,t.workspaceBytes]);
        }
        for(const [quality,debug] of [[0,0],[1,0],[2,1],[3,6]]){
            e.quality=quality;e.debug=debug;
            const before=stats().frames;
            e.draw(0);
            check(!stats().active&&!stats().workspaceBytes&&stats().frames===before,
                "Low quality or debug mode rebuilt a hierarchy");
        }
        e.quality=2;e.debug=0;
        e.draw(0);check(stats().active,"Failed to restart after diagnostic mode");
        e.setHierarchicalReflections(false);
        e.draw(0);check(!stats().active&&!stats().workspaceBytes,"Disable retained hierarchy");
        await gpu.queue.onSubmittedWorkDone();
        healthy();
        return report;
    }finally{e.dispose()}
}
async function main(dir){
    const file=supplied?resolve(supplied):join(dir,"reflection.mjs");
    if(!supplied)execFileSync(PYTHON||"python3",["build.py","--modules",timings?"hierarchical_reflections,profiling":"hierarchical_reflections",
        "--sdk-only","--compact","--sdk",file],{cwd:root,stdio:"inherit"});
    const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
        args:["--enable-gpu","--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-features=Vulkan",
            ...(hardware?["--use-angle=vulkan","--use-vulkan=native"]:
                ["--use-angle=swiftshader","--use-vulkan=swiftshader","--enable-unsafe-swiftshader"])]});
    try{
        const page=await browser.newPage({deviceScaleFactor:1.75});
        await page.route("http://127.0.0.1/**",route=>{
            const path=new URL(route.request().url()).pathname;
            if(path==="/")return route.fulfill({contentType:"text/html",body:"<html/>"});
            if(path==="/sdk.mjs")return route.fulfill({contentType:"text/javascript",body:readFileSync(file,"utf8")+"\nexport {WGSL};"});
            return route.abort();
        });
        await page.goto("http://127.0.0.1/");
        const result=await page.evaluate(tracingTest,{hardware,timings,save:!!save});
        if(save)mkdirSync(save,{recursive:true});
        if(save)for(const [key,value] of Object.entries(result.images)){
            writeFileSync(join(save,key+".png"),Buffer.from(value.split(",")[1],"base64"));
        }
        delete result.images;
        console.log(JSON.stringify(result));
    }finally{await browser.close()}
}
const directory=mkdtempSync(join(tmpdir(),"schwartz-reflections-"));
try{await main(directory)}finally{rmSync(directory,{recursive:true,force:true})}
