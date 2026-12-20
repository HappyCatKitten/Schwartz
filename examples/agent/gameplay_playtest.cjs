// Exercise a release build, including real browser input and travel between sandboxed maps.
'use strict';
const assert=require('node:assert/strict');
const {readFileSync}=require('node:fs');
const {join,resolve}=require('node:path');
const {pathToFileURL}=require('node:url');
const {chromium}=require(process.env.SCHWARTZ_PLAYWRIGHT||
    require.resolve('playwright',{paths:[resolve(__dirname,'../../tools/agent')]}));

async function verify(folder){
    const summary=JSON.parse(readFileSync(join(folder,'conversion/report.json'),'utf8'));
    assert.equal(summary.failed,0);
    const [first,second]=summary.maps;
    assert.equal(first.map,'/Game/Maps/CollisionLab');
    assert.equal(second.map,'/Game/Maps/NextLab');
    assert.equal(first.routes.NextLab,second.id);
    const args=['--enable-gpu','--disable-dev-shm-usage','--disable-background-networking'];
    if(process.env.SCHWARTZ_GPU==='software')args.push('--use-angle=swiftshader','--enable-unsafe-swiftshader');
    else if(process.platform==='linux')args.push('--use-angle=vulkan','--disable-vulkan-surface',
        '--enable-features=Vulkan','--ignore-gpu-blocklist');
    const browser=await chromium.launch({executablePath:process.env.CHROME_BIN,args});
    try{
        const page=await browser.newPage({viewport:{width:960,height:600}});
        page.setDefaultTimeout(20000);
        const errors=[];
        page.on('pageerror',err=>errors.push(err.message));
        await page.route(/^https?:/,route=>route.abort());
        await page.goto(pathToFileURL(join(folder,'dist/index.html')).href);
        const frame=page.frameLocator('iframe'), output=frame.locator('output');
        async function ready(level){
            await page.waitForFunction(name=>{
                const game=document.querySelector('iframe');
                return game?.title===name&&document.activeElement===game;
            },level.map);
            await frame.getByRole('button',{name:'Exit play',exact:true}).waitFor();
            assert.equal(await page.locator('select').inputValue(),level.id);
            assert.equal(await page.locator('iframe').getAttribute('sandbox'),'allow-scripts');
        }
        await ready(first);
        await output.filter({hasText:'Trigger exited'}).waitFor();
        await page.keyboard.press('e');
        await output.filter({hasText:'Launcher fired'}).waitFor();
        // Keep a forged navigation message from the embedding page out of the game.
        await page.evaluate(()=>window.postMessage({type:'schwartz:open-level',level:'NextLab'},'*'));
        await page.waitForTimeout(100);
        assert.equal(await page.locator('select').inputValue(),first.id);
        await page.keyboard.press('n');
        await ready(second);
        assert.equal(await frame.locator('output').count(),0);
        await page.locator('select').selectOption(first.id);
        await ready(first);
        await output.filter({hasText:'Trigger exited'}).waitFor();
        assert.deepEqual(errors,[]);
        console.log(JSON.stringify({passed:true,travel:[first.map,second.map,first.map]}));
    }finally{
        await browser.close();
    }
}

if(process.argv.length!==3)throw Error('Usage: node examples/agent/gameplay_playtest.cjs CONVERTED_FOLDER');
verify(resolve(process.argv[2])).catch(err=>{console.error(err.message);process.exitCode=1});
