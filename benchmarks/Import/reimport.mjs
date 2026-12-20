// Offline conversion UI test. Supply the preserved projects from reimport.py.
import assert from "node:assert/strict";
import {resolve} from "node:path";
import {readFile} from "node:fs/promises";
import {pathToFileURL} from "node:url";
const {chromium}=await import(process.env.SCHWARTZ_PLAYWRIGHT||"playwright");
const folders=process.argv.slice(2);
assert.ok(folders.length,"Pass at least one editable project directory");
const browser=await chromium.launch({executablePath:process.env.CHROME_BIN||undefined,args:["--disable-gpu"]});
try{
    for(const dir of folders){
        const root=resolve(dir,"conversion");
        const audit=JSON.parse(await readFile(resolve(root,"report.json"),"utf8"));
        for(const width of [1344,390,320]){
            const p=await browser.newPage({offline:true,viewport:{width,height:840}});
            const errors=[];
            p.on("pageerror",err=>errors.push(err.message));
            p.on("request",r=>{if(/^https?:/.test(r.url()))errors.push(r.url())});
            await p.goto(pathToFileURL(resolve(root,"index.html")).href);
            for(const [key,record] of [["materials",audit.materialReview],["reimport",audit.materialReimport]]){
                await p.click('button[data-key="'+key+'"]');
                assert.ok(await p.isVisible(key==="materials"?"#swatch-note":"#migration-note"));
                assert.equal(await p.evaluate(()=>document.documentElement.scrollWidth-innerWidth),0,key+" overflows "+width);
                for(const [status,n] of Object.entries(record.counts)){
                    await p.selectOption("#state",status);
                    const rows=p.locator("tbody tr");
                    assert.equal(await rows.count(),Math.min(n,20));
                    if(key==="materials"){
                        await rows.first().locator("img").scrollIntoViewIfNeeded();
                        await rows.first().locator("img").evaluate(async img=>{await img.decode()});
                        assert.equal(await rows.locator("img").count(),await rows.count());
                    }
                    assert.match(await rows.first().innerText(),new RegExp(status,"i"));
                    let seen=await rows.count();
                    while(seen<n){
                        await p.click("#next");
                        assert.equal(await rows.count(),Math.min(n-seen,20));
                        seen+=await rows.count();
                    }
                    assert.ok(await p.isDisabled("#next"));
                }
                await p.fill("#search","NEVER_MATCH_MATERIAL_732");
                assert.equal(await p.locator("tbody tr").count(),0);
            }
            assert.deepEqual(errors,[]);
            console.log("PASS",width,audit.materialReview.sourceCount,"swatches and material overrides");
            await p.close();
        }
    }
}finally{await browser.close()}
