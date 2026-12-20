// Build --modules triangle_trace or triangle_trace,surface_cache,levels
// and run node tests/showcase/ray_lifecycle.mjs file.mjs [--hardware].
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {resolve} from "node:path";
import {pathToFileURL} from "node:url";

const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const hardware=process.argv.includes("--hardware");
const sdk=readFileSync(process.argv[2]);
const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
    args:["--enable-gpu","--enable-unsafe-webgpu","--ignore-gpu-blocklist",
        "--enable-features=Vulkan","--disable-dev-shm-usage","--disable-gpu-shader-disk-cache",
        ...(hardware?["--use-angle=vulkan","--use-vulkan=native"]:
            ["--use-angle=swiftshader","--use-vulkan=swiftshader","--enable-unsafe-swiftshader"])]});
try{
    for(const backend of ["webgpu","webgl2"]){
        const page=await browser.newPage(),errors=[];
        page.on("pageerror",error=>errors.push(String(error.message)));
        page.on("console",m=>{if(m.type()==="error")errors.push(m.text())});
        await page.route("**/*",route=>{
            const {origin,pathname}=new URL(route.request().url());
            if(origin!=="http://localhost")return route.abort();
            if(pathname==="/sdk.mjs")return route.fulfill({contentType:"text/javascript",body:sdk});
            return route.fulfill({contentType:"text/html",body:"<!doctype html>"});
        });
        await page.goto("http://localhost/");
        const result=await page.evaluate(async({backend,hardware})=>{
            const {createEngine}=await import("/sdk.mjs");
            const e=await createEngine(document.createElement("canvas"),0,{backend});
            const check=(ok,name)=>{if(!ok)throw new Error(name)};
            const rejects=async fn=>{try{await fn()}catch{return}throw new Error("Expected failure")};
            const vertices=id=>new Float32Array([-1,-1,1,id,1,-1,1,id,0,1,1,id,1,1,1,0]);
            const ray=new Float32Array([0,0,0,0,0,0,1,1]);
            const {name,gpu}=e.device;
            check(e.backend===backend&&(!hardware||!(/swiftshader|llvmpipe|lavapipe/i.test(name))),name);
            const errors=[];
            gpu?.addEventListener("uncapturederror",event=>errors.push(event.error.message));
            check(e.traceStats().bytes===16&&Object.isFrozen(e.traceStats()),"initial state");
            // Keep the first pipeline creation in flight across two replacements
            // and mutate the user's arrays immediately after submission.
            const records=vertices(22),rays=ray.slice();
            const one=e.setTraceGeometry(records);
            const a=e.traceRays(rays);
            records[3]=43;rays[0]=100;
            const two=e.setTraceGeometry(vertices(33));
            const b=e.traceRays(ray);
            e.setTraceGeometry(null);
            const [ha,hb,hc]=await Promise.all([a,b,e.traceRays(ray)]);
            check(one!==two&&ha[7]===22&&hb[7]===33&&hc[3]===-1,"snapshot lifetime");
            check((await e.traceRays(new Float32Array(0))).length===0,"empty batch");
            const memory=e.buffer(16);
            memory.set(vertices(14));
            e.setTraceGeometry(memory);
            const src=e.buffer(8);
            src.set(ray);
            check((await e.traceRays(src))[7]===14,"Wasm aliases");
            await rejects(()=>e.setTraceGeometry(new Float64Array(16)));
            await rejects(()=>e.traceRays(new Float64Array(8)));
            if(e.modules.includes("levels"))await rejects(()=>e.loadLevel(new Uint8Array(41)));
            for(const n of [63,64,65,131072]){
                const rays=new Float32Array(8*n);
                for(let i=0;i<n;i++)rays.set(ray,i*8);
                rays[8*(n-1)]=32;
                const hits=await e.traceRays(rays);
                check(hits.length===12*n&&hits[7]===14&&hits.at(-9)===-1,"dispatch boundary "+n);
                for(let i=0;i<n-1;i++)check(hits[i*12+7]===14,"incomplete batch at "+i);
            }
            e.setTraceGeometry(null);
            if(gpu)await gpu.queue.onSubmittedWorkDone();
            check(!e.device.error&&errors.length===0,errors.join(" / ")||String(e.device.error));
            e.dispose();
            e.dispose();
            await rejects(()=>e.traceRays(ray));
            await rejects(()=>e.setTraceGeometry(null));
            await rejects(()=>e.traceStats());
            return {backend,name};
        },{backend,hardware});
        await page.close();
        assert.deepEqual(errors,[]);
        console.log("PASS",result.backend,result.name,"pending replacement, aliases, failed edits, batch limits, disposal");
    }
}finally{await browser.close()}
