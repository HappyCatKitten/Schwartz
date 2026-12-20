// Exercise a local or published showcase over HTTP, including a direct deep link.
'use strict';
const assert=require('node:assert/strict');
const {chromium}=require(process.env.SCHWARTZ_PLAYWRIGHT||'playwright');

async function run(base) {
    const args=['--enable-gpu','--disable-dev-shm-usage','--disable-background-networking'];
    if(process.env.SCHWARTZ_GPU==='software')args.push('--use-angle=swiftshader','--enable-unsafe-swiftshader');
    else if(process.platform==='linux')args.push('--use-angle=vulkan','--disable-vulkan-surface','--enable-features=Vulkan','--ignore-gpu-blocklist');
    const browser=await chromium.launch({executablePath:process.env.CHROME_BIN,args});
    try {
        const page=await browser.newPage({viewport:{width:1250,height:840}});
        page.setDefaultTimeout(45000);
        const errors=[];
        page.on('pageerror',err=>errors.push(err.message));
        await page.goto(base+'#physics');
        const lab=page.locator('#physics[open]');
        await lab.waitFor();
        const cards=lab.locator('#lab-cards button');
        assert.equal(await cards.count(),6);
        for(const img of await lab.locator('#lab-cards img').all()){
            await img.scrollIntoViewIfNeeded();
            await img.evaluate(image=>image.decode());
        }
        await lab.locator('[data-back]').click();
        for(const [width,height] of [[1090,710],[810,760],[390,810],[320,620]]){
            await page.setViewportSize({width,height});
            assert.ok(await page.locator('#physics-link').isVisible());
            assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),'overflow '+width);
        }
        await page.setViewportSize({width:1250,height:840});
        await page.locator('#physics-link').click();
        await cards.first().click();
        const frame=page.frameLocator('#screen iframe');
        const exit=frame.getByRole('button',{name:'Exit play'});
        const commands={cloth:'g',fracture:'i',radial:'b'};
        for(const key of ['course','ragdoll','cloth','fracture','radial','vehicle']){
            if(key!=='course')await page.locator('#playerNext').click();
            await exit.waitFor();
            assert.equal(new URL(page.url()).hash,'#demo/physics-'+key);
            if(key==='course'||key==='vehicle'){
                await frame.locator('#contacts').filter({hasText:'4/4 grounded'}).waitFor();
                await page.keyboard.down('w');
                try {
                    await frame.locator('#gauges strong').filter({hasText:/^[1-9]\d*$/}).waitFor();
                }finally{await page.keyboard.up('w')}
            }else if(key==='ragdoll'){
                await page.locator('#restart-lab').click();
                await exit.waitFor();
            }else{
                await page.keyboard.press(commands[key]);
                await page.waitForTimeout(300);
            }
            assert.equal(await frame.locator('#state').isVisible(),false);
            console.log('Passed '+key);
        }
        await page.locator('#return').click();
        await lab.locator('[data-back]').click();
        await page.locator('a[href="#demos"]').click();
        await page.locator('#lab-entry').click();
        await lab.waitFor();
        await page.goto(base+'#demo/physics-ragdoll');
        await page.reload();
        await exit.waitFor();
        await page.locator('#return').click();
        await lab.locator('a[href$="drive/index.html"]').click();
        await page.frameLocator('iframe').getByRole('button',{name:'Exit play'}).waitFor();
        assert.equal(await page.locator('select option').count(),3);
        assert.deepEqual(errors,[]);
        console.log('Passed launcher and navigation');
    }finally{await browser.close()}
}
run(process.argv[2]||'http://127.0.0.1:8000/').catch(err=>{console.error(err);process.exitCode=1});
