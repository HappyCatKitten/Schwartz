// Capture the same camera moves as the film and a wider gallery composition.
// node examples/dyson/stills.mjs "dist/dyson/Dyson Sphere.html" dist/dyson
import {mkdir,writeFile} from "node:fs/promises";
import {resolve} from "node:path";
import {pathToFileURL} from "node:url";

const [file,out]=process.argv.slice(2);
if(!file||!out)throw Error("Supply the packed HTML and a folder for the PNGs.");
const {CHROME_BIN,SCHWARTZ_PLAYWRIGHT,SCHWARTZ_VULKAN}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const times={Dawn:.4,Eclipse:2.15,Frame:5.48,Transit:9.78,Coils:13.2,Departure:16.12,Tenders:16.56,
    Plasma:22.43,Power:27.15,Pullback:28.30,Array:30.52,Cover:.4};
const url=pathToFileURL(resolve(file));
url.search="?capture";
await mkdir(out,{recursive:true});
const browser=await chromium.launch({executablePath:CHROME_BIN,args:[
    "--enable-gpu","--disable-dev-shm-usage",...(SCHWARTZ_VULKAN?[
        "--use-angle=vulkan","--ignore-gpu-blocklist","--enable-features=Vulkan",
        "--use-vulkan=native","--enable-unsafe-webgpu"]:[])
]});
try{
    const page=await browser.newPage({offline:true,viewport:{width:2560,height:1200}});
    await page.goto(url.href);
    await page.waitForFunction(()=>window.film||document.querySelector("#wait[data-failed]"),null,{timeout:90000});
    for(const [name,time] of Object.entries(times)){
        const uri=await page.evaluate(([name,time])=>{
            if(!window.film)throw Error(document.querySelector("#wait").textContent);
            const {e,seek,draw}=window.film;
            // Use an actual moving frame for the fine-detail comparison.
            // Start the pullback on the cut, as in the 60 fps recording.
            seek(name==="Pullback"?28:time);
            if(name==="Cover"){
                // Put the sunrise to the right of the gallery headline.
                e.camera[3]-=.34;e.camera[4]-=.065;e.camera[5]=38;
                e.reset=true;
                for(let i=0;i<15;i++)e.draw(0);
            }else if(name==="Pullback"){
                for(let i=0;i<8;i++)draw(0);
                for(let i=0;i<18;i++)draw(1/60);
            }else{
                for(let i=0;i<13;i++)draw(0);
            }
            if(e.device.error||e.device.gl?.isContextLost())throw Error("Failed to render "+name);
            return e.canvas.toDataURL();
        },[name,time]);
        const path=resolve(out,name+".png");
        await writeFile(path,Buffer.from(uri.split(",")[1],"base64"));
        console.log(path);
    }
}finally{
    await browser.close();
}
