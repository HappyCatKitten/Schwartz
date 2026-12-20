// Test the locally built report or a deployed site against this checkout's evidence.
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {resolve} from 'node:path';
import {pathToFileURL} from 'node:url';

const {chromium}=await import(process.env.SCHWARTZ_PLAYWRIGHT||'playwright');
const source=process.argv[2]||'dist/site';
const base=/^https?:/.test(source)?source.replace(/\/?$/,'/'):pathToFileURL(resolve(source)+'/');
const report=new URL('extras/quality.html#performance/bridge',base);
const raw=async name=>JSON.parse(await readFile(new URL('../../../benchmarks/Parity/'+name+'.json',import.meta.url)));
const host=await raw('browser-host');
const browser=await chromium.launch({executablePath:process.env.CHROME_BIN||undefined,
  args:['--disable-gpu','--disable-software-rasterizer','--disable-background-networking','--renderer-process-limit=1']});
try {
  const page=await browser.newPage({reducedMotion:'reduce'});
  page.setDefaultTimeout(5000);
  const errors=[];
  page.on('pageerror',err=>errors.push(err.message));
  const text=selector=>page.locator(selector).textContent();
  const fit=async()=>assert.equal(await page.evaluate(()=>document.documentElement.scrollWidth-innerWidth),0);
  const slider=page.locator('.perf-graph input');
  await page.goto(report.href);
  await page.evaluate(()=>document.fonts.ready);
  assert.equal(await page.getAttribute('nav [aria-current]','href'),'#performance');
  assert.match(await text('#trace-title'),/^Bridge/);
  for(const width of [1344,901,701,610,480,390,320]){
    await page.setViewportSize({width,height:840});
    for(const route of ['street','bridge']){
      await page.click('[data-route="'+route+'"]');
      await page.waitForSelector('[data-route="'+route+'"][aria-current]');
      assert.equal(new URL(page.url()).hash,'#performance/'+route);
      const [ue,gpu,q,r]=await Promise.all(['ue-timing','passes','queued','raf'].map(k=>raw(route+'-'+k)));
      const clocks={
        raf:[r.summary.callbackHz,r.summary.callbackIntervalMs,r.callbackIntervalsMs],
        queued:[q.summary.queuedFramesPerSecond,q.summary.batchMeanMsPerFrame,
                q.batches.map(([,n,start,,end])=>(end-start)/n)],
        ue:[ue.frameMs.throughputFps,ue.frameMs,ue.traceMs.FrameTime],
      };
      for(const [clock,[rate,stats,samples]] of Object.entries(clocks)){
        const button=page.locator('[data-clock="'+clock+'"]');
        await button.click();
        assert.equal(await button.getAttribute('aria-pressed'),'true');
        assert.equal(await button.locator('strong').textContent(),rate.toFixed(2));
        assert.equal(await text('#trace-med'),stats.median.toFixed(2));
        assert.equal(await text('#trace-p95'),stats.p95.toFixed(2));
        assert.equal(await text('#trace-max'),Math.max(...samples).toFixed(2)+' ms');
        assert.equal((await page.getAttribute('.perf-graph polyline','points')).split(' ').length,samples.length);
        assert.equal(+await slider.getAttribute('max'),samples.length-1);
        assert.equal(+await slider.inputValue(),samples.indexOf(Math.max(...samples)));
        if(width===1344||width===320){
          await slider.press('Home');
          await slider.press('ArrowRight');
          assert.equal(+await slider.inputValue(),1);
          assert((await slider.getAttribute('aria-valuetext')).includes(samples[1].toFixed(2)+' ms'));
          await slider.press('End');
          assert.equal(+await slider.inputValue(),samples.length-1);
          assert((await text('#trace-point')).includes(samples.at(-1).toFixed(2)+' ms'));
        }
        await fit();
      }
      const web=gpu.passData.groups.map(g=>[g.label,g.activeFrameMs]);
      const native=Object.entries(ue.gpuMs).map(([k,v])=>[k.slice(4),v]);
      for(const [target,rows] of [['web',web],['ue',native]]){
        const expected=rows.sort((a,b)=>b[1].median-a[1].median).slice(0,6)
          .map(([k,v])=>[k,v.median.toFixed(3),v.p95.toFixed(3)]);
        const found=await page.locator('#'+target+'-scopes tbody tr').evaluateAll(trs=>
          trs.map(tr=>[tr.cells[0].title,tr.cells[2].textContent,tr.cells[3].textContent]));
        assert.deepEqual(found,expected);
      }
      for(const row of host.samples.filter(row=>row.route===route))
        assert((await text('#perf-memory')).includes(row.minimumAvailableGiB.toFixed(2)+' GiB'));
      for(const url of await page.locator('[data-raw]').evaluateAll(links=>links.map(a=>a.href)))
        assert(url.includes('/benchmarks/Parity/'+route+'-'));
    }
    await page.click('nav [href="#plan"]');
    assert(await page.isHidden('#performance'));
    await page.click('nav [href="#performance"]');
    assert.match(await text('#trace-title'),/^Street/);
    await fit();
    console.log('PASS',width,'px · timing traces, GPU breakdown, memory and routes');
  }
  assert.deepEqual(errors,[]);
} finally { await browser.close() }
