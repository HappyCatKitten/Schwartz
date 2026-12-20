// Smoke-test the embedded live viewer, labels, keyboard, touch and capture fallback.
import assert from "node:assert/strict";
import {createHash} from "node:crypto";
import {resolve,join} from "node:path";
import {pathToFileURL} from "node:url";
import {mkdir} from "node:fs/promises";
const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const base=process.argv[2]||"dist/Eclipse.html",out=process.argv[3];
const url=/^https?:/.test(base)?new URL(base):pathToFileURL(resolve(base));
if(out)await mkdir(out,{recursive:true});
const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
    args:["--enable-gpu","--enable-unsafe-webgpu","--ignore-gpu-blocklist",
        "--enable-features=Vulkan","--disable-dev-shm-usage","--disable-gpu-shader-disk-cache",
        "--use-angle=vulkan","--use-vulkan=native"]});
try{
    for(const [width,height,query] of [[1344,760,"backend=webgpu&still"],[390,844,"backend=webgpu&still"],
        [1016,544,"backend=webgl2&still"],[320,600,"captures"]]){
        const page=await browser.newPage({viewport:{width,height},hasTouch:width<500});
        const errors=[];
        page.on("pageerror",error=>errors.push(String(error.message)));
        page.on("console",m=>{if(["error","warning"].includes(m.type())&&
            !/Canvas2D|ReadPixels|favicon|GPU stall/i.test(m.text()))console.log(m.type(),m.text().slice(0,160))});
        await page.goto(url.href+"?"+query,{waitUntil:"domcontentloaded"});
        const expect=async(mode,method)=>{
            await page.waitForFunction(([m,k])=>{
                const v=document.getElementById("viewer");
                return v.dataset.mode===m&&(!k||v.dataset.method===k);
            },[mode,method],{timeout:15000});
            await page.evaluate(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r))));
        };
        const frame=async label=>{
            const data=await page.screenshot(out?{path:join(out,width+"-"+label+".png")}:{});
            assert(data.length>10000);
            return createHash("sha256").update(data).digest("hex");
        };
        if(query.includes("webgpu")){
            await expect("live","mesh");
            const initial=await frame("triangles");
            await page.locator("#cards").click();
            await expect("live","cards");
            assert.notEqual(await frame("cards"),initial);
            await page.keyboard.press("2");
            await expect("live","mesh");
            await page.mouse.move(width/2,height/2);
            await page.mouse.down();
            await page.mouse.move(width*.65,height*.42,{steps:10});
            await page.mouse.up();
            await page.mouse.wheel(0,-100);
            await page.waitForTimeout(140);
            assert.notEqual(await frame("dragged"),initial);
            await page.locator("#home").click();
            await page.locator("#motion").click();
            await page.waitForSelector("#motion[aria-label^=Pause]");
            await page.waitForTimeout(1220);
            await page.locator("#cards").click();
            await expect("live","cards");
            assert.equal(await page.locator("#motion").getAttribute("aria-label"),"Play camera");
        }else{
            await expect("capture");
            await page.locator("#cards").click();
            await page.locator("#mesh").click();
            await page.locator("#photo").evaluate(img=>img.decode());
            await frame("capture");
            if(query.includes("webgl2")){
                await page.locator("#resume").click();
                await expect("live","cards");
                await frame("live");
                await page.locator("#mesh").click();
                await expect("capture");
            }
        }
        assert.equal(await page.evaluate(()=>document.documentElement.scrollWidth-innerWidth),0);
        const fit=await page.locator("button:visible").evaluateAll(nodes=>nodes.every(x=>{
            const b=x.getBoundingClientRect();
            return b.x>=0&&b.y>=0&&b.right<=innerWidth+.1&&b.bottom<=innerHeight+.1;
        }));
        assert(fit,"controls overflow");
        await page.close();
        assert.deepEqual(errors,[]);
        console.log("PASS",width,query);
    }
}finally{await browser.close()}
