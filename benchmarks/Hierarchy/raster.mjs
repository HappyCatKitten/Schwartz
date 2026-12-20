#!/usr/bin/env node
import {execFileSync} from "node:child_process";
import {createHash,randomUUID} from "node:crypto";
import {existsSync,mkdirSync,mkdtempSync,readFileSync,rmSync,writeFileSync} from "node:fs";
import {tmpdir} from "node:os";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";
import {parseArgs} from "node:util";
import {png} from "../../tests/showcase/rgba.mjs";
import {buildSurfaceFixture} from "../../tests/surface_fixture.mjs";
import {chooseRaster} from "../../web/raster-policy.mjs";

const root=fileURLToPath(new URL("../../",import.meta.url));
const {values:args}=parseArgs({options:{
    hardware:{type:"boolean"},quick:{type:"boolean"},sdk:{type:"string"},leaves:{type:"string"},
    out:{type:"string"},reference:{type:"string"}
}});
if(!args.out||existsSync(args.out))throw Error("Choose a new --out directory.");
const {CHROME_BIN,SCHWARTZ_PLAYWRIGHT,PYTHON="python3"}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const hardware=!!args.hardware,quick=!!args.quick;
const out=resolve(args.out),temp=mkdtempSync(join(tmpdir(),"raster-"));
const hash=b=>createHash("sha256").update(b).digest("hex");
const file=path=>join(root,path);

// A deterministic compound leaf. The C plane provides the alpha test,
// and the A and B planes drive the real material and canopy evaluation.
function foliage(){
    const n=256,planes=Array.from({length:3},()=>Buffer.alloc(n*n*4));
    for(let y=0;y<n;y++)for(let x=0;x<n;x++){
        const u=(x+.5)/n,v=(y+.5)/n;
        let inside=false,rib=0,height=0;
        for(let branch=0;branch<3;branch++){
            const t=v*1.11-.08;
            const side=u-(branch+.5)/3-.045*Math.sin(t*3.1+branch);
            if(t>0&&t<.96&&Math.abs(side)<.0045*(1.15-t)){inside=true;rib=1;}
            for(const sign of [-1,1])for(let row=0;row<8;row++){
                const w=side*sign/(.152-.006*row);
                if(w<0||w>1)continue;
                const z=t-(.03+.111*row+.025*sign)-.112*w-.045*w*w;
                const radius=.058*Math.sin(Math.PI*w)**.62;
                if(Math.abs(z)<radius){
                    inside=true;
                    height=Math.max(height,1-Math.abs(z)/radius);
                    rib=Math.max(rib,Math.abs(z)<.003?1:0);
                }
            }
        }
        const i=(y*n+x)*4;
        const shade=height*.6+.22*rib+.18*Math.sin(v*18)**2;
        planes[0].set([38+78*shade,89+106*shade,55+24*shade,244],i);
        planes[1].set([127+22*height,126+16*rib,148,0],i);
        planes[2].set([0,0,0,inside?255:0],i);
    }
    const route={};
    for(const [i,name] of [..."abc"].entries()){
        const path=join(temp,name+".png");
        writeFileSync(path,png(planes[i],n,n));route["/"+name+".png"]=path;
    }
    return route;
}
const compile=(given,name,flags)=>{
    if(given)return resolve(given);
    const path=join(temp,name+".mjs");
    execFileSync(PYTHON,["build.py",...flags,"--sdk-only","--compact","--sdk",path],{cwd:root,stdio:"inherit"});
    return path;
};

try{
    const wind=compile(args.sdk,"wind",["--game","games/windward/game.toml","--modules",
        "microtriangles,profiling,upscale,textures,texture_stream,shadows"]);
    const leaves=compile(args.leaves,"leaves",["--modules","microtriangles,profiling,levels,canopy,instancing,upscale,shadows"]);
    buildSurfaceFixture(root,temp);
    const leafRoutes={"/test.scw":join(temp,"test.scw"),"/slot.scmesh":join(temp,"pages/slot-000.scmesh"),...foliage()};
    const common={"/run.mjs":file("benchmarks/Hierarchy/raster-run.mjs"),
        "/readback.mjs":file("tests/visibility_readback.mjs"),"/policy.mjs":file("web/raster-policy.mjs")};
    const reference=args.reference?JSON.parse(readFileSync(args.reference)).runs:null;
    const runs=[],shots={},builds={};
    const launches=hardware&&!quick?3:1;
    mkdirSync(out,{recursive:true});
    for(let i=0;i<launches;i++){
        const launch=randomUUID();
        const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
            args:["--enable-gpu","--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-features=Vulkan",
                ...(hardware?["--use-angle=vulkan","--use-vulkan=native"]:["--use-angle=swiftshader",
                    "--enable-unsafe-swiftshader","--use-vulkan=swiftshader","--use-webgpu-adapter=swiftshader"])]});
        try{
            for(const cutout of [false,true]){
                const family=cutout?"foliage":"opaque";
                const routes={...common,"/sdk.mjs":cutout?leaves:wind,...(cutout?leafRoutes:{})};
                const hashes=Object.fromEntries(Object.entries(routes).map(([name,path])=>[name,hash(readFileSync(path))]));
                const build=hash(JSON.stringify(hashes));
                builds[family]={hashes,build};
                const page=await browser.newPage();
                const errors=[];
                page.on("pageerror",error=>errors.push(error.message));
                await page.route("**/*",route=>{
                    const url=new URL(route.request().url()),path=url.pathname;
                    if(url.origin!=="http://127.0.0.1")return route.abort();
                    if(path==="/")return route.fulfill({contentType:"text/html",body:"<html/>"});
                    if(!Object.hasOwn(routes,path))return route.abort();
                    return route.fulfill({path:routes[path],contentType:path.endsWith(".mjs")?
                        "text/javascript":"application/octet-stream"});
                });
                await page.goto("http://127.0.0.1/");
                const result=await page.evaluate(async opts=>(await import("/run.mjs")).run(opts),
                    {hardware,quick,cutout,build,browser:browser.version(),launch,save:i===0,reference});
                if(errors.length)throw Error(errors.join("\n"));
                builds[family].modules=result.modules;
                await page.close();
                runs.push(...result.results);
                for(const [name,data] of Object.entries(result.frames)){
                    const bytes=png(Buffer.from(data,"base64"),768,432);
                    writeFileSync(join(out,name+".png"),bytes);
                    shots[name]={path:name+".png",sha256:hash(bytes)};
                }
                console.log(result.adapter,family,i+1,result.results.map(r=>r.workload+(r.correct?"":"!")).join(" "));
            }
        }finally{await browser.close();}
    }
    const measured={};
    for(const name of new Set(runs.map(r=>r.workload))){
        const series=runs.filter(r=>r.workload===name);
        const decision=chooseRaster(series,series[0]);
        const median=values=>{
            const v=values.toSorted((a,b)=>a-b);
            return (v[v.length>>1]+v[(v.length-1)>>1])/2;
        };
        const wallMs={};
        for(const sample of series[0].rounds[0]??[]){
            wallMs[sample.mode]=median(series.map(row=>median(row.rounds.map(round=>
                round.find(s=>s.mode===sample.mode).wallMs))));
        }
        measured[name]={...decision,wallMs};
        console.log(name,decision.mode,...Object.values(wallMs).map(x=>x.toFixed(3)));
    }
    const report={version:1,hardware,quick,launches,builds,shots,measured,runs};
    writeFileSync(join(out,"raster.json"),JSON.stringify(report,null,2)+"\n");
    if(runs.some(r=>!r.correct))throw Error("Output mismatch. See raster.json for rejected cases.");
}finally{rmSync(temp,{recursive:true,force:true});}
