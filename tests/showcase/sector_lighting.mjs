#!/usr/bin/env node
// Measure the actual packaged Lower Sector player at a fixed clock.
// Each sample group waits once for completion. Capture and encoding are untimed.
import assert from "node:assert/strict";
import {spawn} from "node:child_process";
import {mkdirSync,statSync,writeFileSync} from "node:fs";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";
import {parseArgs} from "node:util";

const {values:arg}=parseArgs({options:{
    site:{type:"string",default:"dist/site/scenes/lower-sector"},out:{type:"string",default:"dist/light-check"},
    width:{type:"string",default:"960"},frames:{type:"string",default:"16"},
    batches:{type:"string",default:"4"},shots:{type:"string",default:"street,bridge,freight"},
    backend:{type:"string",default:"both"},profile:{type:"string",default:"compact"},
    software:{type:"boolean"},png:{type:"boolean"}
}});
const profiles=arg.profile==="both"?["compact","full"]:[arg.profile];
const backends=arg.backend==="both"?["webgpu","webgl2"]:[arg.backend];
const shots=arg.shots.split(","),width=Number(arg.width),frames=Number(arg.frames),batches=Number(arg.batches);
assert(profiles.every(n=>["compact","full"].includes(n)));
assert(backends.every(n=>["webgpu","webgl2"].includes(n)));
assert(shots.every(n=>["street","bridge","freight"].includes(n)));
for(const [v,lo,hi] of [[width,256,2560],[frames,1,60],[batches,0,20]])assert(Number.isInteger(v)&&v>=lo&&v<=hi);
const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
let server,browser;
async function tour(){
    if(/^https?:\/\//.test(arg.site))return new URL(arg.site);
    if(statSync(arg.site).isFile()){
        assert.equal(profiles.length,1,"Supply the profile matching the standalone HTML.");
        return pathToFileURL(resolve(arg.site));
    }
    const host=fileURLToPath(new URL("../../tools/serve.py",import.meta.url));
    server=spawn(process.env.PYTHON||"python3",[host,resolve(arg.site),"--port","0"],{stdio:["ignore","pipe","ignore"]});
    return new URL(await new Promise((ok,no)=>{
        server.stdout.on("data",b=>{const url=String(b).match(/http:\/\/[^\s]+/);if(url)ok(url[0])});
        server.once("error",no);
        server.once("exit",()=>no(Error("Scene server stopped")));
    }));
}
function measure({backend,profile,width,height,frames,batches,png,shot,software}){
    const {film}=window,{e,inputs}=film,{gl,gpu}=e.device;
    const round=x=>Math.round(x*10000)/10000;
    const check=(ok,message)=>{if(!ok)throw Error(backend+" "+message)};
    check(e.backend===backend&&e.quality===(profile==="compact"?2:3),"wrong renderer or quality");
    check(!!software===/llvmpipe|swiftshader/i.test(e.device.name),"unexpected device "+e.device.name);
    check(inputs.has("graph")===(backend==="webgpu"),"graph control availability");
    const set=(key,value)=>{
        const input=inputs.get(key);
        if(!input&&key==="graph"&&!gpu)return;
        check(input,"missing "+key);
        const field=input.type==="checkbox"?"checked":"value";
        if(input[field]===value)return;
        input[field]=value;
        input.dispatchEvent(new Event("change"));
    };
    const pixel=new Uint8Array(4);
    async function fence(){
        if(gl){
            gl.readPixels(0,0,1,1,gl.RGBA,gl.UNSIGNED_BYTE,pixel);
            check(!gl.isContextLost()&&!gl.getError(),"GL error");
        }else{
            await gpu.queue.onSubmittedWorkDone();
            if(e.device.error)throw e.device.error;
        }
    }
    const copy=Object.assign(document.createElement("canvas"),{width,height});
    const ctx=copy.getContext("2d",{willReadFrequently:true});
    const sample=()=>{
        ctx.drawImage(e.canvas,0,0);
        const data=ctx.getImageData(0,0,width,height).data;
        const image=png?copy.toDataURL("image/png").split(",")[1]:undefined;
        return {image,data};
    };
    const diff=(a,b)=>{
        let total=0,signed=0,large=0,peak=0,light=0;
        for(let i=0;i<a.length;i+=4){
            let d=0;
            for(let c=0;c<3;c++){
                const v=b[i+c]-a[i+c];
                light+=b[i+c];
                signed+=v;total+=Math.abs(v);
                d=Math.max(d,Math.abs(v));
            }
            peak=Math.max(peak,d);
            if(d>=3)large++;
        }
        const n=a.length*.75;
        check(light>n&&light<254*n,"invalid frame");
        return {mae:round(total/n),signed:round(signed/n),max:peak,changedPct:round(large*400/a.length)};
    };
    const recipes={
        regular:[0,false,false],
        adaptive:[0,true,false],
        twice:[2,false,false],
        four:[4,false,false],
        ...(gpu?{pooled:[0,false,true]}:{})
    };
    const timing={},pictures={},rows={};
    const select=async name=>{
        const [n,on,graph]=recipes[name];
        set("graph",graph);
        set("adaptive",on);
        set("bounces",String(n));
        let steps=0;
        for(;;){
            const r=e.lightingStats().radiosity;
            if(r.visible===n)break;
            if(++steps>120)throw Error("Stalled lighting "+JSON.stringify(r));
            film.draw(0);
            if(steps%8===0)await fence();
        }
        return steps;
    };
    const reset=async()=>{
        e.api.rewind_effects();
        e.reset=true;
        for(let i=0;i<32;i++){
            film.draw(0);
            if(i%8===7&&i!==31)await fence();
        }
    };
    return (async()=>{
        e.canvas.width=width;e.canvas.height=height;
        film.seek(shot==="freight"?1.2:0);
        const position=e.camera.slice(),t=film.time;
        const names=Object.keys(recipes);
        for(const name of names){
            const steps=await select(name);
            await reset();
            const {image,data}=sample();
            pictures[name]=data;
            await fence();
            const {surfaceCache:c,radiosity:r,adaptiveProbes:a}=e.lightingStats();
            const graph=e.renderGraphStats();
            check(c.history&&c.cards>=197171&&c.cards<=197171+131072&&r.visible===recipes[name][0],"not settled");
            check(a.active===recipes[name][1]&&graph.active===recipes[name][2],"incorrect activation");
            check(film.time===t&&e.camera.every((x,k)=>x===position[k]),"camera changed");
            rows[name]={image,steps,cards:c.cards,delta:diff(pictures.regular,data),transfers:r.visible,passes:r.passes,
                triangles:e.stats[1],atlasBytes:r.bytes,extraBytes:a.extraBytes,savedBytes:graph.savedBytes};
            timing[name]=[];
        }
        if(gpu)check(rows.pooled.delta.max===0&&rows.pooled.savedBytes>0,"render graph image or allocation");
        check(rows.four.delta.mae>0&&rows.adaptive.delta.mae>0,"lighting unchanged");
        // Alternate ordering so each feature is sometimes first and sometimes last.
        for(let i=0;i<batches;i++){
            const order=i%2?[...names].reverse():names;
            for(const name of order){
                await select(name);
                await reset();
                await fence();
                const start=performance.now();
                for(let j=0;j<frames;j++)film.draw(0);
                await fence();
                timing[name].push(round((performance.now()-start)/frames));
                const r=e.lightingStats().radiosity;
                check(!r.written&&r.visible===recipes[name][0],"timed an incomplete solve");
            }
        }
        for(const name of names){
            const samples=timing[name];
            if(samples.length){
                rows[name].ms=samples;
                const sorted=samples.slice().sort((x,y)=>x-y);
                rows[name].medianMs=round((sorted[(batches-1)>>1]+sorted[batches>>1])/2);
            }
        }
        // A light edit must discard old light immediately. Verify that even
        // four full-quality transfers can converge at a stationary camera.
        await select("four");
        const edits=[];
        for(const colour of ["amber","cyan","off"]){
            set("lamp",colour);
            const first=e.lightingStats();
            check(first.surfaceCache.relit&&!first.radiosity.visible,"stale lamp transfer");
            const steps=await select("four");
            check(steps>0&&e.lightingStats().radiosity.visible===4,"lamp did not settle");
            edits.push({colour,steps});
        }
        let links;
        if(gpu){
            await select("twice");
            set("links",true);
            let steps=1;
            while(!e.lightingStats().transportLinks.ready){
                check(++steps<=32,"ray hit cache failed to populate");
                film.draw(0);
                if(steps%8===0)await fence();
            }
            const cached=e.lightingStats().transportLinks;
            const immediate=[];
            for(const colour of ["amber","cyan","off"]){
                set("lamp",colour);
                const {radiosity:r,transportLinks:l,surfaceCache:c}=e.lightingStats();
                check(c.relit&&r.visible===2&&l.ready&&l.generation===cached.generation&&l.iterations===2,
                    "expected two complete transfers on the frame of the lamp edit");
                immediate.push({colour,lookups:l.lookups});
            }
            await reset();
            const replay=diff(pictures.twice,sample().data);
            check(replay.max===0,"cached replay changed settled pixels "+JSON.stringify(replay));
            links={steps,bytes:cached.allocatedBytes,immediate,replay};
            set("links",false);
            check(!e.lightingStats().transportLinks.allocatedBytes,"link storage retained");
        }
        await fence();
        check(film.time===t,"clock advanced");
        return {profile,backend,device:e.device.name,shot,width,height,position,time:t,rows,edits,links};
    })();
}
try{
    const url=await tour(),errors=[];
    mkdirSync(arg.out,{recursive:true});
    const args=["--enable-unsafe-webgpu","--enable-gpu","--use-angle=vulkan","--enable-features=Vulkan",
        "--ignore-gpu-blocklist","--disable-dev-shm-usage",...(arg.software?
            ["--enable-unsafe-swiftshader","--use-vulkan=swiftshader","--use-webgpu-adapter=swiftshader"]:
            ["--use-vulkan=native"])];
    browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,args});
    const results={browser:browser.version(),frames,batches,views:[]};
    for(const profile of profiles)for(const shot of shots)for(const backend of backends){
        const height=Math.round(width*(shot==="freight"?15/32:9/16)/2)*2;
        const p=await browser.newPage({viewport:{width,height},reducedMotion:"reduce"});
        p.setDefaultTimeout(120000);
        p.on("pageerror",err=>errors.push(String(err)));
        p.on("console",m=>{if(m.type()==="error")errors.push(m.text())});
        url.search=new URLSearchParams({capture:"",backend,quality:profile,
            ...shot==="freight"?{}:{camera:shot==="street"?"1":"2",light:"day"}});
        await p.goto(url.href,{waitUntil:"domcontentloaded"});
        await p.waitForFunction(()=>window.film||document.querySelector("#progress")?.hidden);
        assert.deepEqual(errors,[]);
        const result=await p.evaluate(measure,{backend,profile,width,height,frames,batches,shot,png:arg.png,software:arg.software});
        for(const [name,row] of Object.entries(result.rows)){
            if(row.image){
                const file=join(arg.out,[profile,backend,shot,name].join("-")+".png");
                writeFileSync(file,Buffer.from(row.image,"base64"));
                delete row.image;
            }
            console.log(profile,backend,shot,name,row.transfers,row.delta.mae,row.delta.changedPct,row.medianMs||"-");
        }
        results.views.push(result);
        assert.deepEqual(errors,[]);
        writeFileSync(join(arg.out,"transfer.json"),JSON.stringify(results,null,2)+"\n");
        await p.close();
    }
}finally{
    try{await browser?.close()}finally{server?.kill()}
}
