import assert from "node:assert/strict";
import {createHash} from "node:crypto";
import {readFile,writeFile,mkdir} from "node:fs/promises";
import {createServer} from "node:http";
import {join,resolve} from "node:path";
import {pathToFileURL} from "node:url";
import {parseArgs} from "node:util";
import {play} from "./delivery_route.mjs";
import {png} from "./showcase/rgba.mjs";

const {values:arg}=parseArgs({options:{
    dir:{type:"string"},out:{type:"string"},hardware:{type:"boolean"},cpu:{type:"boolean"}
}});
assert(arg.dir&&arg.out&&arg.cpu!==arg.hardware,"Use --dir fixture --out fresh-directory and one of --hardware or --cpu");
const width=1280,height=720;
await mkdir(arg.out);
const slot=Number(await readFile(join(arg.dir,"slot.txt"),"utf8"));
const files=new Map();
for(const name of ["city.scw","city.scpart","sdk.mjs","dial.scd","bezel.scd","dial.json","bezel.json"])
    files.set("/"+name,await readFile(join(arg.dir,name)));
for(const name of ["delivery_route.mjs","webgpu_web.mjs"])
    files.set("/"+name,await readFile(new URL(name,import.meta.url)));
const digest=bytes=>createHash("sha256").update(bytes).digest("hex");
const inputs=Object.fromEntries([...files].map(([name,data])=>[name,digest(data)]));
let responses=0,bytes=0;
const server=createServer((req,res)=>{
    const data=files.get(req.url);
    const headers={"Cache-Control":"no-store"};
    if(req.url==="/")return res.writeHead(200,{...headers,"Content-Type":"text/html"}).end("<!doctype html>");
    if(!data)return res.writeHead(404).end();
    if(req.url.endsWith(".mjs"))return res.writeHead(200,{...headers,"Content-Type":"text/javascript"}).end(data);
    if(!req.url.endsWith(".scd"))return res.writeHead(200,headers).end(data);
    const match=/^bytes=(\d+)-(\d+)$/.exec(req.headers.range??"");
    const start=Number(match?.[1]),end=Number(match?.[2]);
    if(!match||start>end||end>=data.length)return res.writeHead(416).end();
    responses++;bytes+=end-start+1;
    res.writeHead(206,{...headers,"ETag":'"'+inputs[req.url]+'"',"Accept-Ranges":"bytes",
        "Content-Range":`bytes ${start}-${end}/${data.length}`,"Content-Length":end-start+1});
    res.end(data.subarray(start,end+1));
});
await new Promise(resolve=>server.listen(0,"127.0.0.1",resolve));
const url=`http://127.0.0.1:${server.address().port}/`;

let browser,sdk;
const results={},images={};
try{
    if(arg.cpu){
        globalThis.devicePixelRatio=1;
        sdk=await import(pathToFileURL(resolve(arg.dir,"sdk.mjs")).href);
        sdk.Schwartz.prototype.chooseDevice=async function(){
            const d={linkPrograms(){},loadTextures(){},dispose(){}};
            d.imports=new Proxy({},{get:()=>()=>0});
            this.backend="headless";
            this.device=d;
        };
    }else{
        const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN}=process.env;
        const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
        browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,args:[
            "--ignore-gpu-blocklist","--enable-gpu","--use-angle=vulkan","--disable-vulkan-surface",
            "--enable-features=Vulkan","--enable-unsafe-webgpu","--use-vulkan=native"
        ]});
    }
    for(const name of ["before","after","control"]){
        responses=0;bytes=0;
        const options={url,width,height,slot,hardware:!!arg.hardware,after:name==="after",control:name==="control"};
        let result;
        if(arg.cpu)result=await play(sdk,options);
        else{
            const page=await browser.newPage({viewport:{width,height}});
            const errors=[];
            page.on("pageerror",e=>errors.push(e.message));
            await page.goto(url);
            result=await page.evaluate(async opts=>{
                const {play}=await import("/delivery_route.mjs");
                const {readFrame}=await import("/webgpu_web.mjs");
                return play(await import("/sdk.mjs"),opts,readFrame);
            },options);
            await page.close();
            assert.deepEqual(errors,[]);
        }
        assert.equal(result.delivery.received,bytes,"Reader vs HTTP accounting");
        assert.equal(result.ranges,responses+result.misses+result.aborts);
        result.responses=responses;
        result.photos={};
        for(const [frame,base64] of Object.entries(result.images)){
            const image=Buffer.from(base64,"base64"),file=name+"-"+frame+".png";
            images[name+"-"+frame]=image;
            result.photos[file]=digest(image);
            await writeFile(join(arg.out,file),png(image,width,height));
        }
        delete result.images;
        results[name]=result;
        console.log(name,result.device,JSON.stringify([result.start,result.delayed,result.recovered,result.delivery,result.jobs]));
    }
    const {before,after,control}=results;
    assert.equal(before.frames,control.frames);
    assert.equal(after.delayed.triangles,control.delayed.triangles);
    assert.equal(after.delayed.tiles,control.delayed.tiles);
    assert.equal(before.frames,after.frames);
    assert(after.delayed.triangles>before.delayed.triangles&&after.delayed.tiles>before.delayed.tiles);
    const report={width,height,slot,inputs,mode:arg.cpu?"headless":browser.version(),results};
    if(browser){
        const diff=(a,b)=>{
            let changed=0,peak=0;
            for(let i=0;i<a.length;i+=4){
                let delta=0;
                for(let j=0;j<3;j++)delta=Math.max(delta,Math.abs(a[i+j]-b[i+j]));
                if(delta>0)changed++;
                peak=Math.max(peak,delta);
            }
            return {changed,peak};
        };
        report.error={};
        for(const phase of ["delayed","recovered"])for(const name of ["before","after"])
            report.error[name+"-"+phase]=diff(images[name+"-"+phase],images["control-"+phase]);
        console.log(report.error);
    }
    await writeFile(join(arg.out,"results.json"),JSON.stringify(report,null,2)+"\n");
    if(browser){
        assert(report.error["before-delayed"].changed>1024);
        assert.equal(report.error["after-delayed"].peak,0);
        assert.equal(report.error["before-recovered"].peak,0);
        assert.equal(report.error["after-recovered"].peak,0);
    }
}finally{
    await browser?.close();
    server.close();
    server.closeAllConnections();
}
