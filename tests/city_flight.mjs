// Reproduce both a bounded working-set stress test and a continuous flight.
// See docs/city_stream.md. Keep the fixture local and record actual HTTP bytes.
import assert from "node:assert/strict";
import {createReadStream} from "node:fs";
import {readFile,stat,writeFile} from "node:fs/promises";
import {createServer} from "node:http";
import {resolve,join} from "node:path";
import {pathToFileURL} from "node:url";
import {parseArgs} from "node:util";

const {values:arg}=parseArgs({options:{
    dir:{type:"string"},out:{type:"string"},backend:{type:"string",default:"webgpu"},
    flight:{type:"boolean"},wide:{type:"boolean"},headed:{type:"boolean"},width:{type:"string",default:"960"}
}});
if(!arg.dir||!["webgpu","webgl2"].includes(arg.backend))
    throw new Error("Supply --dir CROSSWIND and --backend webgpu or webgl2.");
const width=Number(arg.width);
if(!Number.isInteger(width)||width<320||width>3840)throw new Error("Choose a width in [320,3840].");
const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const js=new Map([
    ["/tests.mjs",await readFile(new URL("city_stream.mjs",import.meta.url))],
    ["/engine.mjs",await readFile(join(arg.dir,"engine.mjs"))]
]);
const report=JSON.parse(await readFile(join(arg.dir,"report.json"),"utf8"));
assert.equal(report.fixture,"crosswind");
const file=join(arg.dir,"city.sccity"),info=await stat(file);
assert.equal(info.size,report.bytes);
// Use a small local Crosswind file as the backing store. The browser only sees HTTP.
const wide=arg.wide?(await import("./city_wide.mjs")).widenCity(await readFile(file)):null;
const length=wide?.size??info.size;
const totals={ranges:0,bytes:0,fixtureCopies:0};
if(wide)totals.virtualBytes=length;
const server=createServer((req,res)=>{
    const headers={"Cache-Control":"no-store"};
    if(req.url==="/")return res.writeHead(200,{...headers,"Content-Type":"text/html"})
        .end('<!doctype html><link rel="icon" href="data:,">');
    if(js.has(req.url))return res.writeHead(200,{...headers,"Content-Type":"text/javascript"}).end(js.get(req.url));
    if(req.url!=="/city.sccity")return res.writeHead(404).end();
    const range=req.headers.range;
    if(!range){
        // Allow exactly one deliberate copy for injecting a checksum error
        // after the normal and cached views have completed.
        if(++totals.fixtureCopies>1||arg.flight||wide)return res.writeHead(416).end();
        res.writeHead(200,{...headers,"Content-Length":info.size});
        return createReadStream(file).pipe(res);
    }
    const match=/^bytes=(\d+)-(\d+)$/.exec(range);
    const start=Number(match?.[1]),end=Number(match?.[2]);
    const chunk=wide?.read(start,end);
    if(!match||start>end||end>=length||(wide&&(!chunk||chunk.length!==end-start+1))){
        console.error("Invalid city range",range,"size",length,"prefix",wide?.shift);
        return res.writeHead(416).end();
    }
    totals.ranges++;
    totals.bytes+=end-start+1;
    res.writeHead(206,{...headers,"Accept-Ranges":"bytes","Content-Length":end-start+1,
        ETag:'"'+length+'-'+info.mtimeMs+'"',"Content-Range":"bytes "+start+"-"+end+"/"+length});
    if(wide)return res.end(chunk);
    createReadStream(file,{start,end}).pipe(res);
});
await new Promise(r=>server.listen(0,"127.0.0.1",r));
let browser;
try{
    const args=arg.backend==="webgpu"?
        ["--enable-gpu","--use-angle=vulkan","--enable-features=Vulkan","--use-vulkan=native",
         "--enable-unsafe-webgpu",...(arg.headed?[]:["--disable-vulkan-surface"])]:
        ["--use-angle=swiftshader","--enable-unsafe-swiftshader"];
    browser=await chromium.launch({executablePath:CHROME_BIN,headless:!arg.headed,chromiumSandbox:true,args});
    const page=await browser.newPage();
    const errors=[];
    page.on("pageerror",error=>errors.push(String(error)));
    page.on("console",msg=>{if(msg.type()==="error")errors.push(msg.text());});
    await page.goto("http://127.0.0.1:"+server.address().port+"/");
    const result=await page.evaluate(async opts=>{
        const {verifyCityStream,flyCrosswind}=await import("/tests.mjs");
        const sdk=await import("/engine.mjs");
        const url=new URL("/city.sccity",location.href);
        if(opts.flight)return flyCrosswind(sdk,url,opts.backend,{width:opts.width,distance:opts.distance});
        return verifyCityStream(sdk,url,opts.backend,opts.wide);
    },{flight:arg.flight,wide:arg.wide,width,backend:arg.backend,distance:(report.blocks||40)*100-800});
    assert.deepEqual(errors,[]);
    const stats=arg.flight?result.end:result.warm;
    assert.equal(stats.reads,totals.ranges);
    assert.equal(stats.received,totals.bytes);
    assert.equal(totals.fixtureCopies,(arg.flight||wide)?0:1);
    assert.equal(stats.size,length);
    if(wide)assert.ok(length>2**32&&stats.resident>0&&stats.received<info.size);
    const output=JSON.stringify({browser:browser.version(),fixture:report,totals,result},null,2)+"\n";
    if(arg.out)await writeFile(arg.out,output,{flag:"wx"});
    else process.stdout.write(output);
    console.error(arg.backend,totals.ranges,"ranges,",totals.bytes,"bytes.",
        arg.flight?result.streamingMs:wide?length+" virtual bytes":result.tail);
}finally{
    await browser?.close();
    server.close();
}
