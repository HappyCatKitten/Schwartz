// Compare the four populated presets, including plant coverage, on both APIs.
// node tests/worlds_webgpu.mjs [--hardware] [--all] [path/to/sdk.mjs]
import {execFileSync} from "node:child_process";
import {mkdtempSync,rmSync} from "node:fs";
import {tmpdir} from "node:os";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";

const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const options=process.argv.slice(2);
const hardware=options.includes("--hardware");
const supplied=options.find(s=>!s.startsWith("--"));
const scratch=mkdtempSync(join(tmpdir(),"schwartz-presets-"));
const path=supplied?resolve(supplied):join(scratch,"sdk.mjs");
const root=fileURLToPath(new URL("../",import.meta.url));

async function verify(hardware){
    const {createEngine,modules}=await import("/sdk.mjs");
    const width=hardware?768:384,height=hardware?432:216;
    const canvas=()=>Object.assign(document.createElement("canvas"),{width,height});
    const check=(ok,message)=>{if(!ok)throw Error(message);};
    const output=canvas().getContext("2d",{willReadFrequently:true});
    const frames=new Map();
    const results=[];
    const devices={};
    for(const backend of ["webgl2","webgpu"]){
        const e=await createEngine(canvas(),0,{backend});
        try{
            const d=e.device;
            check(e.backend===backend,"Unexpected renderer "+e.backend);
            if(backend==="webgpu")check(hardware!==/swiftshader/i.test(d.name),"Wrong adapter "+d.name);
            devices[backend]=d.name;
            e.quality=2;
            e.taa=false;
            for(const [preset,world] of [[0,"Relay"],[1,"Canyon"],[2,"Range"],[4,"Aurora"]]){
                e.preset(preset);
                e.debug=0;
                for(let i=0;i<4;i++)e.draw(0);
                for(const view of [0,1,2,7,"move"]){
                    e.debug=view==="move"?0:view;
                    if(view==="move")e.camera[0]+=0.125;
                    e.draw(view==="move"?1/60:0);
                    output.drawImage(e.canvas,0,0);
                    const pixels=output.getImageData(0,0,width,height).data;
                    const key=world+"/"+view;
                    if(d.gpu)await d.gpu.queue.onSubmittedWorkDone();
                    if(d.error)throw Error(String(d.error));
                    if(d.gl)check(d.gl.getError()===d.gl.NO_ERROR,key+" GL error");
                    check(e.stats[1]>1000,key+" missing geometry");
                    if(backend==="webgl2"){
                        frames.set(key,{pixels,triangles:e.stats[1]});
                        continue;
                    }
                    const ref=frames.get(key);
                    check(ref.triangles===e.stats[1],key+" triangle counts differ");
                    let diff=0,lo=255,hi=0;
                    for(let i=0;i<pixels.length;i+=4){
                        for(let c=0;c<3;c++){
                            diff+=Math.abs(pixels[i+c]-ref.pixels[i+c]);
                            lo=Math.min(lo,pixels[i+c]);
                            hi=Math.max(hi,pixels[i+c]);
                        }
                    }
                    const mae=diff/(width*height*3);
                    check(hi-lo>10,key+" empty frame");
                    check(mae<(view==="move"?4:2.5),key+" mean RGB error "+mae);
                    results.push({world,view,mae:+mae.toFixed(4),triangles:ref.triangles});
                }
            }
        }finally{e.dispose();}
    }
    return {devices,width,height,modules:modules.length,results};
}
try{
    if(!supplied){
        const modules=options.includes("--all")?
            execFileSync(PYTHON||"python3",["-c",'import build;print(",".join(sorted(build.MODULES)))'],
                {cwd:root,encoding:"utf8"}).trim():"webgpu,showcase";
        execFileSync(PYTHON||"python3",["build.py","--modules",modules,
            "--compact","--sdk-only","--sdk",path],{cwd:root});
    }
    const args=["--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-gpu",
        "--use-angle=vulkan","--enable-features=Vulkan"];
    if(!hardware)args.push("--enable-unsafe-swiftshader","--use-vulkan=swiftshader","--use-webgpu-adapter=swiftshader");
    const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,args});
    try{
        const page=await browser.newPage();
        const errors=[];
        page.on("pageerror",error=>errors.push(String(error)));
        await page.route("http://127.0.0.1/**",r=>r.request().url().endsWith("/sdk.mjs")?
            r.fulfill({contentType:"text/javascript",path}):r.fulfill({contentType:"text/html",body:"<html/>"}));
        await page.goto("http://127.0.0.1/");
        const result=await page.evaluate(verify,hardware);
        if(errors.length)throw Error(errors.join("\n"));
        console.log(JSON.stringify(result,null,2));
    }finally{await browser.close();}
}finally{rmSync(scratch,{recursive:true,force:true});}
