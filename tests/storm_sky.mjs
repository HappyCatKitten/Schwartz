// node tests/storm_sky.mjs [--hardware] [--extended] [--save=folder] [--benchmark]
import assert from "node:assert/strict";
import {execFileSync} from "node:child_process";
import {mkdirSync,mkdtempSync,rmSync,writeFileSync} from "node:fs";
import {tmpdir} from "node:os";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";
import {readFrame} from "./webgpu_web.mjs";

const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const root=fileURLToPath(new URL("../",import.meta.url));
const hardware=process.argv.includes("--hardware");
const extended=process.argv.includes("--extended");
const measure=process.argv.includes("--benchmark");
const save=process.argv.find(arg=>arg.startsWith("--save="))?.slice(7);
const scratch=mkdtempSync(join(tmpdir(),"schwartz-storm-"));

function build(){
    const extra=extended?",surfaces,instancing,canopy,contact_shadows,shadow_pages,rect_lights,skies,reflection_maps,probes,cinematic,volumetrics,transmission":"";
    for(const name of ["weather","storm_sky"]){
        const modules="webgpu,"+name+",ocean,bloom,taa,profiling"+extra;
        execFileSync(PYTHON||"python3",["build.py","--modules",modules,"--compact","--sdk-only",
            "--sdk",join(scratch,name+".mjs")],{cwd:root,stdio:"inherit"});
    }
}

async function verify({hardware,save}){
    const sky=await import("/storm_sky.mjs"),plain=await import("/weather.mjs");
    const width=save?1280:hardware?640:320,height=width*9/16;
    const check=(ok,message)=>{if(!ok)throw Error(message)};
    const presets=[
        // Cloud amount, rain, ground mist, sun elevation and power.
        [.38,0,0,21,5.5],[.58,0,.03,28,5.1],[.64,0,.58,32,1.8],
        [.73,.22,.21,24,2.7],[.86,.35,.15,18,1.2],[.96,.49,.21,18,1.8]
    ];
    const names=["clear","cloudy","fog","rain","storm","heavy"];
    const errors=[],photos={};
    function conditions(e,index){
        const [clouds,rain,mist,elevation,power]=presets[index];
        Object.assign(e.settings,{2:-21,3:elevation,4:power,5:0,6:.72,7:index===2?.016:.0028,
            8:210,9:4,10:.71,11:.53,12:-.47,13:1.10,14:1.03,15:.23,16:.25,17:0,18:0,19:0,
            28:index>3?.81:1,29:index>3?.24:.74,30:0,31:.24,32:.04,33:.23,34:.31,37:0,38:3,39:0});
        e.updateSettings();
        e.setWeather({clouds,rain,mist,wind:[0,0],wetness:0});
        e.camera=[0,6.45,8,0,.13,56];
    }
    function mean(a,b,region=[0,0,1,1]){
        const bounds=region.map((x,i)=>Math.floor(x*(i%2?height:width)));
        let total=0,pixels=0;
        for(let y=bounds[1];y<bounds[3];y++)for(let x=bounds[0];x<bounds[2];x++){
            const start=(x+y*width)*4;
            for(let k=start;k<start+3;k++)total+=b?Math.abs(a[k]-b[k]):a[k];
            pixels++;
        }
        return total/(pixels*3);
    }
    async function render(e,name=null,reset=true){
        if(reset){e.api.rewind_effects();e.reset=true;}
        const n=name&&save?8:1;
        e.taa=n>1;
        for(let i=0;i<n;i++)e.draw(0);
        const rgba=await window.readFrame(e);
        const {gl,error}=e.device;
        check(!error&&!errors.length&&(!gl||!gl.getError()),error?.message||errors[0]||"GL error");
        if(save&&name&&e.backend==="webgpu"){
            const c=Object.assign(document.createElement("canvas"),{width,height});
            c.getContext("2d").putImageData(new ImageData(new Uint8ClampedArray(rgba.buffer),width,height),0,0);
            photos[name]=c.toDataURL("image/png").split(",")[1];
        }
        return rgba;
    }
    const results={},top=[0,0,1,.53];
    let reference;
    for(const backend of ["webgpu","webgl2"]){
        async function create(sdk){
            const canvas=Object.assign(document.createElement("canvas"),{width,height});
            const e=await sdk.createEngine(canvas,0,{backend});
            check(e.backend===backend&&(!hardware||!(/swiftshader|llvmpipe/i.test(e.device.name)||
                e.device.gpu?.adapterInfo?.isFallbackAdapter)),"Unexpected renderer "+e.device.name);
            e.device.gpu?.addEventListener("uncapturederror",event=>errors.push(event.error.message));
            e.quality=3;e.actors=[];e.updateActors();conditions(e,0);
            e.setWeather({clouds:0,rain:.24});
            return e;
        }
        const stock=await create(plain);
        let baseline;
        try{
            check(!stock.setLightning&&!stock.api.set_lightning,"Unexpected opt-in API");
            baseline=await render(stock);
        }finally{stock.dispose()}
        const e=await create(sky);
        const report=results[backend]={device:e.device.name};
        try{
            check(e.modules.includes("storm_sky"),"Module missing");
            const neutral=await render(e);
            report.off=mean(neutral,baseline);
            check(report.off<.1,"Zero coverage changed weather "+report.off);
            for(const bad of [{azimuth:0,age:-.01},{age:0},{azimuth:NaN,age:1},
                {azimuth:0,age:.05,strength:1.01},false]){
                let threw=false;
                try{e.setLightning(bad)}catch{threw=true}
                check(threw,"Invalid lightning sample accepted");
            }
            const frames=[];
            for(const i of [0,1,2,3,4,5]){
                conditions(e,i);
                frames.push(await render(e,names[i]));
            }
            const clear=frames[0],heavy=frames[5];
            report.brightness=frames.map(image=>mean(image,null,top));
            check(report.brightness[5]<report.brightness[0]*.78,"Sky stayed bright in storm");
            check(mean(clear,frames[1],top)>3,"Missing cloud coverage control");
            const strike=(azimuth,age=.04,strength=1)=>e.setLightning({azimuth,age,strength});
            strike(11);
            const lit=await render(e,"lightning");
            strike(-24);
            const west=await render(e,"west");
            const right=[.54,.20,.68,.59],left=[.17,.20,.34,.59],sea=[.53,.67,.68,.91];
            report.bolt=mean(heavy,lit,right);
            report.water=mean(heavy,lit,sea);
            check(report.bolt>12&&report.water>3,"Discharge or reflection missing "+JSON.stringify(report));
            check(mean(heavy,west,left)>mean(heavy,lit,left)*1.5&&report.bolt>mean(heavy,west,right)*1.5,
                "Strike bearing ignored");
            if(reference){
                results.crossApi=[mean(clear,reference[0],top),mean(lit,reference[1],top)];
                check(results.crossApi.every(x=>x<3),"Backend mismatch "+JSON.stringify(results.crossApi));
            }else reference=[clear,lit];
            strike(11,1.25);
            const expired=await render(e,"expired");
            check(mean(heavy,expired)<.3,"Expired stroke persisted");
            strike(11,.04,0);
            check(mean(expired,await render(e,"zero"))<1.5,"Zero strength failed");
            e.setLightning(null);
            conditions(e,0);
            e.setWeather({wind:[17,4]});
            const start=await render(e);
            for(let i=0;i<5;i++)e.draw(.1);
            const drift=await render(e,null,false);
            report.wind=mean(start,drift,top);
            check(report.wind>.25&&mean(start,await render(e))<.1,"Wind drift or rewind failed");
            conditions(e,5);
            for(const q of [0,1,2]){
                e.quality=q;
                const resting=await render(e);
                strike(11,.04);
                const pulse=await render(e,null,false);
                const fresh=await render(e);
                e.setLightning(null);
                const ended=await render(e,null,false);
                check(mean(resting,pulse,sea)>2,"Missing water flash Q"+q);
                check(mean(fresh,pulse,sea)<1,"Stale sky at onset Q"+q);
                check(mean(resting,ended,sea)<1,"Stale water flash Q"+q);
            }
        }finally{e.dispose()}
    }
    return {results,photos};
}

// Median of five alternating batches. Each telemetry row reports GPU
// frame, mirrored lighting, main lighting, resolve and CPU submission in ms.
async function benchmark(){
    const players=[];
    for(const sdk of ["weather","storm_sky"]){
        const {createEngine}=await import("/"+sdk+".mjs");
        const canvas=Object.assign(document.createElement("canvas"),{width:1280,height:720});
        const e=await createEngine(canvas,0,{backend:"webgpu"});
        if(/swiftshader|llvmpipe/i.test(e.device.name))throw Error("Hardware required");
        console.log(e.backend,e.device.name);
        e.actors=[];e.updateActors();e.taa=true;
        players.push(e);
    }
    function setup(e,mode,q,width){
        e.canvas.width=width;e.canvas.height=width*9/16;e.quality=q;
        const clouds=mode==="clear"?0:mode==="sun"?.38:.96;
        const rain=clouds>.9?.49:0;
        Object.assign(e.settings,{2:-21,3:21,4:rain?1.8:5.5,5:0,6:.72,7:.0028,8:210,9:4,10:.71,
            11:.53,12:-.47,13:1.10,14:1.03,15:.23,16:.25,17:0,18:0,19:0,28:rain?.81:1,
            29:rain?.24:.74,30:0,31:.24,32:.04,33:.23,34:.31,37:0,38:3,39:0});
        e.updateSettings();e.setWeather({clouds,rain,mist:rain?.21:0,wind:[8,2],wetness:0});
        e.setLightning?.(mode==="bolt"?{azimuth:11,age:.04}:null);
        e.camera=[0,6.45,8,0,.13,56];e.reset=true;
    }
    async function batch(e,count){
        const d=e.device,gpu=d.gpu;
        if(!gpu.features.has("timestamp-query"))throw Error("Timestamp query support required");
        const passes=["mirrorLighting","lighting","resolve"];
        const querySet=gpu.createQuerySet({type:"timestamp",count:count*8}),size=count*64;
        const result=gpu.createBuffer({size,usage:GPUBufferUsage.QUERY_RESOLVE|GPUBufferUsage.COPY_SRC});
        const read=gpu.createBuffer({size,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
        let k=0,first=true;
        d.profileTimer={
            stamp(pass){
                const s={querySet},idx=passes.indexOf(pass.label);
                if(first){first=false;s.beginningOfPassWriteIndex=k;}
                if(idx!==-1){s.beginningOfPassWriteIndex=k+1+2*idx;s.endOfPassWriteIndex=k+2+2*idx;}
                if(pass.label==="present")s.endOfPassWriteIndex=k+7;
                if("beginningOfPassWriteIndex" in s||"endOfPassWriteIndex" in s)pass.timestampWrites=s;
            },
            resolve(enc){
                k+=8;first=true;
                if(k!==count*8)return;
                enc.resolveQuerySet(querySet,0,k,result,0);enc.copyBufferToBuffer(result,0,read,0,size);
            }
        };
        try{
            const start=performance.now();
            for(let i=0;i<count;i++)e.draw(.016);
            const submitted=performance.now();
            if(k!==count*8)throw Error("No GPU timer");
            await read.mapAsync(GPUMapMode.READ);
            if(d.error)throw Error(d.error.message);
            const ticks=new BigUint64Array(read.getMappedRange());
            const m=[0,0,0,0];
            for(let i=0;i<ticks.length;i+=8){
                // Low quality can reuse a previous mirror. WebGPU resolves
                // the corresponding unwritten pair to zero in those frames.
                const order=!ticks[i+1]&&!ticks[i+2]?[0,3,4,5,6,7]:[0,1,2,3,4,5,6,7];
                let prior=0n;
                for(const j of order){
                    if(!ticks[i+j]||ticks[i+j]<prior)throw Error("Invalid GPU timestamp sequence");
                    prior=ticks[i+j];
                }
                m[0]+=Number(ticks[i+7]-ticks[i]);
                for(let j=1;j<=3;j++)m[j]+=Number(ticks[i+2*j]-ticks[i+2*j-1]);
            }
            return [...m.map(x=>x/count/1e6),(submitted-start)/count];
        }finally{d.profileTimer=null;querySet.destroy();result.destroy();read.destroy()}
    }
    for(const [mode,q,w] of [
        ["clear",3,1280],["sun",3,1280],["storm",3,1280],["bolt",3,1280],["sun",2,1280],["sun",1,1280],
        ["sun",3,1920],["storm",3,1920],["bolt",3,1920],["sun",2,1920]
    ]){
        const values=[[],[]];
        for(const e of players){
            setup(e,mode,q,w);
            for(let f=0;f<8;f++)e.draw(.016);
            await e.device.gpu.queue.onSubmittedWorkDone();
        }
        for(let i=0;i<5;i++)for(const idx of [i&1,1-(i&1)])values[idx].push(await batch(players[idx],9));
        const median=series=>series.sort((a,b)=>a-b)[series.length>>1];
        const data=values.map(batch=>batch[0].map((_,i)=>+median(batch.map(row=>row[i])).toFixed(3)));
        console.log(JSON.stringify({mode,q,w,weather:data[0],sky:data[1]}));
    }
    for(const e of players)e.dispose();
}

async function run(){
    build();
    const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
        args:["--enable-gpu","--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-features=Vulkan",
            ...(hardware?["--use-angle=vulkan","--use-vulkan=native"]:
                ["--use-angle=swiftshader","--use-vulkan=swiftshader","--enable-unsafe-swiftshader"])]});
    try{
        const page=await browser.newPage();
        page.on("console",m=>console.log(m.type(),m.text().slice(0,800)));
        await page.route("http://127.0.0.1/**",r=>{
            const name=new URL(r.request().url()).pathname.slice(1);
            return ["weather.mjs","storm_sky.mjs"].includes(name)?
                r.fulfill({contentType:"text/javascript",path:join(scratch,name)}):
                r.fulfill({contentType:"text/html",body:"<html/>"});
        });
        await page.goto("http://127.0.0.1/");
        await page.addScriptTag({content:"function check(ok,msg){if(!ok)throw Error(msg)}\n"+readFrame.toString()});
        const {results,photos}=await page.evaluate(verify,{hardware,save:!!save});
        console.log(JSON.stringify(results));
        if(save){
            mkdirSync(save,{recursive:true});
            for(const [key,value] of Object.entries(photos))
                writeFileSync(join(save,key+".png"),Buffer.from(value,"base64"));
        }
        if(measure)await page.evaluate(benchmark);
    }finally{await browser.close()}
}
try{
    if(measure)assert(hardware,"Use --hardware for timing");
    await run();
}finally{rmSync(scratch,{force:true,recursive:true})}
