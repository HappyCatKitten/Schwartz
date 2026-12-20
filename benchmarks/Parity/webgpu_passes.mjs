#!/usr/bin/env node
// Replay a trusted hosted game independent of cadence tests. No renderer build.
import assert from "node:assert/strict";
import {createHash} from "node:crypto";
import {execFileSync, spawn} from "node:child_process";
import {existsSync, readFileSync, writeFileSync} from "node:fs";
import {join, resolve} from "node:path";
import {fileURLToPath, pathToFileURL} from "node:url";
import {parseArgs} from "node:util";
import {fold, negotiate, observe} from "./pass_observer.mjs";

const {values:arg} = parseArgs({options:{
    site:{type:"string"}, root:{type:"string"}, out:{type:"string"}, route:{type:"string"},
    start:{type:"string"}, stop:{type:"string"}, width:{type:"string"}, warmup:{type:"string"},
    "counts-only":{type:"boolean"}, control:{type:"boolean"}, reference:{type:"string"}
}});
const root = arg.root ? resolve(arg.root) : fileURLToPath(new URL("../../", import.meta.url));
const site = resolve(arg.site || "dist/site/scenes/lower-sector");
const route = arg.route || "street", w = Number(arg.width ?? 1920), h = w*9/16;
const start = Number(arg.start ?? 0), stop = Number(arg.stop ?? 1200), warmup = Number(arg.warmup ?? 32);
assert(["street","bridge"].includes(route));
assert(Number.isInteger(w) && w >= 320 && w <= 4096 && w%32 === 0);
assert(Number.isInteger(start) && Number.isInteger(stop) && start >= 0 && start < stop && stop <= 1200);
assert(Number.isInteger(warmup) && warmup >= 0 && warmup <= 300);
assert(arg.out && !existsSync(arg.out), "Provide a new file via --out");
assert(!arg.control || !arg["counts-only"], "Run the unmodified control and count tests separately");
const mode = arg.control ? "control" : arg["counts-only"] ? "counts" : "timestamps";
const reference = arg.reference ? JSON.parse(readFileSync(arg.reference,"utf8")) : null;
if (reference) {
    assert.equal(reference.mode,"control","Use a report captured with --control");
    assert.notEqual(mode,"control");
}
const py = process.env.PYTHON || "python3";
const routeData = execFileSync(py, [join(root,"benchmarks/Parity/route.py"),route]);
const sequence = JSON.parse(routeData);
assert.equal(sequence.frames.length,1200);
assert.equal(sequence.fps,60);
const hash = data => createHash("sha256").update(data).digest("hex");
const indexSha256 = hash(readFileSync(join(site,"index.html")));
const {chromium} = await import(process.env.SCHWARTZ_PLAYWRIGHT ?
    pathToFileURL(resolve(process.env.SCHWARTZ_PLAYWRIGHT)).href : "playwright");
const flags = ["--enable-unsafe-webgpu", "--ignore-gpu-blocklist", "--enable-gpu",
    "--use-angle=vulkan", "--enable-features=Vulkan", "--disable-dev-shm-usage",
    "--use-vulkan=native", "--disable-gpu-shader-disk-cache"];

// Same camera, temporal reset and lamp semantics as replay.mjs. Validate the
// submitted camera against route.py every frame and keep a raw end-image hash.
async function play({sequence, w, h, start, stop, warmup, mode}) {
    const ensure = (ok, msg) => {if (!ok) throw Error(msg)};
    const {readFrame} = await import("/read.mjs");
    const {film:player} = window;
    ensure(player, "Failed to start player");
    const e = player.e, d = e.device, gpu = d.gpu;
    ensure(e.backend === "webgpu" && e.quality === 3 && player.mode === 1,
        "Expected WebGPU and the Full daylight player");
    ensure(!/swiftshader|llvmpipe|lavapipe|software raster/i.test(d.name) &&
        !gpu.adapterInfo?.isFallbackAdapter, "Hardware adapter required");
    e.canvas.width = w;
    e.canvas.height = h;
    e.taa = true;
    player.seek(0);
    ensure(e.camera.every((x,j)=>Math.abs(x-sequence.frames[0].camera[j])<1e-5), "Wrong first camera");
    ensure(Math.abs(e.settings[4]-16.5)<.001, "Expected daytime sunlight");
    const power = .055 * e.settings[4] / .013689816424814375;
    const row = e.createActor(15,sequence.lamp);
    row[2]=4;
    row.splice(12,3,...[.09,.65,1].map(Math.sqrt));
    row[17]=0;
    row[27]=3.85;
    e.addActor(row);
    e.updateActors();
    e.api.rewind_effects();
    e.reset=true;
    for (let i=0;i<warmup;i++) {
        e.draw(0);
        if (i%8===7) await gpu.queue.onSubmittedWorkDone();
    }
    await gpu.queue.onSubmittedWorkDone();
    const meter = mode === "control" ? null : window.passObserve(gpu,mode==="timestamps");
    const report = meter && window.foldPasses();
    const status = !meter ? "control" : mode==="counts" ? "disabled" :
        meter.enabled ? "enabled" :
        window.passDevice.supported===false ? "not-advertised" : "unavailable";
    let active=false, pixels, draws=0, triangles=0, logicalPasses=0;
    const batch = [];
    async function drain() {
        await gpu.queue.onSubmittedWorkDone();
        ensure(!d.error,String(d.error));
        if (meter) {
            await meter.drain();
            for (const passes of batch) report.frame(passes);
            batch.length=0;
        }
    }
    try {
        for (let i=0;i<stop;i++) {
            const s=sequence.frames[i];
            if (active !== !!s.light) {
                active=!!s.light;
                row[17]=active ? power : 0;
                e.updateActors();
            }
            e.camera=s.camera;
            e.reset=s.cut;
            const fire=()=>e.draw(i === 0 ? 0 : 1/sequence.fps);
            if (meter && i>=start) batch.push(meter.issue(batch.length,fire));
            else fire();
            const a=e.stats;
            ensure(a[6]===w && a[7]===h && a[1]>0 && a[15]===0,"Bad frame "+i);
            ensure(s.camera.every((v,j)=>a[j+8]===Math.fround(v)),"Camera diverged at "+i);
            if (i>=start) {
                draws+=a[0];
                triangles+=a[1];
                logicalPasses+=a[5];
            }
            if (i===stop-1) {
                // Outside the instrumented encoder. The last image is checked
                // against an optional control run with no hooks whatsoever.
                pixels=await readFrame(e);
            }
            if (i%4===3 || i===stop-1) await drain();
        }
        let lo=255,hi=0;
        for (let i=0;i<pixels.length;i+=64) {
            const y=(pixels[i]+pixels[i+1]+pixels[i+2])/3;
            lo=Math.min(lo,y);hi=Math.max(hi,y);
        }
        ensure(hi-lo>20,"Uniform swapchain image");
        const digest=await crypto.subtle.digest("SHA-256",pixels);
        const imageSha256=Array.from(new Uint8Array(digest),n=>n.toString(16).padStart(2,"0")).join("");
        const passData=report?.finish() || null;
        ensure(!passData || passData.count.frames===stop-start,"Lost frame");
        return {backend:e.backend,adapter:d.name,quality:e.quality,taa:e.taa,
            timestamps:{...window.passDevice,status,active:meter?.enabled??false},
            engine:{draws,triangles,logicalPasses},imageSha256,passData};
    } finally { meter?.close() }
}

const server = spawn(py,[join(root,"tools/serve.py"),site,"--port","0"],{stdio:["ignore","pipe","ignore"]});
let browser;
try {
    const origin=await new Promise((ok,no)=>{
        server.stdout.on("data",s=>{
            const url=String(s).match(/http:\/\/[^\s]+/);
            if (url) ok(new URL(url[0]).origin);
        });
        server.once("error",no);
        server.once("exit",()=>no(Error("Failed to start loopback server")));
    });
    browser=await chromium.launch({executablePath:process.env.CHROME_BIN,headless:true,args:flags});
    const p=await browser.newPage({viewport:{width:w,height:h},reducedMotion:"reduce"});
    p.setDefaultTimeout(90000);
    const errors=[];
    p.on("pageerror",err=>errors.push(String(err)));
    await p.route("**/*",r=>{
        const url=new URL(r.request().url());
        if (url.origin===origin && url.pathname==="/read.mjs")
            return r.fulfill({path:join(root,"tests/webgpu_web.mjs"),contentType:"text/javascript"});
        return url.origin===origin||["data:","blob:"].includes(url.protocol)?r.continue():r.abort();
    });
    if (mode!=="control") await p.addInitScript({content:
        "window.passObserve="+observe.toString()+";window.foldPasses="+fold.toString()+
        ";("+negotiate.toString()+")("+(mode==="timestamps")+");"});
    const url=new URL(origin);
    url.search=new URLSearchParams({capture:"",backend:"webgpu",quality:"full",
        camera:route==="street"?1:2,light:"day"});
    await p.goto(url.href,{waitUntil:"domcontentloaded"});
    await p.waitForFunction(()=>window.film||document.querySelector("#progress")?.hidden);
    assert.deepEqual(errors,[]);
    const stats=await p.evaluate(play,{sequence,w,h,start,stop,warmup,mode});
    assert.deepEqual(errors,[]);
    const result={schema:1,mode,route,width:w,height:h,start,stop,warmup,indexSha256,
        routeSha256:hash(routeData),browser:browser.version(),flags,...stats,
        readback:"GPU texture RGBA8",scope:"Measured WebGPU pass invocations and draw/dispatch calls. Times are per active frame in milliseconds. No view timing, CPU time, presentation or sustained throughput is inferred."};
    if (reference) {
        for (const key of ["route","width","height","start","stop","warmup","indexSha256",
                            "routeSha256","browser","flags","backend","adapter","quality","taa",
                            "engine","readback"])
            assert.deepEqual(result[key],reference[key],"Different from control: "+key);
        result.controlMatched = result.imageSha256===reference.imageSha256;
    }
    writeFileSync(arg.out,JSON.stringify(result,null,2)+"\n",{flag:"wx"});
    if (reference) assert(result.controlMatched,"End image differs from control");
    console.log(JSON.stringify({mode,timestamps:stats.timestamps,commands:stats.passData?.count,
        engine:stats.engine,imageSha256:stats.imageSha256}));
} finally {
    await browser?.close();
    server.kill();
}
