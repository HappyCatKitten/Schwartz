// Check the public before/after navigator, including narrow windows, without creating a GPU context.
import assert from "node:assert/strict";
import {resolve} from "node:path";
import {pathToFileURL} from "node:url";
const {chromium}=await import(process.env.SCHWARTZ_PLAYWRIGHT||"playwright");
const site=process.argv[2]||"dist/site";
const id=Number(process.argv[3]||21);
const root=/^https?:/.test(site)?new URL(site.replace(/\/?$/,"/")):pathToFileURL(resolve(site,"index.html"));
const browser=await chromium.launch({executablePath:process.env.CHROME_BIN||undefined,args:["--disable-gpu"]});
try{
    for(const width of [1344,390]){
        const p=await browser.newPage({viewport:{width,height:886}});
        const errors=[];
        p.on("pageerror",error=>errors.push(error.message));
        await p.goto(root.href+"#upgrades/"+id);
        await p.waitForSelector("#upgrades[open] #upgrade-stage:visible");
        const views=await p.evaluate(id=>window.libraryData.upgrades.find(step=>step.id===id).views,id);
        assert.ok(views.length,"No comparison views");
        for(const [i,v] of views.entries()){
            const buttons=p.locator("#upgrade-views button");
            if(views.length>1)await buttons.nth(i).click();
            await p.waitForFunction(v=>{
                const imgs=Array.from(document.querySelectorAll("#upgrade-images img"));
                return !document.querySelector("#upgrade-stage").hidden &&
                    imgs.length===2 && imgs.every(img=>img.complete&&img.naturalWidth>0) &&
                    [v.before,v.after].every(path=>imgs.some(img=>img.src.includes(path)));
            },v);
            assert.equal(await p.locator("#upgrade-note").innerText(),v.note);
            for(const position of [0,100,50]){
                await p.locator('#upgrades [data-show="'+position+'"]').click();
                assert.equal(await p.locator("#upgrade-reveal").inputValue(),String(position));
            }
            if(v.motion&&process.argv.includes("--motion")){
                await p.locator("#upgrade-play").click();
                await p.waitForFunction(()=>{
                    const c=document.getElementById("upgrade-motion");
                    return !c.hidden&&c.width>0&&c.width*9===c.height*16;
                });
                // file:// videos are opaque origins. Read the displayed pixels
                // through the browser compositor, which also catches blank playback.
                const sample=()=>p.locator("#upgrade-motion").screenshot();
                const start=await sample();
                let moving=false;
                for(let attempt=0;attempt<6&&!moving;attempt++)moving=!start.equals(await sample());
                assert.ok(moving,"Frozen comparison");
                await p.locator("#upgrade-play").click();
                assert.equal(await p.locator("#upgrade-play").getAttribute("aria-pressed"),"false");
                const paused=await sample();
                await p.evaluate(()=>new Promise(ok=>requestAnimationFrame(()=>requestAnimationFrame(()=>ok()))));
                assert.ok(paused.equals(await sample()),"Comparison did not pause");
            }
            assert.ok(await p.evaluate(()=>document.documentElement.scrollWidth<=innerWidth+1));
        }
        assert.deepEqual(errors,[]);
        console.log("PASS",width,id,views.map(v=>v.title).join(" / "));
        await p.close();
    }
}finally{await browser.close()}
