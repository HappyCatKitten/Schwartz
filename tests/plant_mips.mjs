// Run node tests/plant_mips.mjs [--vulkan] with tests/showcase/README.md's
// Playwright and Chromium environment. No showcase assets are necessary.
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {resolve} from "node:path";
import {pathToFileURL} from "node:url";

const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT ?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href : "playwright");
const args=process.argv.includes("--vulkan") ?
    ["--enable-gpu","--use-angle=vulkan","--enable-features=Vulkan","--disable-vulkan-surface"] :
    ["--use-angle=swiftshader","--enable-unsafe-swiftshader"];
const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,args});
try {
    const page=await browser.newPage();
    const source=readFileSync(new URL("../web/surfaces.js",import.meta.url),"utf8");
    await page.addScriptTag({content:"class Schwartz {}\n"+source});
    const result=await page.evaluate(()=>{
        const gl=document.createElement("canvas").getContext("webgl2");
        const texture=gl.createTexture(),target=gl.TEXTURE_2D_ARRAY;
        const data=new Uint8Array(8*8*3*4);
        for(let i=0;i<8*8*3;i++)data.set([16,112,i%2?0:192,128],4*i);
        gl.bindTexture(target,texture);
        gl.texStorage3D(target,4,gl.RGBA8,8,8,3);
        gl.texSubImage3D(target,0,0,0,0,8,8,3,gl.RGBA,gl.UNSIGNED_BYTE,data);
        const layers=[
            {coverage:{"8x8":[1,.5,1.5,1]},transmission:[2,2]},
            {coverage:{"8x8":[1,1.5,.5,1]}},
            {}
        ];
        const device={gl,vertexless:gl.createVertexArray()};
        gl.enable(gl.BLEND);
        filterSurfaceMips(device,texture,8,8,3,plantFilters(layers,8,8));
        if(!gl.isEnabled(gl.BLEND))throw Error("Filter state leaked");
        gl.bindFramebuffer(gl.FRAMEBUFFER,gl.createFramebuffer());
        function mip(layer,level){
            gl.framebufferTextureLayer(gl.FRAMEBUFFER,gl.COLOR_ATTACHMENT0,texture,level,layer);
            const rgba=new Uint8Array(4);
            gl.readPixels(0,0,1,1,gl.RGBA,gl.UNSIGNED_BYTE,rgba);
            if(gl.getError()||gl.isContextLost())throw Error("Mip readback failed.");
            return [...rgba];
        }
        for(const invalid of [{transmission:[1,NaN]},{coverage:{"8x8":[1,0,0,0]}},
            {coverage:{"4x4":[1,.75,1]}},{coverage:{"8x8":[1,.8,1]}}]){
            try{plantFilters([invalid],8,8)}catch{continue}
            throw Error("Invalid mip metadata accepted");
        }
        return [0,1,2].map(layer=>[0,1,2,3].map(level=>mip(layer,level)));
    });
    // Apply the nonlinear response before averaging. A corrected level
    // should never feed into the alpha scaling of the next one.
    for(let i=0;i<3;i++)for(let level=0;level<4;level++){
        const b=i===0?(level?128:255):(level?96:192);
        const a=[[128,64,192,128],[128,192,64,128],[128,128,128,128]][i][level];
        const expected=[16,112,b,a],actual=result[i][level];
        assert.ok(actual.every((v,k)=>Math.abs(v-expected[k])<=1),
            "layer "+i+" level "+level+" expected "+expected+" got "+actual);
    }
    console.log("Plant coverage, transmission response and untouched opaque layers passed.");
} finally {
    await browser.close();
}
