// Exercise the real gallery around both rendering backends.
import assert from "node:assert/strict";
import {resolve} from "node:path";
import {spawn} from "node:child_process";
import {statSync} from "node:fs";
import {pathToFileURL,fileURLToPath} from "node:url";
const {chromium}=await import(process.env.SCHWARTZ_PLAYWRIGHT||"playwright");
const site=process.argv[2]||"dist/site";
let server;
async function address(){
    if(/^https?:/.test(site))return new URL(site.replace(/\/?$/,"/"));
    if(statSync(site).isFile())return pathToFileURL(resolve(site));
    const host=fileURLToPath(new URL("../../tools/serve.py",import.meta.url));
    server=spawn(process.env.PYTHON||"python3",[host,resolve(site),"--port","0"],{stdio:["ignore","pipe","inherit"]});
    return new Promise((ok,no)=>{
        server.stdout.on("data",b=>{const url=String(b).match(/http:\/\/[^\s]+/);if(url)ok(new URL(url[0]))});
        server.once("error",no);
        server.once("exit",()=>no(Error("Local showcase server stopped")));
    });
}
const hw=process.argv.includes("--hardware");
const b=await chromium.launch({executablePath:process.env.CHROME_BIN||undefined,args:[
    "--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-gpu","--enable-features=Vulkan",
    ...(hw?["--use-angle=vulkan","--use-vulkan=native"]:
        ["--use-angle=swiftshader","--enable-unsafe-swiftshader","--use-vulkan=swiftshader"])]});
try{
    const root=await address();
    const p=await b.newPage({viewport:{width:990,height:660},reducedMotion:"reduce"});
    const errors=[];
    p.on("pageerror",err=>errors.push(err.message));
    const film=p.frameLocator("#screen iframe");
    const ready=async(view,finish)=>{
        await p.waitForSelector("#renderer:visible, #problem:visible");
        assert.ok(await p.isHidden("#problem"),await p.locator("#reason").textContent());
        await film.locator('button[data-view="'+view+'"][aria-pressed=true]').waitFor();
        await film.locator('#'+finish+'[aria-pressed=true]').waitFor();
        assert.equal(await film.locator("#play").getAttribute("aria-label"),"Play");
        assert.ok(await p.isHidden("#problem"));
    };
    await p.goto(root.href+"#upgrades/23/3");
    await p.click("#upgrade-open");
    assert.equal(new URL(p.url()).hash,"#demo/dynamo/3");
    await ready(3,"graph");
    await film.locator("#base").click();
    await film.locator('button[data-view="2"]').click();
    await ready(2,"base");
    await p.selectOption("#renderer","webgl2");
    await p.waitForSelector('#screen iframe[src*="backend=webgl2"]');
    await ready(2,"base");
    await film.locator("#graph").click();
    await p.selectOption("#renderer","webgpu");
    await p.waitForSelector('#screen iframe[src*="backend=webgpu"]');
    await ready(2,"graph");
    await p.click("#return");
    await p.waitForSelector("#upgrades[open]");
    assert.equal(new URL(p.url()).hash,"#upgrades/23/3");
    assert.equal(await p.locator("#screen iframe").count(),0);
    await p.goto(root.href+"#demo/dynamo/4/base");
    await ready(4,"base");
    if(process.argv.includes("--layers")){
        await film.locator("#layers").click();
        await ready(4,"layers");
        await p.selectOption("#renderer","webgl2");
        await p.waitForSelector('#screen iframe[src*="backend=webgl2"]');
        await ready(4,"layers");
        await p.goto(root.href+"#demo/dynamo/2/layers");
        await ready(2,"layers");
    }
    assert.deepEqual(errors,[]);
    console.log("PASS Dynamo gallery, two renderer switches, finish persistence, direct links and teardown");
}finally{try{await b.close()}finally{server?.kill()}}
