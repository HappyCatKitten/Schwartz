#!/usr/bin/env node
import {strict as assert} from "node:assert";
import {createHash} from "node:crypto";
import {mkdir,readFile,writeFile} from "node:fs/promises";
import {createServer} from "node:http";
import {join,resolve} from "node:path";
import {pathToFileURL} from "node:url";
import {parseArgs} from "node:util";
import {png} from "../../tests/showcase/rgba.mjs";
import {measure} from "./scale-run.mjs";
import {profiles,series} from "./scale-scene.mjs";

const {values:arg}=parseArgs({options:{
    dir:{type:"string"},sdk:{type:"string"},out:{type:"string"},profile:{type:"string"},
    hardware:{type:"boolean"},cpu:{type:"boolean"},quick:{type:"boolean"},gallery:{type:"boolean"}
}});
assert(arg.dir&&arg.sdk&&arg.out,"Supply --sdk, --dir and a fresh --out");
assert(!!arg.cpu!==!!arg.hardware,"Pick either --hardware or the untimed --cpu preflight");
assert(!arg.gallery||arg.hardware&&!arg.quick&&!arg.profile,"Use --gallery with --hardware alone");
const tiers=arg.gallery?["quality"]:arg.profile?[arg.profile]:profiles;
assert(tiers.every(t=>profiles.includes(t)),"Unknown streaming profile");
const hash=b=>createHash("sha256").update(b).digest("hex");
const files=new Map();
for(const name of ["city.scw","city.scpart","fleet.json"])
    files.set("/"+name,await readFile(join(arg.dir,name)));
const manifest=JSON.parse(files.get("/fleet.json"));
assert.equal(manifest.assets.length,series.district.at(-1));
const unique=new Set();
for(const [i,asset] of manifest.assets.entries()){
    assert.equal(asset.file,"fleet-"+String(i).padStart(3,"0")+".scmesh");
    assert.equal(asset.slot,manifest.districtMeshes+i);
    const bytes=await readFile(join(arg.dir,asset.file));
    unique.add(hash(bytes));
    assert.equal(bytes.readUInt32LE(12),bytes.length);
    assert.equal(bytes.readUInt32LE(16),asset.triangles);
    assert.equal(bytes.readUInt32LE(104),asset.root);
    asset.rootBytes=bytes.readUInt32LE(108)*48+asset.root*12;
    asset.initialBytes=bytes.readUInt32LE(112)+bytes.readUInt32LE(116);
    files.set("/"+asset.file,bytes);
}
assert.equal(unique.size,manifest.assets.length,"Duplicate virtual assets");
files.set("/sdk.mjs",await readFile(arg.sdk));
for(const file of ["scale-run.mjs","scale-scene.mjs","../../tests/webgpu_web.mjs"])
    files.set("/"+file.split("/").at(-1),await readFile(new URL(file,import.meta.url)));
const hashes=Object.fromEntries([...files].map(([name,data])=>[name,hash(data)]));
const inputs={sdk:hashes["/sdk.mjs"],sdkBytes:files.get("/sdk.mjs").length,level:hashes["/city.scw"],
    levelBytes:files.get("/city.scw").length,partition:hashes["/city.scpart"],
    fleet:hash(JSON.stringify([...unique])),files:manifest.assets.length,
    uniqueTriangles:manifest.districtUnique,districtPlacementTriangles:manifest.districtInstances,
    districtMeshes:manifest.districtMeshes};
let requests=0,bytes=0;
const server=createServer((req,res)=>{
    const data=files.get(req.url);
    const headers={"Cache-Control":"no-store"};
    if(req.url==="/")return res.writeHead(200,{...headers,"Content-Type":"text/html"}).end("<!doctype html>");
    if(!data)return res.writeHead(404).end();
    if(req.url.endsWith(".mjs"))return res.writeHead(200,{...headers,"Content-Type":"text/javascript"}).end(data);
    if(req.url==="/city.scw")return res.writeHead(200,headers).end(data);
    const match=/^bytes=(\d+)-(\d+)$/.exec(req.headers.range??"");
    const start=Number(match?.[1]),end=Number(match?.[2]);
    if(!match||start>end||end>=data.length)return res.writeHead(416).end();
    requests++;bytes+=end-start+1;
    res.writeHead(206,{...headers,"ETag":'"'+hashes[req.url]+'"',"Accept-Ranges":"bytes",
        "Content-Range":"bytes "+start+"-"+end+"/"+data.length,"Content-Length":end-start+1});
    res.end(data.subarray(start,end+1));
});
await mkdir(arg.out);
await new Promise(resolve=>server.listen(0,"127.0.0.1",resolve));
const origin="http://127.0.0.1:"+server.address().port+"/";
let sdk,browser;
try{
    if(arg.cpu){
        globalThis.devicePixelRatio=1;
        sdk=await import(pathToFileURL(resolve(arg.sdk)).href);
        // Keep real asset parsing, cache admission and Wasm draws. Never use
        // this no-device preflight as evidence of GPU speed or visibility.
        sdk.Schwartz.prototype.chooseDevice=async function(){
            const d={linkPrograms(){},loadTextures(){},dispose(){}};
            d.imports=new Proxy({},{get:(obj,key)=>obj[key]??(()=>0)});
            this.backend="headless";this.device=d;
        };
    }else{
        const {CHROME_BIN,SCHWARTZ_PLAYWRIGHT}=process.env;
        const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
        browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
            args:["--enable-gpu","--enable-unsafe-webgpu","--ignore-gpu-blocklist",
                "--enable-features=Vulkan","--use-angle=vulkan","--use-vulkan=native"]});
    }
    const runs=[];
    for(const profile of tiers)for(const seriesName of arg.gallery?["district"]:Object.keys(series)){
        requests=bytes=0;
        const options={profile,seriesName,origin,quick:!!arg.quick,gallery:!!arg.gallery};
        let result;
        if(arg.cpu)result=await measure(sdk,manifest,options);
        else{
            // A fresh context per series releases all devices and WebAssembly
            // heaps. Never hold two district working sets open at once.
            const page=await browser.newPage();
            const errors=[];
            page.on("pageerror",error=>errors.push(error.message));
            try{
                await page.goto(origin);
                result=await page.evaluate(async ({manifest,options})=>{
                    const {measure,gallery}=await import("/scale-run.mjs");
                    const {readFrame}=await import("/webgpu_web.mjs");
                    return (options.gallery?gallery:measure)(await import("/sdk.mjs"),manifest,options,readFrame);
                },{manifest,options});
                assert.deepEqual(errors,[]);
            }finally{await page.close();}
        }
        assert.equal(result.readerBytes,bytes,"Range accounting disagrees with HTTP response bodies");
        result.rangeBytes=bytes;
        result.rangeRequests=requests;
        for(const [key,data] of Object.entries(result.images)){
            const image=png(Buffer.from(data,"base64"),result.width,result.height);
            const path=profile+"-"+seriesName+"-"+key+".png";
            await writeFile(join(arg.out,path),image);
            result.images[key]={path,sha256:hash(image)};
        }
        runs.push(result);
        if(arg.gallery){
            console.log("Matched gallery frames",result.proof);
            await writeFile(join(arg.out,"gallery.json"),JSON.stringify({inputs,browser:browser.version(),result},null,2)+"\n");
            continue;
        }
        console.log(profile,seriesName,"steps",result.rows.length,"last",result.rows.at(-1).count,"bytes",bytes);
        const report={version:1,hardware:!!arg.hardware,browser:browser?.version(),quick:!!arg.quick,inputs,runs};
        await writeFile(join(arg.out,"scale.json"),JSON.stringify(report,null,2)+"\n");
    }
}finally{
    await browser?.close();
    server.closeAllConnections();
    server.close();
}
