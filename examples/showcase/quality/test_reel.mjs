// Inspect real movie playback, scrub controls and switching between films and stills.
import assert from "node:assert/strict";
import {pathToFileURL} from "node:url";
import {resolve,join} from "node:path";
const {chromium}=await import(process.env.SCHWARTZ_PLAYWRIGHT||"playwright");
const site=process.argv[2]||"dist/site";
const base=/^https?:/.test(site)?new URL(site.replace(/\/?$/,"/")):pathToFileURL(resolve(site,"index.html"));
const browser=await chromium.launch({executablePath:process.env.CHROME_BIN||undefined,
  args:["--disable-gpu","--disable-background-networking","--renderer-process-limit=1"]});
try{
  for(const width of [1344,390,320]){
    const p=await browser.newPage({viewport:{width,height:886},reducedMotion:"reduce"});
    const errors=[];
    p.on("pageerror",e=>errors.push(e.message));
    const fit=async()=>assert.ok(await p.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));
    const frame=async n=>{
      await p.waitForFunction(n=>{
        const el=document.querySelector("video");
        return !el.seeking&&el.readyState>=2&&Math.floor(el.currentTime*60)===n&&
          Number(document.querySelector("#seek").value)===n;
      },n);
    };
    await p.goto(new URL("extras/quality.html#pair/reel-street",base).href);
    const buttons=p.locator("#views button:visible");
    await p.waitForSelector("#reel:visible");
    const clips={
      Street:["quality-01-street",1200,431,720,"UnrealGame","Schwartz"],
      Bridge:["quality-01-bridge",1200,734,600,"UnrealGame","Schwartz"],
      Tunnel:["tunnel",240,95,205,"Ranked","Tiled"],
    };
    assert.equal(await buttons.count(),Object.keys(clips).length);
    for(let i=0;i<await buttons.count();i++){
      if(i)await buttons.nth(i).click();
      const [name,n,lamp,cut,left,right]=clips[await buttons.nth(i).innerText()];
      await p.waitForFunction(s=>{
        const v=document.querySelector("video");
        return v.currentSrc.endsWith("/"+s+".mp4") && v.readyState>=1;
      },name);
      assert.equal(await p.locator("#seek").getAttribute("max"),String(n-1));
      assert.deepEqual(await p.locator(".stereo > span").allTextContents(),[left,right]);
      assert.deepEqual(await p.locator("#reel-modes button").allTextContents(),[left,"Both",right]);
      assert.equal(await p.locator('[data-jump="lamp"]').textContent(),n===240?"Approach":"Lamp on");
      assert.deepEqual(await p.locator("video").evaluate(v=>[v.duration,v.videoWidth,v.videoHeight,v.paused]),
        [n/60,1920,540,true]);
      await fit();
      await p.click("#overlay");
      await p.waitForFunction(()=>document.querySelector("video").currentTime>.08);
      await p.click("#transport");
      await p.click('[data-jump="lamp"]');
      await frame(lamp);
      for(const mode of ["right","left","both"]){
        await p.click('#reel-modes [data-mode="'+mode+'"]');
        assert.equal(await p.locator(".stereo").getAttribute("data-mode"),mode);
        await fit();
        await frame(lamp);
      }
      await p.click('[data-jump="cut"]');
      await frame(cut);
      await p.click('[data-step="-1"]');
      await frame(cut-1);
      await p.locator("#seek").press("ArrowRight");
      await frame(cut);
      await p.locator("#seek").press("End");
      await frame(n-1);
      await p.locator("#seek").press("Home");
      await frame(0);
      if(process.env.REEL_QA_DIR&&i===0){
        await p.click('[data-jump="lamp"]');
        await frame(lamp);
        await p.locator("#pair").screenshot({path:join(process.env.REEL_QA_DIR,"film-"+width+".png")});
      }
    }
    await p.click("#transport");
    await p.click('nav [href="#plan"]');
    await p.waitForFunction(()=>document.querySelector("video").paused);
    await p.click('nav [href="#pair"]');
    await p.waitForSelector('.compare-frame[aria-busy="false"] #left:visible');
    assert.equal(await p.locator("video").getAttribute("src"),null);
    await p.getByRole("button",{name:"Films",exact:true}).click();
    await p.waitForSelector("#reel:visible");
    assert.equal(new URL(p.url()).hash,"#pair/reel-street");
    assert.equal(await p.locator("#seek").getAttribute("max"),"1199");
    assert.deepEqual(await p.locator(".stereo > span").allTextContents(),["UnrealGame","Schwartz"]);
    assert.equal(await p.locator('[data-jump="cut"]').textContent(),"Camera cut");
    assert.deepEqual(errors,[]);
    await p.close();
    console.log("PASS",width,"play, lamp, cut, stepping, narrow layout and teardown");
  }
}finally{await browser.close()}
