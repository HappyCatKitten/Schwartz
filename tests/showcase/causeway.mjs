// Fixed-camera WebGPU readbacks from a production WASM build. Both arms use
// exactly the same sources, read gate, poses, time and render settings.
import assert from "node:assert/strict";
import {createHash} from "node:crypto";
import {mkdirSync,readFileSync,writeFileSync} from "node:fs";
import {createServer} from "node:http";
import {join,resolve} from "node:path";
import {pathToFileURL} from "node:url";
import {png} from "./rgba.mjs";

const [sdkFile,packFile,out]=process.argv.slice(2);
assert(out,"Provide the Causeway SDK, .scpart and output folder.");
const sdk=readFileSync(sdkFile),pack=readFileSync(packFile);
const digest=b=>createHash("sha256").update(b).digest("hex");
mkdirSync(out,{recursive:true});
const width=960,height=540,offset=786432;
const server=createServer((req,res)=>{
    const send=(type,bytes)=>res.writeHead(200,{"Content-Type":type}).end(bytes);
    if(req.url==="/favicon.ico")return res.writeHead(204).end();
    if(req.url==="/")return send("text/html",'<canvas id="view"></canvas>');
    if(req.url==="/sdk.mjs")return send("text/javascript",sdk);
    if(req.url==="/world")return send("application/octet-stream",pack);
    if(req.url==="/read.mjs")return send("text/javascript",readFileSync(new URL("../webgpu_web.mjs",import.meta.url)));
    res.writeHead(404).end();
});

async function run({linked,width,height,offset}) {
    const {createEngine}=await import("/sdk.mjs"),{readFrame}=await import("/read.mjs");
    const bytes=new Uint8Array(await (await fetch("/world")).arrayBuffer());
    const prefix=new DataView(bytes.buffer).getUint32(8,true);
    const e=await createEngine(document.querySelector("#view"),0,{backend:"webgpu"});
    const p=e.partition,held=[],errors=[];
    const info=e.device.gpu.adapterInfo;
    const adapter=info?{vendor:info.vendor,architecture:info.architecture,isFallback:info.isFallbackAdapter}:null;
    function check(ok,m){if(!ok)throw Error(m);}
    try{
        check(e.backend==="webgpu"&&!adapter?.isFallback,"Expected hardware WebGPU");
        e.device.gpu.addEventListener("uncapturederror",event=>errors.push(String(event.error)));
        e.canvas.width=width;
        e.canvas.height=height;
        e.taa=false;
        e.quality=2;
        let gate=true;
        const world=await e.mountPartition({size:bytes.length,read(start,n){
            const data=bytes.subarray(start,start+n);
            if(start<prefix||!gate)return data;
            return new Promise(resolve=>held.push(()=>resolve(data)));
        }});
        e.setPartitionBudget({near:16,far:134,hysteresis:2,cells:4,requests:4,pending:4});
        if(linked){
            const carriages=[e.findCell(0,-1),e.findCell(offset/16,-1)];
            for(let i=0;i<world.cells;i++){
                p.linkCell(i,{structural:carriages.includes(i)?8:7,support:6,horizon:48});
            }
        }
        const cell=e.findCell(0,-1);
        const camera=(base,index=0,z=4)=>{
            const pos=[base-1.25+index/128,1.85,z];
            if(linked)p.setOrigin([base,0,0]);
            e.camera=[...(linked?p.localPosition(pos):pos),0.096,0.028,54];
        };
        const frame=()=>{
            // No temporal jitter or accumulated history at these matched poses.
            e.api.rewind_effects();
            e.reset=true;
            e.draw(0);
            const s=e.partitionStats(),b=s.budget;
            check(!s.totalFaults&&!s.lastError&&s.actors<=b.actors&&s.proxies<=b.proxies&&
                s.pending+s.resident<=b.cells&&s.bytes<=b.bytes,"Stream fault or cap exceeded");
            return s;
        };
        const settle=async()=>{
            for(let i=0;i<12;i++){
                const s=frame();
                if(!s.pending&&s.resident===s.wanted&&s.resident>0)return;
                await new Promise(resolve=>setTimeout(resolve,0));
            }
            throw Error("Range work did not settle");
        };
        const read=async(name)=>{
            frame();
            const rgba=await readFrame(e);
            if(name){
                let data="";
                if(rgba.toBase64)data=rgba.toBase64();
                else {
                    for(let i=0;i<rgba.length;i+=8192)data+=String.fromCharCode(...rgba.subarray(i,i+8192));
                    data=btoa(data);
                }
                await window.save(name,data);
            }
            return rgba;
        };
        const diff=(a,b)=>{
            let sum=0,pixels=0,max=0;
            for(let i=0;i<a.length;i+=4){
                let d=0;
                for(let j=0;j<3;j++){
                    const q=Math.abs(a[i+j]-b[i+j]);
                    sum+=q;
                    d=Math.max(d,q);
                }
                max=Math.max(max,d);
                pixels+=Number(d>0);
            }
            return {mae:sum/(width*height*3),pixels,max};
        };
        const levels=()=>{
            const counts={};
            for(let i=0;i<world.cells;i++){
                const level=p.cellLevel(i);
                counts[level]=(counts[level]||0)+1;
            }
            return counts;
        };
        camera(0);
        const pending=frame();
        check(held.length&&pending.pending>0&&!pending.resident,"Missing delayed payload");
        if(linked)check(pending.supports===pending.pending*6&&p.cellLevel(cell)==="fallback","No support prefix");
        const arrival=await read("arrival");
        const pendingLevels=levels();
        gate=false;
        for(const release of held)release();
        await settle();
        const ready=await read("settled");
        const settledLevels=levels();
        if(linked)check(settledLevels.detail&&settledLevels.proxy&&settledLevels.horizon,"Expected all three tiers");
        // Compare nine identically spaced poses in duplicate districts. Measure
        // actual pixels, including stalled and uneven steps in the raw f32 arm.
        const near=[ready],far=[],agreement=[],steps=[];
        for(let i=1;i<=8;i++){
            camera(0,i);
            near.push(await read());
        }
        camera(offset);
        await settle();
        for(let i=0;i<=8;i++){
            camera(offset,i);
            far.push(await read(i===3?"distant":null));
            agreement.push(diff(near[i],far[i]));
            if(i)steps.push({near:diff(near[i-1],near[i]),far:diff(far[i-1],far[i])});
        }
        camera(0);
        await settle();
        const returned=diff(ready,await read("returned"));
        const route=[];
        let handoffReturn;
        if(linked){
            // Move the one carriage with its source ID as it leaves the
            // resident, visible, and eventually even the far candidate set.
            const path=[-5,-15.99,-16,-16.01,-32,-53,-85,-160,-85,-53,-32,-16.01,-16,-15.99,-5];
            let first,last;
            for(const z of path){
                p.handoff(cell,8,[0,0.91,z]);
                camera(0,0,z+9);
                await settle();
                const image=await read(z===-160?"handoff":null);
                first??=image;
                last=image;
                const s=e.partitionStats(),grid=p.actorGrid(cell,8);
                check(grid?.[0]===0&&grid[1]===Math.floor(z/16)&&s.movers===1,"Lost or repeated carriage");
                route.push({z,grid,source:p.cellLevel(cell),movers:s.movers});
                if(z===-160){
                    check(p.cellLevel(cell)==="culled","Origin cell still visible");
                    e.editCell(cell,8,{hidden:true});
                    check(frame().movers===0,"Unloaded source lost visibility override");
                    e.editCell(cell,8,null);
                    check(frame().movers===1,"Carriage did not return");
                }
            }
            handoffReturn=diff(first,last);
            check(p.returnActor(cell,8)&&!frame().movers&&!p.actorGrid(cell,8),"Carriage did not release");
        }
        await e.device.gpu.queue.onSubmittedWorkDone();
        check(!errors.length,errors.join(", "));
        return {adapter,backend:e.backend,pendingLevels,settledLevels,
            pendingCells:pending.pending,activeSupports:pending.supports,litProxies:pending.promoted,arrivalToSettled:diff(arrival,ready),
            agreement,steps,returned,route,handoffReturn};
    }finally{e.dispose();}
}

const {CHROME_BIN,SCHWARTZ_PLAYWRIGHT}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const browser=await chromium.launch({executablePath:CHROME_BIN,args:[
    "--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-gpu",
    "--use-angle=vulkan","--enable-features=Vulkan","--use-vulkan=native"]});
const report={width,height,offset,stepMetres:1/128,sdk:digest(sdk),pack:digest(pack),frames:{}};
try{
    await new Promise(resolve=>server.listen(0,"127.0.0.1",resolve));
    for(const linked of [false,true]){
        const arm=linked?"after":"before",page=await browser.newPage();
        const errors=[];
        page.on("pageerror",error=>errors.push(error.message));
        page.on("console",message=>{if(message.type()==="error")console.error(message.text().slice(0,240));});
        await page.exposeFunction("save",(label,b64)=>{
            assert.match(label,/^(arrival|settled|distant|returned|handoff)$/);
            const name=arm+"-"+label+".png";
            const bytes=Buffer.from(b64,"base64");
            report.frames[name]=digest(bytes);
            writeFileSync(join(out,name),png(bytes,width,height));
        });
        await page.goto("http://127.0.0.1:"+server.address().port+"/");
        const result=await page.evaluate(run,{width,height,offset,linked});
        report[arm]=result;
        console.log(arm,JSON.stringify({adapter:result.adapter,pending:result.arrivalToSettled,
            remote:result.agreement[3],return:result.returned,route:result.handoffReturn}));
        assert.deepEqual(errors,[]);
        await page.close();
    }
    writeFileSync(join(out,"result.json"),JSON.stringify(report,null,2)+"\n");
    const {before,after}=report;
    assert(after.arrivalToSettled.mae<before.arrivalToSettled.mae,"Pending error did not improve");
    assert(after.steps.every(s=>s.far.pixels&&s.near.pixels),"Stalled sub-centimetre camera motion");
    assert(after.agreement.every(s=>s.pixels===0),"Local and distant readbacks differ");
    assert.equal(after.returned.pixels,0,"Camera did not return to the same image");
    assert.equal(after.handoffReturn.pixels,0,"Moving actor did not return to the same image");
}finally{
    await browser.close();
    server.close();
}
