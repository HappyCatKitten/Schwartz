// Compare projection budgets in the real hosted stage. No shader rewrites.
import {mkdirSync,readFileSync,writeFileSync} from "node:fs";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";
import {createHash} from "node:crypto";
import {parseArgs} from "node:util";
import assert from "node:assert/strict";
import {png} from "./rgba.mjs";
import {opposed} from "./card_opposed.mjs";

const {values:arg}=parseArgs({options:{site:{type:"string"},dir:{type:"string"},out:{type:"string"},
    hardware:{type:"boolean"},software:{type:"boolean"},fixture:{type:"boolean"}}});
assert(arg.dir&&arg.out&&(arg.hardware!==arg.software),"Use --dir cook --out fresh-path and --hardware or --software");
const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const site=resolve(arg.site??"dist/site/scenes/lower-sector"),dir=resolve(arg.dir),out=resolve(arg.out);
mkdirSync(out);
const hash=data=>createHash("sha256").update(data).digest("hex");
const viewport=arg.fixture?{width:512,height:288}:{width:1280,height:720};
const script=name=>fileURLToPath(new URL(name,import.meta.url));
const flags=["--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-gpu","--use-angle=vulkan",
    "--enable-features=Vulkan",...(arg.hardware?
    ["--use-vulkan=native"]:["--enable-unsafe-swiftshader","--use-vulkan=swiftshader","--use-webgpu-adapter=swiftshader"])];

async function probe({width,height,hardware,emission,camera}){
    const {film}=window,{e}=film,d=e.device,{gpu}=d;
    const {readFrame}=await import("/reader.mjs");
    const {visible,agreement}=window.inspectCardSamples({d,gpu});
    const check=(ok,message)=>{if(!ok)throw new Error(message)};
    check(e.backend==="webgpu"&&e.quality===3&&e.modules.includes("layered_cards"),"Expected Full layered WebGPU");
    check(hardware?!/llvmpipe|swiftshader|software/i.test(d.name)&&!gpu.adapterInfo?.isFallbackAdapter:
        /llvmpipe|swiftshader/i.test(d.name),"Unexpected device "+d.name);
    const errors=[];
    gpu.addEventListener("uncapturederror",event=>errors.push(event.error.message));
    e.canvas.width=width;e.canvas.height=height;
    film.seek(0);
    e.setRenderGraph?.(false);
    e.setAdaptiveProbes?.(false);
    e.setTransportLinks?.(false);
    const shots={},masks={},rows={},pixels=width*height;
    async function readHDR(){
        const {tex}=d.textures[19];
        check(tex.width===width&&tex.height===height&&tex.format==="rgba16float","Unexpected HDR target");
        const size=pixels*8;
        const b=gpu.createBuffer({size,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
        try{
            const enc=gpu.createCommandEncoder();
            enc.copyTextureToBuffer({texture:tex},{buffer:b,bytesPerRow:width*8},[width,height]);
            gpu.queue.submit([enc.finish()]);
            await b.mapAsync(GPUMapMode.READ);
            return new Float16Array(b.getMappedRange().slice(0));
        }finally{b.destroy()}
    }
    let geometry;
    for(const phase of ["before","after","full","repeat"]){
        const name=phase==="repeat"?"full":phase;
        const data=new Uint8Array(await(await fetch("/test/"+name+".bin")).arrayBuffer());
        const words=new Uint32Array(data.buffer,0,16);
        const count=words[5],extras=words[10];
        e.setSurfaceCache(data);
        e.configureSurfaceCache({emission});
        e.setRadiosity(4,4194304);
        for(let i=0;i<24;i++){
            film.draw(0);
            if(e.lightingStats().radiosity.visible===4)break;
        }
        e.api.rewind_effects();e.reset=true;
        for(let i=0;i<16;i++)film.draw(0);
        const final=await readFrame(e);
        const {radiosity,surfaceCache}=e.lightingStats();
        check(radiosity.visible===4&&surfaceCache.cards===count&&surfaceCache.staticBytes===data.length-64&&
            surfaceCache.reflections&&surfaceCache.history,"Surface binding failed "+JSON.stringify({surfaceCache,radiosity}));
        check(camera.every((v,i)=>Math.abs(e.camera[i]-v)<1e-5),"Changed camera");
        const hdr=await readHDR();
        const points=await visible();
        check(points.length===8*pixels,"Unexpected geometry dimensions");
        const digest=new Uint8Array(await crypto.subtle.digest("SHA-256",points)).toHex();
        geometry??=digest;
        check(geometry===digest,"Geometry, normals or temporal phase changed");
        const mask=masks[phase]=new Uint8Array(pixels);
        const row=rows[phase]={...agreement(data,points,mask),cards:count,extras,
            bytes:surfaceCache.staticBytes,bounces:radiosity.visible};
        shots[phase]={final,hdr};
        await window.saveCard(phase,"lit",final.toBase64());
        e.configureSurfaceCache({emission,view:3});
        film.draw(0);
        const diagnostic=await readFrame(e);
        const image=await readHDR();
        row.missing=0;
        for(let p=0;p<image.length;p+=4)if(image[p]>.85&&image[p+1]<.02&&image[p+2]>.25)row.missing++;
        if(phase==="before"||phase==="after")await window.saveCard(phase,"coverage",diagnostic.toBase64());
        check(!d.error&&!errors.length,d.error?.message||errors[0]||"Invalid GPU state");
        console.log(phase,JSON.stringify(row));
    }
    // Define the intended region without looking at the treated frame.
    // These are pixels where the dense control has a valid material sample
    // and the unprioritised budget does not.
    function compare(name,condition){
        const a=shots[name],b=shots.full;
        let n=0,rgb=0,light=0,peak=0,changed=0,outliers=0,bright=0;
        for(let i=0;i<pixels;i++){
            if(!condition(i))continue;
            const p=4*i;
            let peakPixel=0,maximum=0,floor=0;
            for(let c=p;c<p+3;c++){
                const v=Math.abs(a.final[c]-b.final[c]);
                rgb+=v;peakPixel=Math.max(v,peakPixel);
                light+=Math.abs(a.hdr[c]-b.hdr[c]);
                floor=Math.max(floor,b.final[c]);maximum=Math.max(maximum,a.final[c]);
            }
            n++;peak=Math.max(peak,peakPixel);changed+=peakPixel>0;
            outliers+=peakPixel>16;
            bright+=floor<=8&&maximum>64;
        }
        check(n>0&&Number.isFinite(light),"Empty or nonfinite region");
        return {n,rgbMAE:rgb/(3*n),linearMAE:light/(3*n),peak,changed,outliers,bright};
    }
    for(const key of ["before","after","repeat"]){
        rows[key].whole=compare(key,()=>true);
        rows[key].targeted=compare(key,i=>masks.before[i]===0&&masks.full[i]!==0);
    }
    return {device:d.name,camera:e.camera,emission,geometry,...rows};
}

async function city(browser,report){
    const html=readFileSync(join(site,"index.html"),"utf8");
    const stage=JSON.parse(html.match(/id="stage" type="application\/json">(.*?)<\/script>/)[1]);
    assert(html.includes("fn pairedCard")&&html.includes("fn unpackCardEmission"),"Missing layered surface shader");
    const {sourceSunIlluminance,emissionGain,cameras}=stage.meta;
    const emission=Math.min(64,16.5/(sourceSunIlluminance*emissionGain));
    report.site=hash(html);
    report.shader=hash(html.match(/const WGSL=(.*?);\n/)[1]);
    for(const [name,index] of [["street",0],["bridge",1]]){
        const page=await browser.newPage({viewport,reducedMotion:"reduce"}),errors=[];
        page.setDefaultTimeout(180000);
        page.on("pageerror",err=>errors.push(String(err)));
        page.on("console",m=>{if(m.type()==="error")errors.push(m.text());else console.log(m.text().slice(0,320))});
        await page.route("**/*",route=>{
            const url=new URL(route.request().url()),path=url.pathname;
            if(url.origin!=="http://127.0.0.1")return route.abort();
            if(path==="/")return route.fulfill({path:join(site,"index.html"),contentType:"text/html"});
            if(path==="/reader.mjs")return route.fulfill({path:script("../webgpu_web.mjs"),contentType:"text/javascript"});
            const chunk=/^\/chunks\/([a-f0-9]{64}\.bin)$/.exec(path);
            const test=/^\/test\/((?:before|after|full)\.bin)$/.exec(path);
            if(!chunk&&!test)return route.fulfill({status:204});
            return route.fulfill({contentType:"application/octet-stream",
                path:chunk?join(site,"chunks",chunk[1]):join(dir,test[1])});
        });
        await page.addInitScript({path:script("card_layers.mjs")});
        await page.exposeFunction("saveCard",(phase,kind,b64)=>{
            assert(["before","after","full","repeat"].includes(phase)&&["lit","coverage"].includes(kind));
            writeFileSync(join(out,name+"-"+phase+"-"+kind+".png"),png(Buffer.from(b64,"base64"),viewport.width,viewport.height));
        });
        const query=new URLSearchParams({capture:"",backend:"webgpu",quality:"full",camera:index+1,light:"day"});
        await page.goto("http://127.0.0.1/?"+query,{waitUntil:"domcontentloaded"});
        await page.waitForFunction(()=>window.film||document.querySelector("#progress")?.hidden);
        assert.deepEqual(errors,[]);
        report[name]=await page.evaluate(probe,{...viewport,emission,hardware:!!arg.hardware,camera:cameras[index]});
        assert.deepEqual(errors,[]);
        await page.close();
        writeFileSync(join(out,"result.json"),JSON.stringify(report,null,2)+"\n");
    }
}
const browser=await chromium.launch({executablePath:CHROME_BIN,args:flags});
const files=arg.fixture?["room.mjs","room.scw","legacy.bin","pair.bin","coincident.bin","swapped.bin","dark.bin"]:
    ["before.bin","after.bin","full.bin"];
const report={browser:browser.version(),viewport,inputs:Object.fromEntries(files.map(f=>[f,hash(readFileSync(join(dir,f)))]))};
try{
    if(arg.fixture){
        const page=await browser.newPage({viewport});
        page.on("console",m=>console.log(m.text().slice(0,480)));
        await page.route("**/*",route=>{
            const url=new URL(route.request().url()),path=url.pathname.slice(1);
            if(url.origin!=="http://127.0.0.1")return route.abort();
            if(path==="")return route.fulfill({contentType:"text/html",body:"<!doctype html>"});
            if(!/^(?:room\.(?:mjs|scw)|(?:legacy|pair|swapped|dark|coincident)\.bin)$/.test(path))
                return route.fulfill({status:204});
            return route.fulfill({contentType:path.endsWith(".mjs")?"text/javascript":"application/octet-stream",path:join(dir,path)});
        });
        await page.exposeFunction("saveRoom",(name,side,b64)=>{
            assert(["legacy","pair","dark","swapped","coincident"].includes(name)&&[0,1,"profile","oblique"].includes(side));
            writeFileSync(join(out,name+"-"+side+".png"),png(Buffer.from(b64,"base64"),512,288));
        });
        await page.goto("http://127.0.0.1/");
        const rows=report.receiver=await page.evaluate(opposed,{hardware:!!arg.hardware});
        await page.close();
        writeFileSync(join(out,"result.json"),JSON.stringify(report,null,2)+"\n");
        assert(rows.legacy.relativeL1>.49&&rows.legacy.back===0);
        for(const key of ["pair","swapped","coincident","dark"]){
            const row=rows[key];
            assert.equal(row.peakLeak,0);
            assert(row.relativeL1<.15&&Math.abs(row.front-1)<.05);
            assert(row.rgb[0][0]>100&&row.rgb[0][1]===0&&row.rgb[0][2]===0);
            assert(row.rgb[1][0]===0&&row.rgb[1][1]===0);
            assert(key==="dark"?row.rgb[1][2]===0:row.rgb[1][2]>100);
            if(key==="dark")assert.equal(row.back,0);
            else assert(Math.abs(row.back-1)<.05);
        }
        assert.equal(rows.pair.staticBytes,rows.legacy.staticBytes);
        assert.equal(rows.pair.profile.peakLeak,0);
        assert(rows.pair.profile.minSignal>100&&rows.legacy.profile.peakLeak>100);
        assert(rows.pair.rgb[1][2]>rows.legacy.rgb[1][2]+10);
    }else{
        await city(browser,report);
        for(const name of ["street","bridge"]){
            const {before,after,repeat}=report[name];
            console.log(name,JSON.stringify({before:before.targeted,after:after.targeted,repeat:repeat.whole}));
            assert.equal(before.bytes,after.bytes);
            assert.equal(before.extras,after.extras);
            assert(after.matched>before.matched&&after.strict>before.strict&&after.missing<before.missing);
            assert(after.targeted.rgbMAE<before.targeted.rgbMAE&&after.targeted.linearMAE<before.targeted.linearMAE);
            assert(after.whole.rgbMAE<before.whole.rgbMAE&&after.whole.linearMAE<before.whole.linearMAE);
            assert.equal(after.whole.bright,0);
            assert.equal(repeat.whole.peak,0);
            assert.equal(repeat.whole.linearMAE,0);
        }
    }
}finally{await browser.close()}
