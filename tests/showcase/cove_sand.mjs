#!/usr/bin/env node
// Run against an actual --sand --webgpu Cove build. Compare both conservative
// coverage under pressure and the final cut with the same profile's resident
// geometry. Compact uses medium detail as the reference. Full uses near.
import assert from "node:assert/strict";
import {createReadStream,readFileSync,statSync,writeFileSync,mkdirSync} from "node:fs";
import {createServer} from "node:http";
import {join,resolve} from "node:path";
import {pathToFileURL} from "node:url";
import {parseArgs} from "node:util";
import {crc32,deflateSync} from "node:zlib";

const {values:arg}=parseArgs({options:{
    site:{type:"string",default:"dist/site/scenes/smugglers-cove"},
    out:{type:"string"},save:{type:"string"},hardware:{type:"boolean"},
    width:{type:"string"},backend:{type:"string",default:"webgpu"},
    profile:{type:"string",default:"full"}
}});
assert.ok(["webgl2","webgpu"].includes(arg.backend));
assert.ok(["compact","full"].includes(arg.profile));
const width=Number(arg.width||(arg.hardware?864:384)),height=Math.round(width*9/16);
assert.ok(Number.isInteger(width)&&width>=320&&width<=1920);
const site=resolve(arg.site),html=readFileSync(join(site,"index.html"),"utf8");
const {network}=JSON.parse(html.match(/<script id="stage" type="application\/json">(.*?)<\/script>/s)[1]);
const {models}=network.geometry;
const index=new Map(),reports={};
for(const model of models){
    const {slot,parts}=model;
    parts.forEach(([hash],page)=>index.set(hash,{slot,page}));
    reports[slot]={root:parts[0][1],parts:parts.length,total:parts.reduce((n,p)=>n+p[1],0)};
}
assert.equal(models.length,6);
for(const slot of [44,46]){
    assert.equal(reports[slot].parts,3);
    assert.ok(reports[slot].root<350*1024);
}

let requests=[];
const server=createServer((req,res)=>{
    const path=req.url.split("?")[0];
    if(path==="/")return res.writeHead(200,{"Content-Type":"text/html; charset=utf-8"}).end(html);
    if(path==="/read.mjs")return res.writeHead(200,{"Content-Type":"text/javascript"})
        .end(readFileSync(new URL("../webgpu_web.mjs",import.meta.url)));
    const hash=/^\/chunks\/([a-f0-9]{64})\.bin$/.exec(path)?.[1];
    if(!hash)return res.writeHead(404).end();
    const file=join(site,"chunks",hash+".bin"),size=statSync(file).size;
    if(index.has(hash))requests.push({...index.get(hash),size});
    res.writeHead(200,{"Content-Type":"application/octet-stream","Content-Length":size,"Cache-Control":"no-store"});
    createReadStream(file).pipe(res);
});

// Real placements in the standard scene. A low view reveals discontinuities
// along the beach. The authored sixth shot tests the actual tour camera.
const views=[
    {name:"lagoon",eye:[-246,7,-273],target:[-246,2,-263],fov:51},
    {name:"sunlit",eye:[-260,8,-240],target:[-263,2,-251],fov:46},
    {name:"channel",eye:[147,5,-99],target:[144,1.3,-104],fov:54},
    {name:"bay",eye:[150,6,-85],target:[152,1.7,-95],fov:53},
    {name:"tour",time:21}
];
// Save the exact readback being compared. A second round trip through a
// browser's 2D canvas export can perturb low RGB bits on some devices.
function png(bytes){
    function chunk(tag,data=Buffer.alloc(0)){
        const out=Buffer.alloc(12+data.length);
        out.writeUInt32BE(data.length,0);
        out.write(tag,4,4,"ascii");
        data.copy(out,8);
        out.writeUInt32BE(crc32(out.subarray(4,-4)),out.length-4);
        return out;
    }
    const header=Buffer.alloc(13);
    header.writeUInt32BE(width,0);
    header.writeUInt32BE(height,4);
    header.set([8,6],8);
    const stride=4*width,rows=Buffer.alloc((stride+1)*height);
    for(let i=0;i<height;i++)bytes.copy(rows,i*(stride+1)+1,i*stride,(i+1)*stride);
    return Buffer.concat([Buffer.from("89504e470d0a1a0a","hex"),chunk("IHDR",header),
        chunk("IDAT",deflateSync(rows)),chunk("IEND")]);
}
async function sample({pose,samples}){
    const {readFrame}=await import("/read.mjs");
    const {e}=film,queue=e.device.gpu?.queue;
    if(pose.eye){
        const {eye,target,fov}=pose;
        const [x,y,z]=target.map((v,i)=>v-eye[i]);
        e.camera=[...eye,Math.atan2(x,-z),Math.atan2(y,Math.hypot(x,z)),fov];
        e.settings[35]=Math.hypot(x,y,z);
        e.settings[36]=0;
        e.updateSettings();
    }else film.seek(pose.time);
    let stable=0;
    for(let i=0;;i++){
        e.draw(0);
        const s=e.geometryStats(),g=e.gpuGeometryStats?.();
        if(e.device.error||s.faults||s.lastError||s.resident>s.budget.pages||s.gpuBytes>s.budget.bytes||
            g?.rejected||i>130)throw Error("Page queue failed "+JSON.stringify([s,g,e.device.error]));
        stable=s.pending||s.requested||s.uploads||s.fallbacks?0:stable+1;
        if(stable>=3)break;
        await queue?.onSubmittedWorkDone();
        await new Promise(resolve=>setTimeout(resolve,9));
    }
    const before=film.geometry.stats().fetched;
    e.api.rewind_effects();
    e.reset=true;
    for(let i=0;i<samples;i++){
        e.draw(0);
        if(i%3===2&&i+1!==samples)await queue?.onSubmittedWorkDone();
    }
    const raw=await readFrame(e),cut=queue?await e.readGpuGeometry():null;
    const traffic=film.geometry.stats();
    if(traffic.failures||traffic.fetched!==before||e.device.error||e.device.gl?.getError())throw Error("Unstable frame");
    let rgba="";
    for(let i=0;i<raw.length;i+=16384)rgba+=String.fromCharCode(...raw.subarray(i,i+16384));
    const {sourceTriangles,triangles,limited,gpuBytes,resident}=e.geometryStats();
    const drawn=cut?.nodes.filter(x=>x.selected);
    // Off-screen or occluded siblings may be absent. Two instances of the
    // same scan can simultaneously select different detail levels.
    const seen=new Map();
    for(const node of drawn||[]){
        if(node.slot!==44&&node.slot!==46)continue;
        const key=node.slot+"/"+node.object;
        const root=node.page===0;
        if(seen.has(key)&&seen.get(key)!==root)throw Error("Mixed root/detail on "+key);
        seen.set(key,root);
    }
    const selected=slot=>drawn?.filter(x=>x.slot===slot).map(x=>x.page);
    return {rgba:btoa(rgba),metrics:{camera:e.camera,sourceTriangles,triangles:cut?.triangles??triangles,
        limited,gpuBytes,resident,sand01:selected(44),sand04:selected(46),fetched:traffic.fetched}};
}
function delta(a,b){
    assert.equal(a.length,b.length);
    let sum=0,large=0,peak=0,changedPixels=0;
    for(let i=0;i<a.length;i+=4){
        let max=0;
        for(let j=0;j<3;j++){
            const d=Math.abs(a[i+j]-b[i+j]);
            sum+=d;max=Math.max(max,d);
        }
        if(max>12)large++;
        if(max)changedPixels++;
        peak=Math.max(peak,max);
    }
    return {mean:+(sum*4/(a.length*3)).toFixed(6),over12:+(large*400/a.length).toFixed(3),peak,changedPixels};
}
const {CHROME_BIN,SCHWARTZ_PLAYWRIGHT}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const browser=await chromium.launch({executablePath:CHROME_BIN,args:[
    "--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-gpu","--use-angle=vulkan",
    "--enable-features=Vulkan",...(arg.hardware?["--use-vulkan=native"]:
        ["--enable-unsafe-swiftshader","--use-vulkan=swiftshader","--use-webgpu-adapter=swiftshader"])]});
const report={width,height,backend:arg.backend,profile:arg.profile,models:reports,results:{}};
const errors=[],reference=new Map();
try{
    if(arg.save)mkdirSync(arg.save,{recursive:true});
    await new Promise(done=>server.listen(0,"127.0.0.1",done));
    for(const mode of ["resident","stream"]){
        requests=[];
        const page=await browser.newPage({viewport:{width,height}});
        page.on("pageerror",err=>errors.push(err.message));
        const url=new URL("http://127.0.0.1:"+server.address().port+"/");
        url.search=new URLSearchParams({capture:"1",backend:arg.backend,quality:arg.profile,
            geometry:mode,raster:"gpu",demand:"cpu"});
        await page.goto(url.href,{waitUntil:"domcontentloaded"});
        await page.waitForFunction(()=>window.film||document.querySelector("#progress").hidden,null,{timeout:120000});
        const setup=await page.evaluate(({width,height})=>{
            if(!window.film)throw Error(document.querySelector("#state").textContent);
            const {e,geometry}=film;
            e.canvas.width=width;e.canvas.height=height;
            return {backend:e.backend,device:e.device.name,mounted:geometry.stats().mounted,budget:e.geometryStats().budget};
        },{width,height});
        report.device=setup.device;
        assert.equal(setup.backend,arg.backend);
        assert.equal(setup.mounted,mode==="resident"?0:6);
        for(const pass of mode==="resident"?["conventional"]:["pressure","streamed"]){
            const rows=report.results[pass]={};
            if(mode==="stream"){
                const pages=pass==="pressure"?models.length:setup.budget.pages;
                await page.evaluate(pages=>film.e.setGeometryBudget({pages}),pages);
            }
            for(const pose of views){
                const result=await page.evaluate(sample,{pose,samples:arg.hardware?16:3});
                const rgba=Buffer.from(result.rgba,"base64"),stats=result.metrics;
                assert.equal(rgba.length,width*height*4);
                let light=0;
                for(let i=0;i<rgba.length;i+=4)light+=rgba[i]+rgba[i+1]+rgba[i+2];
                assert.ok(light>width*height*3&&light<254*width*height*3,"Blank frame");
                if(arg.save)writeFileSync(join(arg.save,pose.name+"-"+pass+".png"),png(rgba));
                if(mode==="resident")reference.set(pose.name,{rgba,stats});
                else{
                    const ref=reference.get(pose.name);
                    assert.deepEqual(stats.camera,ref.stats.camera);
                    Object.assign(stats,delta(ref.rgba,rgba));
                }
                rows[pose.name]=stats;
                console.log(pass,pose.name,JSON.stringify(stats));
            }
            if(pass==="pressure"){
                assert.equal(requests.length,models.length);
                assert.ok(requests.every(x=>x.page===0));
                assert.ok(Object.values(rows).every(x=>x.resident===models.length&&x.limited));
            }
        }
        if(mode==="stream"){
            report.requests=requests;
            const size=requests.reduce((n,r)=>n+r.size,0);
            assert.equal(size,await page.evaluate(()=>film.geometry.stats().fetched));
            const {pressure,streamed}=report.results;
            for(const [slot,field,name] of [[44,"sand01","sunlit"],[46,"sand04","channel"]]){
                assert.deepEqual(requests.filter(x=>x.slot===slot).map(x=>x.page).sort(),[0,1,2]);
                if(arg.backend==="webgpu"){
                    assert.ok(pressure[name][field].includes(0));
                    assert.ok(streamed[name][field].includes(1)&&streamed[name][field].includes(2));
                }
                if(arg.profile==="full"){
                    assert.ok(streamed[name].mean<pressure[name].mean&&streamed[name].mean<1,
                        "Expected high detail closer to the resident near tier in "+name);
                }else if(slot===46){
                    assert.ok(pressure[name].mean<1,"Sand 04 fallback lost its medium tier");
                    assert.ok(streamed[name].mean>pressure[name].mean,"No visible refinement");
                }
            }
        }else{
            assert.equal(requests.length,0);
        }
        await page.evaluate(()=>film.dispose());
        await page.close();
    }
    assert.deepEqual(errors,[]);
    if(arg.out)writeFileSync(arg.out,JSON.stringify(report,null,2)+"\n");
}finally{
    await browser.close();server.close();
}
