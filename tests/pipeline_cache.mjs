// Pure host tests. No browser, GPU or compiled game required.
import assert from "node:assert/strict";
import {execFileSync} from "node:child_process";
import {fileURLToPath} from "node:url";
import {runInThisContext} from "node:vm";

const cwd=fileURLToPath(new URL("../",import.meta.url));
function host(flags){
    // Exercise the same conditional blocks as a packaged WebGPU SDK.
    const source=execFileSync(process.env.PYTHON??"python3",["-c",[
        "from build import specialize, WEB",
        "import sys",
        "for name in ['pipelines','webgpu','engine']:",
        "    print(specialize(WEB/(name+'.js'), set(sys.argv[1:])))"].join("\n"),
        "webgpu","wgsl",...flags],{cwd,encoding:"utf8"});
    return runInThisContext("((WGSL,GPUBufferUsage)=>{"+source+
        ";return {PipelineLibrary,WebGpuDevice,Schwartz}})")(
        {frame:"",geometry:"",lighting:"",compose:"",present:"",mipmap:""},{STORAGE:1});
}

const gpu=()=>{
    const calls=[];
    const create=desc=>{calls.push(desc);return {desc}};
    return {calls,lost:new Promise(()=>{}),limits:{maxBufferSize:65536,maxStorageBufferBindingSize:65536},
        createShaderModule:({label})=>({label,getCompilationInfo:async()=>({messages:[]})}),
        createSampler:()=>({}),createRenderPipeline:create,createComputePipeline:create,
        createRenderPipelineAsync:async d=>create(d),createComputePipelineAsync:async d=>create(d),
        createBuffer:()=>({destroy(){this.destroyed=true}}),destroy(){}};
};
const {PipelineLibrary,WebGpuDevice,Schwartz}=host(["profiling","transport_links","surface_cache","radiosity"]);
{
    const device=gpu(), library=new PipelineLibrary(device), module={},layout={};
    const fragment={module,entryPoint:"shade",targets:[{format:"rgba8unorm"}]};
    const vertex={module,entryPoint:"mesh",buffers:[{arrayStride:12},{arrayStride:16}]};
    const desc={label:"first",layout,vertex,fragment};
    const pending=library.request(desc);
    assert.equal(pending,library.request({fragment,vertex,layout,label:"ignored"}));
    assert.throws(()=>library.request(desc,true),/pending/);
    const first=await pending;
    assert.equal(first,library.request(desc,true));
    assert.equal(device.calls.length,1);
    for(const override of [{layout:{}},{layout:"auto"},{vertex:{...vertex,module:{}}},
        {vertex:{...vertex,buffers:[...vertex.buffers].reverse()}},
        {fragment:{...fragment,targets:[{format:"rgba16float"}]}},
        {fragment:{...fragment,entryPoint:"mirror"}},{vertex:{...vertex,constants:{gain:1}}},
        {primitive:{topology:"triangle-strip"}}]){
        assert.notEqual(await library.request({...desc,...override}),first);
    }
    assert.equal(device.calls.length,9);
    const compute=library.request({layout:"auto",compute:{module,entryPoint:"coarse"}},true);
    assert.equal(await library.request({layout:"auto",compute:{module,entryPoint:"coarse"}}),compute);
    assert.equal(device.calls.length,10);
    assert.throws(()=>library.request({...desc,depthStencil:{depthBias:NaN}}),/Non-finite/);
    const separate=new PipelineLibrary(gpu());
    assert.notEqual(first,await separate.request(desc));
    const retry={layout:"auto",compute:{module,entryPoint:"retry"}};
    const call=device.createComputePipelineAsync;
    device.createComputePipelineAsync=async()=>{throw Error("rejected")};
    await assert.rejects(library.request(retry),/rejected/);
    device.createComputePipelineAsync=call;
    assert.ok(await library.request(retry));
    assert.equal(library.report().cached,11);
    assert.equal(library.report().hits,3);
}

{
    const device=gpu();
    const d=new WebGpuDevice({},device,{},"rgba8unorm");
    await d.prepare();
    const e=new Schwartz({},{backend:"webgpu"});
    Object.assign(e,{backend:"webgpu",device:d,api:{set_transport_links:bytes=>d.imports.transport_links(bytes)}});
    const before=device.calls.length;
    assert(!device.calls.some(p=>p.label==="recordLinks"||p.label==="downsample"));
    const pending=e.warmTransportLinks();
    assert.throws(()=>e.setTransportLinks(true,{maxBytes:4096}),/Await/);
    assert.equal(await pending,true);
    await e.warmTransportLinks();
    assert.equal(device.calls.length,before+3);
    assert(!d.transportLinks);
    let links;
    for(let i=0;i<4;i++){
        assert.equal(e.setTransportLinks(true,{maxBytes:4096}),true);
        const storage=d.transportLinks;
        links??=d.pipelines.recordLinks;
        assert.equal(d.pipelines.recordLinks,links);
        assert.equal(e.setTransportLinks(false),false);
        assert.equal(storage.destroyed,true);
        assert(!d.pipelines.recordLinks);
    }
    assert.equal(device.calls.length,before+3);
    const report=e.pipelineStats();
    assert(report.pipelines.every(p=>!p.sync&&Number.isFinite(p.ms)));
    assert(report.shaders.every(s=>s.validated&&Number.isFinite(s.ms)));
    assert.equal(report.hits,15);
    report.pipelines[0].label="mutated";
    assert.notEqual(e.pipelineStats().pipelines[0].label,"mutated");
    d.dispose();
    assert.equal(d.library.entries.size,0);
}

{
    const tiny=host([]);
    assert.equal(tiny.Schwartz.prototype.pipelineStats,undefined);
    assert.equal(tiny.Schwartz.prototype.warmTransportLinks,undefined);
    assert.equal(tiny.PipelineLibrary.prototype.report,undefined);
    const device=gpu(),d=new tiny.WebGpuDevice({},device,{},"rgba8unorm");
    await d.prepare();
    assert.deepEqual(device.calls.map(p=>p.label),["mesh","lighting","resolve","present"]);
    d.dispose();
}
console.log("Pipeline identity, prewarm, retry and stripped host checks passed");
