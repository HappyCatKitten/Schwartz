#!/usr/bin/env node
import {strict as assert} from "node:assert";
import {createHash} from "node:crypto";
import {mkdir,readFile,writeFile} from "node:fs/promises";
import {createServer} from "node:http";
import {join,resolve} from "node:path";
import {pathToFileURL} from "node:url";
import {parseArgs} from "node:util";
import {png} from "../../tests/showcase/rgba.mjs";
import {lightwalk} from "./volume-route.mjs";

const {values:arg}=parseArgs({options:{
    sdk:{type:"string"},out:{type:"string"},cpu:{type:"boolean"},hardware:{type:"boolean"},
    backend:{type:"string"},quick:{type:"boolean"},gallery:{type:"boolean"},walk:{type:"boolean"}
}});
assert(arg.sdk&&arg.out,"Supply --sdk and a fresh --out");
assert(!!arg.cpu!==!!arg.hardware,"Specify --cpu (Wasm only) or --hardware");
assert(!arg.walk||!arg.quick&&!arg.gallery,"Use --walk alone");
assert(!arg.gallery||arg.hardware&&!arg.quick,"--gallery needs a dedicated hardware run");
assert(!arg.backend||arg.hardware&&["webgpu","webgl2"].includes(arg.backend),"Invalid backend");

const digest=b=>createHash("sha256").update(b).digest("hex");
const sdkFile=pathToFileURL(resolve(arg.sdk));
const sdkBytes=await readFile(sdkFile);
const report={schema:1,walk:!!arg.walk,sdk:digest(sdkBytes),quick:!!arg.quick,gallery:!!arg.gallery,results:[]};
const flags={walk:!!arg.walk,quick:!!arg.quick,gallery:!!arg.gallery};
const save=()=>writeFile(join(arg.out,"volume.json"),JSON.stringify(report)+"\n");
await mkdir(arg.out);
if(arg.cpu){
    globalThis.devicePixelRatio=1;
    const sdk=await import(sdkFile.href);
    // Keep actual Wasm geometry and transport. No browser timing or image claims.
    sdk.Schwartz.prototype.chooseDevice=async function(){
        const d={linkPrograms(){},loadTextures(){},dispose(){}};
        d.imports=new Proxy({},{get:(obj,key)=>obj[key]??(()=>0)});
        this.backend="cpu";this.device=d;
    };
    report.results.push(await lightwalk(sdk,"webgpu",null,flags));
    console.log("Wasm route complete",report.results[0].events.length);
    await save();
}else{
    await hardware();
}

function delta(a,b){
    assert.equal(a.length,b.length);
    let sum=0,large=0,max=0;
    for(let i=0;i<a.length;i+=4){
        let diff=0;
        for(let c=0;c<3;c++){
            const d=Math.abs(a[i+c]-b[i+c]);
            sum+=d;diff=Math.max(diff,d);
        }
        max=Math.max(max,diff);
        if(diff>16)large++;
    }
    return {mean:4*sum/(3*a.length),over16:4*large/a.length,max};
}

async function hardware(){
    const assets=new Map([["/sdk.mjs",sdkBytes]]);
    for(const ref of ["./volume-route.mjs","../../web/actors.mjs","../../tests/webgpu_web.mjs"]){
        const url=new URL(ref,import.meta.url);
        assets.set(new URL(ref,"http://localhost/benchmarks/Lighting/").pathname,await readFile(url));
    }
    const server=createServer((req,res)=>{
        if(req.url==="/")return res.writeHead(200,{"Content-Type":"text/html"}).end("<!doctype html>");
        if(req.url==="/favicon.ico")return res.writeHead(204).end();
        const data=assets.get(req.url);
        if(!data)return res.writeHead(404).end();
        res.writeHead(200,{"Content-Type":"text/javascript","Cache-Control":"no-store"}).end(data);
    });
    const {CHROME_BIN,SCHWARTZ_PLAYWRIGHT}=process.env;
    const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
    let browser,first;
    try{
        await new Promise(resolve=>server.listen(0,"127.0.0.1",resolve));
        browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
            args:["--enable-gpu","--enable-unsafe-webgpu","--ignore-gpu-blocklist",
                "--enable-features=Vulkan","--use-angle=vulkan","--use-vulkan=native"]});
        report.browser=browser.version();
        for(const backend of arg.backend?[arg.backend]:["webgpu","webgl2"]){
            const page=await browser.newPage(),errors=[];
            page.on("pageerror",error=>errors.push(error.message));
            page.on("console",msg=>{if(msg.type()==="error")console.error(msg.text().slice(0,1000));});
            let result;
            try{
                await page.goto("http://127.0.0.1:"+server.address().port+"/");
                result=await page.evaluate(async ({backend,flags})=>{
                    const {lightwalk}=await import("/benchmarks/Lighting/volume-route.mjs");
                    const {readFrame}=await import("/tests/webgpu_web.mjs");
                    return lightwalk(await import("/sdk.mjs"),backend,readFrame,flags);
                },{backend,flags});
                assert.deepEqual(errors,[]);
            }finally{await page.close();}
            const frames={};
            for(const [name,data] of Object.entries(result.images)){
                const pixels=Buffer.from(data,"base64"),bytes=png(pixels,result.width,result.height);
                const path=backend+"-"+name+".png";
                await writeFile(join(arg.out,path),bytes);
                result.images[name]={path,sha256:digest(bytes)};
                frames[name]=pixels;
            }
            const checks=arg.walk?{revisit:delta(frames.approach,frames.revisit)}:{anchored:delta(frames.beyond,frames.anchored),fine:delta(frames.beyond,frames.fine)};
            if(!arg.gallery&&!arg.walk)for(const name of ["home","back","restore","edit"])checks[name]=delta(frames.start,frames[name]);
            result.difference=checks;
            report.results.push(result);
            if(first){
                report.crossBackend=Object.fromEntries(Object.keys(frames).map(name=>[name,delta(first[name],frames[name])]));
            }else first=frames;
            await save();
            console.log(result.adapter,checks);
            if(arg.walk){
                assert(checks.revisit.mean<.5,"Lighting failed to recover after walking");
                continue;
            }
            assert(checks.anchored.mean>1&&checks.fine.mean>.02,"No distant lighting response");
            if(!arg.gallery){
                for(const name of ["home","back","restore"])assert(checks[name].mean<.5,"Lighting failed to recover at "+name);
                assert(checks.edit.mean>.03,"No local lighting change");
            }
        }
        if(report.crossBackend){
            console.log("Cross-backend RGB differences",report.crossBackend);
            for(const change of Object.values(report.crossBackend))
                assert(change.mean<5&&change.over16<.12,"WebGL and WebGPU diverged");
        }
    }finally{
        await browser?.close();
        server.close();
        server.closeAllConnections();
    }
}
