// Run against a gallery containing the full Physics Lab. See PHYSICS.md.
const {chromium}=require(process.env.SCHWARTZ_PLAYWRIGHT||"playwright"),assert=require("node:assert/strict");
(async()=>{
 const base=process.argv[2]||"http://127.0.0.1:8000/";
 const args=["--enable-gpu","--disable-dev-shm-usage","--disable-background-networking"];
 if(process.env.SCHWARTZ_GPU==='software')args.push('--use-angle=swiftshader','--enable-unsafe-swiftshader');
 else args.push("--use-angle=vulkan","--disable-vulkan-surface","--enable-features=Vulkan","--ignore-gpu-blocklist");
 const browser=await chromium.launch({executablePath:process.env.CHROME_BIN,args});
 try{
  const page=await browser.newPage({viewport:{width:1250,height:840}});
  page.setDefaultTimeout(18000);
  const errors=[];page.on("pageerror",e=>{errors.push(e.message); console.log("Error",e.message.slice(0,128))});

  await page.goto(base+"#physics",{waitUntil:'domcontentloaded'});
  const cards=page.locator('#physics[open] #lab-cards button');
  await cards.first().waitFor();
  console.log("cards",await cards.count());
  assert.equal(await cards.count(),10);
  await page.waitForTimeout(600);
  for(const [width,height] of [[1090,710],[810,760],[390,810],[320,620]]){
   await page.setViewportSize({width,height});
   assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth&&document.querySelector('#physics').scrollWidth<=document.querySelector('#physics').clientWidth+1),'overflow '+width);
  }
  await page.setViewportSize({width:860,height:540});
  await cards.first().click();
  const lab=page.frameLocator('#screen iframe'), sub=lab.frameLocator('iframe');
  async function check(game,name){
   await game.locator('#panel button').waitFor();
   assert.equal(await game.locator('#panel button').innerText(),'Exit play');
   assert.equal(await game.locator('#state').isVisible(),false);
   console.log(name,page.url());
  }
  await check(sub,"Blueprint");
  await sub.locator('output').filter({hasText:'Trigger exited'}).waitFor();
  await page.keyboard.press('e');
  await sub.locator('output').filter({hasText:'Launcher fired'}).waitFor();
  await page.keyboard.down('k');
  await page.waitForTimeout(180);
  await page.keyboard.up('k');
  await page.keyboard.press('n');
  await lab.locator('iframe[title="/Game/Maps/NextLab"]').waitFor();
  await check(sub,"NextLab");
  await page.locator('#playerNext').click();
  await check(lab,"Walking");
  await page.keyboard.down('w');
  await lab.locator('output').filter({hasText:"Ascend"}).waitFor();
  await page.keyboard.up('w');
  await page.locator('#playerNext').click();
  await check(lab,"Slider");
  await page.keyboard.press('e');await page.waitForTimeout(270);
  await page.locator('#restart-lab').click();
  await check(lab,"Slider restart");
  await page.locator('#playerNext').click();
  await check(lab,"Flow");
  const watch=lab.locator("#blueprint-watch");
  const values=watch.locator("dd");
  await watch.waitFor();
  assert.deepEqual(await values.allTextContents(),["false","0"]);
  await lab.locator("output").filter({hasText:"Later"}).waitFor();
  await page.keyboard.press("k");
  assert.deepEqual(await values.allTextContents(),["true","1"]);
  await watch.getByRole("button",{name:"Press K"}).click();
  assert.deepEqual(await values.allTextContents(),["false","2"]);
  await lab.getByRole("button",{name:"Exit play",exact:true}).click();
  await watch.waitFor({state:"hidden"});
  await lab.getByRole("button",{name:"Play",exact:true}).click();
  await watch.waitFor();
  assert.deepEqual(await values.allTextContents(),["false","0"]);
  assert.deepEqual(errors,[]);
  console.log("PASS");
 }finally{await browser.close()}
})().catch(err=>{console.error(err.message.slice(0,500));process.exitCode=1})
