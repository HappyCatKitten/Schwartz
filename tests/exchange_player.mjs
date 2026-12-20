// Capture the player viewport with its engine credit. A bare canvas discards
// the label, so both the normal and the clean views use page screenshots.
import assert from "node:assert/strict";
import {mkdir} from "node:fs/promises";
import {join,resolve} from "node:path";
import {pathToFileURL} from "node:url";
import {parseArgs} from "node:util";

const {values:arg}=parseArgs({options:{
    file:{type:"string"},out:{type:"string"},backend:{type:"string",default:"webgpu"},
    cpu:{type:"boolean"},width:{type:"string",default:"1440"}
}});
if(!arg.file||!["webgl2","webgpu"].includes(arg.backend)||arg.cpu&&arg.backend!=="webgl2")
    throw Error("Supply --file Exchange.html and --backend webgpu or webgl2. Use --cpu with webgl2 only.");
const width=Number(arg.width);
if(!Number.isInteger(width)||width<640||width>3840)throw Error("Choose a width from 640 to 3840.");
const url=pathToFileURL(resolve(arg.file));
url.searchParams.set("backend",arg.backend);
url.searchParams.set("pause","");
url.searchParams.set("clean","");
if(arg.out)await mkdir(arg.out);
const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const args=arg.cpu?["--use-angle=swiftshader","--enable-unsafe-swiftshader"]:
    process.platform==="linux"?["--enable-gpu","--enable-features=Vulkan","--use-angle=vulkan",
        "--use-vulkan=native","--enable-unsafe-webgpu"]:[];
const browser=await chromium.launch({executablePath:CHROME_BIN,headless:!!arg.cpu,chromiumSandbox:true,args});
try{
    const page=await browser.newPage({viewport:{width,height:Math.round(width*9/16)}});
    const errors=[];
    page.on("pageerror",err=>errors.push(err.message));
    page.on("console",msg=>{if(msg.type()==="error")errors.push(msg.text().slice(0,500));});
    await page.route(/^https?:/,request=>{
        errors.push("Unexpected network request for "+request.request().url());
        return request.abort();
    });
    await page.goto(url.href);
    await page.waitForFunction(()=>document.body.dataset.state,undefined,{timeout:90000});
    assert.equal(await page.locator("body").getAttribute("data-state"),"ready",await page.locator("#status").innerText());
    assert.equal(await page.locator("#api").innerText(),arg.backend==="webgpu"?"WebGPU":"WebGL 2");
    const credit=page.locator("#credit");
    async function labeled(){
        assert.ok(await credit.isVisible());
        assert.match(await credit.innerText(),/schwartz/i);
        const box=await credit.boundingBox();
        const size=page.viewportSize();
        assert.ok(box.width>0&&box.height>0&&box.x>=0&&box.x+box.width<=size.width&&box.y+box.height<=size.height);
        assert.equal(await page.locator('body').getAttribute('data-state'),'ready');
        assert.deepEqual(errors,[]);
    }
    const buttons=page.locator("#views button");
    assert.equal(await buttons.count(),6);
    for(let i=1;i<=6;++i){
        await page.keyboard.press(String(i));
        await page.waitForFunction(n=>document.querySelectorAll("#views button")[n-1].getAttribute("aria-pressed")==="true",i);
        // Allow both the new city pages and the temporal history to settle.
        await page.evaluate(()=>new Promise(resolve=>{
            let n=24;
            function next(){if(--n)requestAnimationFrame(next);else resolve();}
            requestAnimationFrame(next);
        }));
        await labeled();
        if(arg.out)await page.screenshot({path:join(arg.out,"Schwartz-Exchange-"+arg.backend+"-"+i+".png")});
    }
    await credit.click();
    assert.ok(await page.locator("footer").isVisible());
    await page.keyboard.press("p");
    await page.keyboard.press("i");
    await page.waitForFunction(()=>document.getElementById("details").textContent.includes("0 faults"));
    const moving=await page.locator("#moving").innerText();
    assert.ok(Number(moving)>0);
    await page.keyboard.press("c");
    assert.equal(await page.locator("#play").getAttribute("aria-pressed"),"true");
    await page.keyboard.down("w");
    await page.waitForFunction(()=>document.getElementById("play").getAttribute("aria-pressed")==="false");
    await page.keyboard.up("w");
    await page.keyboard.press("r");
    await page.keyboard.press("h");
    for(const [w,h] of [[320,568],[390,844],[800,390]]){
        await page.setViewportSize({width:w,height:h});
        await labeled();
        assert.equal(await page.locator("footer").isVisible(),false);
    }
    console.log("Verified six labeled Schwartz views, moving instances, camera controls and offline playback on",arg.backend);
}finally{
    await browser.close();
}
