// Load both self-contained Lower Sector or --cove bundles directly from disk, with networking disabled.
import {pathToFileURL} from "node:url";
import {resolve} from "node:path";
import assert from "node:assert/strict";
const {chromium}=await import(process.env.SCHWARTZ_PLAYWRIGHT||"playwright");
const hw=process.argv.includes("--hardware");
const cove=process.argv.includes("--cove");
const browser=await chromium.launch({executablePath:process.env.CHROME_BIN||undefined,args:[
    "--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-gpu","--enable-features=Vulkan",
    ...(hw?["--use-angle=vulkan","--use-vulkan=native"]:
        ["--use-angle=swiftshader","--enable-unsafe-swiftshader","--use-vulkan=swiftshader"])]});
try{
    for(const [path,backend,quality] of [[process.argv[2],"webgpu",3],[process.argv[3],"webgl2",2]]){
        const url=pathToFileURL(resolve(path));
        url.search=new URLSearchParams({capture:"",backend,camera:1,light:"day",
            ...(cove?{demand:"grouped",raster:"hiz"}:{})});
        const p=await browser.newPage({viewport:{width:640,height:360},offline:true, reducedMotion:"reduce"});
        const errors=[];
        p.on("pageerror",err=>errors.push(err.message));
        p.on("request",r=>{if(/^https?:/.test(r.url()))errors.push(r.url())});
        p.on("console",m=>{if(m.type()==="error")errors.push(m.text())});
        await p.goto(url.href,{waitUntil:"domcontentloaded",timeout:120000});
        await p.waitForFunction(()=>window.film||document.querySelector("#progress")?.hidden,null,{timeout:120000});
        assert.deepEqual(errors,[]);
        const result=await p.evaluate(async()=>{
            const {e,seek,mode}=film;
            e.canvas.width=640;e.canvas.height=360;
            seek(0);
            for(let i=0;i<8;i++)film.draw();
            const ctx=Object.assign(document.createElement("canvas"),{width:128,height:72}).getContext("2d");
            ctx.drawImage(e.canvas,0,0,128,72);
            const rgb=ctx.getImageData(0,0,128,72).data;
            const reds=new Set();
            for(let i=0;i<rgb.length;i+=4)reds.add(rgb[i]);
            const geometry=film.geometry?.stats();
            return {backend:e.backend,adapter:e.device.name,mode,quality:e.quality,reds:reds.size,
                ...(geometry?{modeName:geometry.mode,demand:geometry.demand,mounted:geometry.mounted,
                    failed:geometry.failures,faults:e.geometryStats().faults,
                    target:e.geometryStats().budget.errorPx,grouped:!!e.gpuGeometryStats?.().traversal?.grouped}:{})};
        });
        console.log(result);
        assert.equal(result.mode,1);
        assert.equal(result.backend,backend);
        assert.equal(result.quality,quality);
        if(cove){
            assert.equal(result.modeName,"stream");
            assert.equal(result.demand,backend==="webgpu"?"grouped":"cpu");
            assert.equal(result.grouped,backend==="webgpu");
            assert.equal(result.mounted,6);
            assert.equal(result.target,backend==="webgpu" ? .5 : 2);
            assert.equal(result.failed+result.faults,0);
        }
        assert.ok(result.reds>30,"blank frame");
        if(hw)assert.doesNotMatch(result.adapter,/llvmpipe|swiftshader/i);
        assert.deepEqual(errors,[]);
        await p.close();
    }
}finally{await browser.close()}
