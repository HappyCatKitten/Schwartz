// Smoke-test the generated quality report locally or at its published URL.
import {strict as assert} from 'node:assert';
import {resolve} from 'node:path';
import {pathToFileURL} from 'node:url';
import {readFile} from 'node:fs/promises';

const {chromium}=await import(process.env.SCHWARTZ_PLAYWRIGHT||'playwright');
const source=process.argv[2]||'dist/site';
const base=new URL('./',/^https?:/.test(source)?source.replace(/\/?$/,'/'):pathToFileURL(resolve(source)+'/'));
const browser=await chromium.launch({executablePath:process.env.CHROME_BIN||undefined,args:['--disable-gpu']});
try {
    for(const width of [1344,610,390,320]){
        const p=await browser.newPage({viewport:{width,height:886}});
        const errors=[];
        const fit=async()=>assert.equal(await p.evaluate(()=>document.documentElement.scrollWidth-innerWidth),0,'width '+width);
        p.on('pageerror',e=>errors.push(e.message));
        await p.goto(new URL('extras/quality.html#pair',base).href);
        await p.waitForFunction(()=>document.querySelector('.compare-frame')?.getAttribute('aria-busy')==='false');
        await p.evaluate(()=>document.fonts.ready);
        await fit();
        for(const view of ['Street','Bridge']){
            await p.getByRole('button',{name:view,exact:true}).click();
            await p.waitForFunction(title=>{
                const img=document.getElementById('left'),right=document.getElementById('right');
                return img.alt.startsWith(title)&&img.naturalWidth===1920&&right.naturalHeight===1080&&
                       img.closest('.compare-frame').getAttribute('aria-busy')==='false';
            },view);
            for(const percent of [0,100,50]){
                await p.locator('button[data-split="'+percent+'"]').click();
                assert.equal(await p.locator('.compare-frame input').inputValue(),String(percent));
            }
        }
        await p.getByRole('button',{name:'Motion',exact:true}).click();
        await p.waitForFunction(()=>document.querySelector('.compare-frame[aria-busy="false"] #left')?.alt.startsWith('Lamp'));
        assert.equal(new URL(p.url()).hash,'#pair/lamp');
        await fit();
        await p.getByRole('button',{name:'Surface tests',exact:true}).click();
        await p.getByRole('button',{name:'Depth',exact:true}).click();
        await p.waitForFunction(()=>document.querySelector('.compare-frame[aria-busy="false"] #left')?.alt.startsWith('Depth'));
        await p.reload();
        await p.waitForFunction(()=>document.querySelector('.compare-frame[aria-busy="false"] #right')?.alt.startsWith('Depth'));
        await fit();
        // Exercise every still group, including native crops, independent maps
        // and diagnostic sheets. Film playback has its own test_reel.mjs.
        if(width===1344||width===320){
            const seen=new Set();
            for(const group of await p.locator('#groups button').all()){
                if(await group.textContent()==='Films')continue;
                await group.click();
                for(const view of await p.locator('#views button:visible').all()){
                    const title=await view.textContent();
                    await view.click();
                    const hash=new URL(p.url()).hash;
                    assert.ok(hash.startsWith('#pair/')&&!seen.has(hash),hash);
                    seen.add(hash);
                    await p.waitForFunction(t=>{
                        const left=document.getElementById('left'),right=document.getElementById('right');
                        return left.alt.startsWith(t+' · ')&&right.alt.startsWith(t+' · ')&&
                            left.src!==right.src&&left.naturalWidth>0&&left.naturalWidth===right.naturalWidth&&
                            left.naturalHeight===right.naturalHeight&&
                            left.closest('.compare-frame').getAttribute('aria-busy')==='false';
                    },title);
                    const details=await p.locator('#look button').all();
                    if(hash==='#pair/workshop')assert.equal(details.length,4);
                    if(details.length){
                        for(const b of details.slice(1)){
                            await b.click();
                            assert.equal(await b.getAttribute('aria-pressed'),'true');
                            assert.ok(await p.evaluate(()=>{
                                const box=s=>document.querySelector(s).getBoundingClientRect();
                                const area=box('.compare-frame'),a=box('#left'),b=box('#right');
                                return a.width>area.width&&a.left===b.left&&a.top===b.top&&
                                    a.width===b.width&&a.height===b.height&&a.left<=area.left+0.5&&
                                    a.top<=area.top+0.5&&a.right>=area.right-0.5&&a.bottom>=area.bottom-0.5;
                            }),hash);
                        }
                        await p.click('#splits [data-split="50"]');
                        assert.ok(await p.evaluate(()=>getComputedStyle(document.querySelector('.left-window')).clipPath.includes('50%')));
                        await details[0].click();
                        assert.equal(await p.locator('#left').evaluate(el=>el.style.transform),'none');
                    }
                    if(['#pair/load-gpu','#pair/load-gl'].includes(hash)){
                        const gpu=hash.endsWith('gpu');
                        assert.equal(await p.locator('#bars i').count(),gpu?153:183);
                        const elapsed=p.locator('#moment');
                        await elapsed.press('Home');
                        assert.equal(await elapsed.inputValue(),'0');
                        await elapsed.press('ArrowRight');
                        assert.equal(await elapsed.inputValue(),'1');
                        await elapsed.press('End');
                        assert.deepEqual(await p.locator('#bars b').allTextContents(),['Run ended','Run ended']);
                        await p.click('#worst-gap');
                        assert.match(await p.locator('#bars b').first().textContent(),gpu?/141\.4 ms$/:/236\.6 ms$/);
                    }else assert.equal(await p.locator('#gaps').isVisible(),false);
                    if(hash==='#pair/bounded'){
                        const zoom=p.locator('#zoom-position');
                        assert.equal(await zoom.inputValue(),'68');
                        assert.match(await p.locator('.zoom-row span').first().textContent(),/2\.134 px/);
                        assert.equal(await p.locator('#scan option').count(),6);
                        await p.selectOption('#scan','44');
                        assert.match(await p.locator('.zoom-row span').first().textContent(),/0\.932 px/);
                        await zoom.press('Home');
                        assert.equal(await zoom.inputValue(),'0');
                        await p.click('#peak-frame');
                        assert.equal(await zoom.inputValue(),'69');
                        await p.selectOption('#scan','46');
                    }else assert.equal(await p.locator('#zoom-plot').isVisible(),false);
                    if(hash==='#pair/balloons'){
                        assert.match(await p.locator('#fleet-note').textContent(),/133/);
                        assert.match(await p.locator('#fleet-read').textContent(),/^132 models/);
                        await p.selectOption('#fleet-tier','balanced');
                        assert.equal(await p.locator('#fleet-bars button').count(),9);
                        assert.match(await p.locator('#fleet-read').textContent(),/^200 models/);
                        await p.selectOption('#fleet-set','repeated');
                        assert.match(await p.locator('#fleet-read').textContent(),/^4,096 copies/);
                        await p.selectOption('#fleet-value','p95Ms');
                        await p.locator('#fleet-bars button').first().click();
                        assert.match(await p.locator('#fleet-read').textContent(),/^1 copy .* ms$/);
                        assert.equal(await p.locator('#fleet-data dd').count(),12);
                        await fit();
                    }else assert.equal(await p.locator('#fleet').isVisible(),false);
                    if(hash==='#pair/causeway'){
                        const read=p.locator('#travel-read');
                        assert.match(await read.textContent(),/Step 5 .*Far 14\.255/);
                        await p.locator('#travel-bars button').first().click();
                        assert.match(await read.textContent(),/Step 1 .*frozen/);
                        await p.selectOption('#space-mode',{index:1});
                        assert.match(await read.textContent(),/Near 1\.710 .*Far 1\.710/);
                        await fit();
                    }else assert.equal(await p.locator('#travel-plot').isVisible(),false);
                    if(hash==='#pair/foliage'){
                        const info=p.locator('#raster-table');
                        await info.locator('summary').click();
                        assert.equal(await info.locator('tbody tr').count(),16);
                        assert.equal(await info.locator('td.chosen').count(),16);
                        assert.equal(await info.locator('tr').filter({hasText:'Foliage × 8'}).locator('.chosen').textContent(),'1.512');
                        await fit();
                        await info.locator('summary').click();
                    }
                    if(hash==='#pair/early'){
                        await p.click('#trace summary');
                        assert.equal(await p.locator('#nodes button').count(),48);
                        assert.equal(await p.locator('#nodes button.dep').count(),8);
                        assert.match(await p.locator('#node').textContent(),/t43 v9/);
                        await p.locator('#nodes button').nth(7).click();
                        assert.equal(await p.locator('#nodes button.dep').count(),3);
                        assert.match(await p.locator('#node').textContent(),/Writes t43 v2/);
                    }
                    if(hash==='#pair/fixed-highline'){
                        const values=await p.locator('#pair-stats b').allTextContents();
                        assert.deepEqual(values,[
                            '4,782,839 B','580,809 B','3,583,464 B','400,358 B','14','2'
                        ]);
                        await p.getByRole('button',{name:'Fixed level',exact:true}).click();
                        assert.equal(await p.locator('.compare-frame input').inputValue(),'0');
                        await p.getByRole('button',{name:'Split',exact:true}).click();
                    }
                    await fit();
                }
            }
            for(const name of ['region','material-id','palette','player','fixed-highline','early'])assert.ok(seen.has('#pair/'+name),name);
        }
        await p.click('nav [href="#plan"]');
        await p.click('#open');
        assert.equal(await p.locator('.task:visible').count(),65);
        await fit();
        await p.click('#open');
        for(const area of ['Lighting','Geometry','Materials','Pipeline','Test','']){
            await p.click('button[data-tag="'+area+'"]');
            assert.ok(await p.locator('details:visible').count()>0);
        }
        await p.fill('#q','9,312');
        assert.equal(await p.locator('.task:visible').count(),1);
        await p.fill('#q','missing-test-xyz');
        await p.locator('#none button').click();
        assert.equal(await p.locator('details:visible').count(),13);
        for(const id of ['build','tests','evidence']){
            await p.click('nav [href="#'+id+'"]');
            await fit();
            assert.ok(await p.isVisible('#'+id));
        }
        assert.ok(await p.locator('.compare:visible').count()>=19);
        if(width===1344){
            const save=p.waitForEvent('download');
            await p.locator('header a[download]').click();
            const file=await (await save).path();
            const content=await readFile(file,'utf-8');
            assert.equal(content.match(/^- \[[x ]\]/gm).length,65);
        }
        assert.deepEqual(errors,[]);
        await p.close();
        console.log('PASS',width,'two reference views, controls, checklist');
    }
}finally{await browser.close()}
