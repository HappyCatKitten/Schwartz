// Build asset-free SDKs so a new feature cannot hide in a demo preset.
// node tests/streaming_modules.mjs [directory of existing SDKs and reports]
import assert from "node:assert/strict";
import {execFileSync} from "node:child_process";
import {mkdtempSync,readFileSync,rmSync,statSync} from "node:fs";
import {tmpdir} from "node:os";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";

const root=fileURLToPath(new URL("../",import.meta.url));
const supplied=process.argv[2],dir=supplied?resolve(supplied):mkdtempSync(join(tmpdir(),"schwartz-modules-"));
const base=["webgpu","levels"],maps=[...base,"material_tiles"];
const builds=[
    ["base",base,["renderer","geometry","scene","culling"]],
    ["maps",maps,["renderer","geometry","scene","culling","texture_stream"]],
    ["stream",[...base,"partition","geometry_residency","geometry_views","material_tiles","stream_budget","delivery"],
        ["renderer","geometry","scene","culling","texture_stream","clusters","gpu_geometry","virtual_geometry","jobs"]]
];
const features={
    texture_stream:["mountTexture","textureStats","setTextureBudget"],
    partition:["mountPartition","setPartitionBudget","partitionStats"],
    virtual_geometry:["mountGeometry","setGeometryBudget","geometryStats"],
    gpu_geometry:["setGpuGeometry","readGpuGeometry"],
    geometry_residency:["setGeometryResidency"],
    geometry_views:["setGeometryViews"],
    delivery:["deliverySource","validateDelivery","setDeliveryBudget","deliveryStats"],
    stream_budget:["streamingProfile","setStreamingBudget","streamingStats"]
};
try{
    for(const [name,requested,extra] of builds){
        const sdk=join(dir,name+".mjs"),report=join(dir,name+".json");
        if(!supplied)execFileSync(process.env.PYTHON||"python3",["build.py","--compact","--sdk-only",
            "--modules",requested.join(","),"--sdk",sdk,"--report",report],{cwd:root,stdio:"inherit"});
        const data=JSON.parse(readFileSync(report,"utf8"));
        const {modules,Schwartz}=await import(pathToFileURL(sdk).href);
        assert.deepEqual([...modules].sort(),[...requested,...extra].sort(),name+" unexpected module selection");
        assert.deepEqual(data.modules,[...modules].sort());
        assert.deepEqual(data.requested,[...requested].sort());
        assert.equal(data.webgpu_unsupported.length,0);
        assert.equal(data.webp_bytes,0);
        assert.equal(data.sdk_bytes,statSync(sdk).size);
        assert(data.embedded_wasm_bytes>0&&data.embedded_wasm_bytes<data.wasm_bytes);
        for(const [key,methods] of Object.entries(features)){
            for(const method of methods)
                assert.equal(typeof Schwartz.prototype[method],modules.includes(key)?"function":"undefined",name+" "+key+" "+method);
        }
        console.log(name,modules.length+" modules",data.wasm_bytes+" Wasm bytes",data.sdk_bytes+" SDK bytes");
    }
}finally{
    if(!supplied)rmSync(dir,{recursive:true,force:true});
}
