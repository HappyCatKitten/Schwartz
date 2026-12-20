// Bake directly from the streamed Schwartz city. No Unreal reflection data is used.
import {setupCapture} from "../../showcase/bake/reflections/capture.mjs";
import {header,layout} from "../../showcase/bake/reflections/bake.mjs";
import {writeFile} from "node:fs/promises";
import {pathToFileURL} from "node:url";
import {resolve} from "node:path";
const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const [url,output,settings="{}",via="vulkan"]=process.argv.slice(2);
if(!url||!output)throw Error("Supply the local player URL and the output .scre file.");
const pageURL=new URL("report.json",url);
if(!["localhost","127.0.0.1"].includes(pageURL.hostname))throw Error("Bake from a local player.");
const edge=128;
const probes=[
    ...[125,69,12,-48,-109,-175].map((z,i)=>({
        center:[i%2===0?-8:8,5.6,z],radius:64,half:[33,13,46],fade:.42
    })),
    {center:[-5,33,45],radius:117,half:[36,27,83],fade:.48},
    {center:[8,35,-94],radius:128,half:[38,29,101],fade:.48}
];
const args=via==="vulkan"?["--enable-gpu","--use-angle=vulkan","--enable-features=Vulkan","--use-vulkan=native"]:
    via==="cpu"?["--use-angle=swiftshader","--enable-unsafe-swiftshader"]:[];
const browser=await chromium.launch({executablePath:CHROME_BIN,headless:false,chromiumSandbox:true,args});
try {
    const page=await browser.newPage({viewport:{width:480,height:480}});
    const problems=[];
    page.on("pageerror",error=>problems.push(error.message));
    page.on("console",m=>{if(m.type()==="error")console.error(m.text().slice(0,200));});
    await page.route("**/favicon.ico",r=>r.fulfill({status:204}));
    page.on("response",response=>{
        if(!response.ok())problems.push(response.status()+" "+response.url());
    });
    await page.goto(pageURL.href);
    await page.evaluate(async light=>{
        const {createEngine}=await import("./engine.mjs");
        const canvas=document.createElement("canvas");
        document.body.replaceChildren(canvas);
        const e=await createEngine(canvas,0,{backend:"webgl2"});
        window.film={e};
        await e.mountCity("./city.sccity",{uploads:10,near:270,far:1050,meshes:225,layers:32,cells:112,
            geometryBytes:160<<20,textureBytes:128<<20,stagingBytes:42<<20,uploadBytes:10<<20});
        Object.assign(e.settings,light);
        e.updateSettings();
    },JSON.parse(settings));
    const info=await page.evaluate(setupCapture,{edge,scale:2,samples:192,layout:layout(edge)});
    console.log("Baking static Schwartz lighting",info);
    const chunks=[header(probes,edge)];
    for(const {center} of probes){
        const encoded=await page.evaluate(async p=>{
            const e=window.film.e;
            e.camera=[...p,0,0,90];
            for(let i=0;i<3200;i++){
                e.city.tick(1/60);
                const s=e.cityStats();
                if(s.faults)throw Error(s.lastError);
                if(!s.pending&&s.resident===s.wanted&&s.resident>0) return window.captureProbe(p);
                await new Promise(r=>setTimeout(r,5));
            }
            throw Error("City did not settle at "+p);
        },center);
        const data=Buffer.from(encoded,"base64");
        if(data.length!==48*(edge+4)**2||!data.some(v=>v>20))throw Error("Empty reflection volume");
        chunks.push(data);
        console.log("Captured",center);
    }
    if(problems.length)throw Error(problems.join("\n"));
    await writeFile(output,Buffer.concat(chunks));
}finally{await browser.close()}
