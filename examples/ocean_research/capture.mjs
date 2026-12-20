#!/usr/bin/env node
// Produce the menu stills and the three controlled A/B pairs directly from the player.
import {mkdirSync,writeFileSync} from "node:fs";
import {join,resolve} from "node:path";
import {pathToFileURL} from "node:url";
const kit=process.env.SCHWARTZ_PLAYWRIGHT;
const {chromium}=await import(kit?pathToFileURL(resolve(kit)).href:"playwright");
const [src,folder,width="1920"]=process.argv.slice(2);
if(!src||!folder)throw Error("Expected an Ocean Research player and destination directory.");
const w=Number(width),h=Math.round(w*9/16);
const output=resolve(folder);
mkdirSync(output,{recursive:true});
const browser=await chromium.launch({executablePath:process.env.CHROME_BIN||undefined,headless:true,
    args:["--enable-gpu","--enable-unsafe-webgpu","--ignore-gpu-blocklist",
        "--enable-features=Vulkan","--use-angle=vulkan","--use-vulkan=native"]});
try{
    const page=await browser.newPage({viewport:{width:w,height:h}});
    page.on("pageerror",err=>console.error(err.message));
    await page.goto(pathToFileURL(resolve(src)).href+"?capture=1&quality=3&backend=webgpu");
    await page.waitForFunction(()=>window.film?.ready||window.schwartzError);
    await page.evaluate(({w,h})=>{
        if(window.schwartzError)throw Error(window.schwartzError);
        const e=film.engine,s=film.simulation;
        e.canvas.width=w;e.canvas.height=h;
        const aim=(from,to,fov)=>{
            const [x,y,z]=to.map((t,i)=>t-from[i]);
            e.camera=[...from,Math.atan2(x,-z),Math.atan2(y,Math.hypot(x,z)),fov];
        };
        function advance(preset,frames,turn=0){
            s.reset(preset);
            s.lightning=false;
            for(let i=0;i<frames;i++)s.step(1/60,1,i>frames-245?turn:0);
        }
        // Only the water, trail or storm effects change within each pair.
        function shot(key){
            const [x,y,z]=s.boat.position;
            if(key==="Cover"){
                aim([x+14,7.53,z-14.2],[x+4.06,7.6,z+4.06],45);
                e.setLightning({azimuth:e.camera[3]*180/Math.PI+1.2,
                                age:.116,strength:.8});
            }else if(key==="Frame"){
                aim([x+13.2,6.12,z-11.45],[x+.95,7.48,z],42);
            }else if(key==="surface"){
                aim([x+14,6.51,z-15],[x,7.4,z],42);
            }else if(key==="trail"){
                aim([x-9,28,z-15],[x-3,5,z-1.6],45);
            }else if(key==="storm"){
                aim([x-16,6.8,z+14],[x,7.45,z],43);
                e.setLightning({azimuth:e.camera[3]*180/Math.PI-24,age:.145,strength:.85});
            }
            e.reset=true;
        }
        window.captureOcean=async(key,before)=>{
            if(!before){
                if(key==="Frame")advance(0,83);
                if(key==="Cover")advance(4,247);
                if(key==="surface")advance(3,355);
                if(key==="trail")advance(0,623,.79);
                if(key==="storm")advance(4,190);
                shot(key);
            }else if(key==="surface"){
                e.setWake(null);
                e.setSwell({amplitude:0,time:s.waveTime});
            }else if(key==="trail"){
                e.setWake(null);
            }else if(key==="storm"){
                e.setLightning(null);
                e.setWeather({rain:0,wetness:0,clouds:.37,mist:0});
            }
            e.reset=true;
            for(let i=0;i<10;i++)e.draw(0);
            const png=e.canvas.toDataURL();
            await e.device.gpu.queue.onSubmittedWorkDone();
            if(e.device.error)throw Error(e.device.error.message);
            return [png,e.camera,s.boat.position,s.waveTime];
        };
    },{w,h});
    for(const key of ["Cover","Frame","surface","trail","storm"]){
        let ref;
        for(const before of key==="Cover"||key==="Frame"?[false]:[false,true]){
            const [image,...pose]=await page.evaluate(([key,before])=>captureOcean(key,before),[key,before]);
            if(before&&JSON.stringify(pose)!==ref)throw Error("Camera or simulation changed between frames");
            ref=JSON.stringify(pose);
            const file=key==="Cover"||key==="Frame"?key:"20-"+key+(before?"-before":"-after");
            writeFileSync(join(output,file+".png"),Buffer.from(image.split(",")[1],"base64"));
            console.log(file,ref);
        }
    }
    await page.evaluate(()=>film.dispose());
}finally{await browser.close()}
