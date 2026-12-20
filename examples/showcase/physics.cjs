// Render covers from the shipped WebAssembly players, with the in-game HUD hidden.
'use strict';
const {chromium} = require(process.env.SCHWARTZ_PLAYWRIGHT || 'playwright');
const {readFileSync} = require('node:fs');
const {join, resolve} = require('node:path');
const {pathToFileURL} = require('node:url');
const {execFileSync} = require('node:child_process');

async function capture(root) {
    const demos=JSON.parse(readFileSync(join(root,'demos.json'),'utf8'));
    const args=['--enable-gpu','--disable-dev-shm-usage','--disable-background-networking'];
    if(process.env.SCHWARTZ_GPU==='software')args.push('--use-angle=swiftshader','--enable-unsafe-swiftshader');
    else if(process.platform==='linux')args.push('--use-angle=vulkan','--disable-vulkan-surface','--enable-features=Vulkan','--ignore-gpu-blocklist');
    const browser=await chromium.launch({executablePath:process.env.CHROME_BIN,args});
    try {
        const page=await browser.newPage({viewport:{width:960,height:540}});
        const errors=[];
        page.on('pageerror',err=>errors.push(err.message));
        for(const entry of demos){
            const key=entry.slug.slice(8);
            const url=new URL(entry.url,pathToFileURL(join(root,'demos.json')));
            if(key==='vehicle'||key==='ragdoll'||key==='fracture')url.search='';
            await page.goto(url.href);
            const player=entry.project?page.frameLocator('iframe'):page;
            const panel=player.locator('#panel');
            await panel.waitFor();
            await page.waitForTimeout(320);
            if(entry.project)await page.locator("iframe").focus();
            await page.keyboard.press('h');
            await panel.waitFor({state:'hidden'});
            if(key==='fracture'){
                await page.mouse.move(480,270);
                await page.mouse.wheel(0,420);
            }
            if(key==='cloth'){
                await page.waitForTimeout(1000);
                await page.keyboard.press('g');
            }
            if(key==='blueprint'){
                await page.waitForTimeout(1400);
                await page.keyboard.press('e');
                await page.waitForTimeout(312);
                await page.keyboard.down("k");
            }
            if(key==='slider')await page.keyboard.press("e");
            if(key==='course')await page.keyboard.down('w');
            await page.waitForTimeout(key==='cloth'?1150:key==='slider'?215:530);
            if(key==='course')await page.keyboard.up('w');
            if(errors.length||await player.locator('#state').isVisible())throw Error('Failed to render '+key+' '+errors.join(', '));
            const input=await player.locator("canvas").screenshot({style:"output,#blueprint-watch{visibility:hidden!important}"});
            if(key==='blueprint')await page.keyboard.up("k");
            execFileSync(process.env.FFMPEG_BIN||'ffmpeg',[
                '-v','error','-y','-i','pipe:0','-frames:v','1','-c:v','libwebp','-q:v','91',join(root,entry.thumb)
            ],{input});
            console.log('Captured '+key);
        }
    }finally{await browser.close()}
}
capture(resolve(process.argv[2])).catch(err=>{console.error(err);process.exitCode=1});
