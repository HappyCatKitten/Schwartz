// Shared end-to-end SDK harness for actual WebGL passes and framebuffer reads.
import {execFileSync} from "node:child_process";
import {mkdtempSync,readFileSync,rmSync} from "node:fs";
import {tmpdir} from "node:os";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";

const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT ?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href : "playwright");

function bundle(feature) {
    const file=process.argv.slice(2).find(arg=>!arg.startsWith("--"));
    if(file)return readFileSync(file,"utf8");
    const dir=mkdtempSync(join(tmpdir(),"schwartz-sdk-"));
    try {
        const path=join(dir,"test.mjs");
        execFileSync(PYTHON||"python3",["build.py","--modules",feature,"--sdk-only","--sdk",path],
            {cwd:fileURLToPath(new URL("../",import.meta.url))});
        return readFileSync(path,"utf8");
    } finally {
        rmSync(dir,{recursive:true,force:true});
    }
}

async function start({source,rgba8}) {
    const url=URL.createObjectURL(new Blob([source],{type:"text/javascript"}));
    const {createEngine}=await import(url);
    URL.revokeObjectURL(url);
    const canvas=document.createElement("canvas");
    if(rgba8) {
        const ctx=canvas.getContext("webgl2"), ext=ctx.getExtension.bind(ctx);
        ctx.getExtension=name=>name==="EXT_color_buffer_float"?null:ext(name);
    }
    const e=await createEngine(canvas);
    if(e.device.hdr===rgba8)throw Error("Expected the requested HDR or RGBA8 target format");
    if(e.mountSurfaces)await e.mountSurfaces({version:1,layers:[],materials:[[1,1,1,-1,.2,0,0,0,0,0,0,0]]},
        ()=>{throw Error("Unexpected material image")});
    canvas.width=384;canvas.height=216;
    e.quality=3;e.resolution=1;e.taa=false;
    e.setRenderScale?.(100);
    e.setRadiance?.(false);
    e.setProbe?.(false);
    e.setContactShadows?.(false);
    e.setIllumination?.(null);
    globalThis.testEngine=e;
}

export async function runHost(feature,check) {
    const source=bundle(feature);
    const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
        args:process.argv.includes("--hardware")?
            ["--ignore-gpu-blocklist","--enable-gpu","--use-angle=vulkan","--enable-features=Vulkan","--disable-vulkan-surface"]:
            ["--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
    try {
        for(const rgba8 of [false,true]) {
            const page=await browser.newPage();
            await page.evaluate(start,{source,rgba8});
            const result=await page.evaluate(check);
            console.log(rgba8?"RGBA8":"HDR",feature+" passed",result);
            await page.close();
        }
    } finally {
        await browser.close();
    }
}
