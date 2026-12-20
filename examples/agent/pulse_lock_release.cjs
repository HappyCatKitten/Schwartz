// Verify the converted release through the public launcher without the agent API.
'use strict';
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join, resolve} = require('node:path');
const {pathToFileURL} = require('node:url');
const {chromium} = require(process.env.SCHWARTZ_PLAYWRIGHT ||
    require.resolve('playwright', {paths:[resolve(__dirname, '../../tools/agent')]}));

async function verify(folder, screenshot){
    const summary = JSON.parse(readFileSync(join(folder,'conversion/report.json'), 'utf8'));
    assert.equal(summary.failed, 0);
    const [level] = summary.maps;
    assert.equal(level.map, '/Game/Maps/PulseLock');
    assert.equal(level.stats.blueprint_bound, 2);
    assert.equal(level.stats.blueprint_unbound, 0);
    assert.equal(level.stats.gameplay_rules, 7);
    assert.equal(Object.values(level.routes)[0], level.id);
    const args = ['--enable-gpu','--disable-dev-shm-usage','--disable-background-networking'];
    if(process.env.SCHWARTZ_GPU==='software')args.push('--use-angle=swiftshader','--enable-unsafe-swiftshader');
    else if(process.platform==='linux')args.push('--use-angle=vulkan','--disable-vulkan-surface',
        '--enable-features=Vulkan','--ignore-gpu-blocklist');
    const browser = await chromium.launch({executablePath:process.env.CHROME_BIN,args});
    try{
        const page = await browser.newPage({viewport:{width:1080,height:668}});
        const errors = [];
        page.on('pageerror', err=>errors.push(err.message));
        page.setDefaultTimeout(22000);
        await page.route(/^https?:/, route=>route.abort());
        await page.goto(pathToFileURL(join(folder,'dist/index.html')).href);
        const game = page.frameLocator('iframe'), output = game.locator('output');
        async function ready(){
            await game.getByRole('button',{name:'Exit play',exact:true}).waitFor();
            await output.filter({hasText:/J.*K.*R/}).waitFor();
            await page.waitForFunction(()=>document.activeElement===document.querySelector('iframe'));
            assert.doesNotMatch(await output.textContent(), /Missed|Locked/);
            const hints = await game.locator('#panel span').textContent();
            assert.doesNotMatch(hints,/LaunchCount|BP_Pulse/);
            assert.ok(hints.includes('Game keys J / K / R'));
        }
        async function restart(){
            const before = page.frames().find(f=>f.parentFrame());
            const replaced = page.waitForEvent('framedetached', f=>f===before);
            await page.keyboard.press('r');
            await replaced;
            await ready();
        }

        await ready();
        await page.keyboard.press('k');
        await output.filter({hasText:'Missed'}).waitFor();
        await restart();
        await page.keyboard.press('j');
        await output.filter({hasText:'Lock now'}).waitFor();
        await page.keyboard.press('k');
        await output.filter({hasText:'Locked'}).waitFor();
        if(screenshot)await page.screenshot({path:screenshot});
        await page.keyboard.press('k');
        assert.equal((await output.textContent()).split('Locked').length,2);
        await restart();
        assert.deepEqual(errors,[]);
        console.log(JSON.stringify({passed:true,results:['miss','restart','win','restart']}));
    }finally{
        await browser.close();
    }
}

if(!process.argv[2])throw Error('Usage: node examples/agent/pulse_lock_release.cjs CONVERTED_FOLDER [SCREENSHOT]');
verify(resolve(process.argv[2]),process.argv[3]).catch(err=>{console.error(err.message);process.exitCode=1});
