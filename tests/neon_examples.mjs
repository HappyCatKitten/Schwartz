// node tests/neon_examples.mjs <directory of packed car HTML files> [--hardware] [--webgpu]
// Playwright is the only dependency. No network, screenshots or FFmpeg.
import {resolve} from "node:path";
import {pathToFileURL} from "node:url";
const {CHROME_BIN,SCHWARTZ_PLAYWRIGHT}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const dir=process.argv.slice(2).find(arg=>!arg.startsWith("--"));
const webgpu=process.argv.includes("--webgpu");
if(!dir)throw Error("Supply the directory containing Neon Run, Nightshift and Slipstream.");

async function exercise(name){
    const f=window.film,lab=window.lab,e=f?.e??lab.engine,gl=e.device.gl;
    const expect=(ok,why)=>{if(!ok)throw Error(name+" "+why)};
    const tick=()=>new Promise(requestAnimationFrame);
    const button=id=>document.getElementById(id);
    const pose=()=>e.actors.slice(0,7).flatMap(a=>a.slice(3,9));
    const lamps=()=>[2,7,8,9,10].map(i=>e.actors[i][17]);
    const initial=pose();
    const restored=()=>expect(pose().every((v,i)=>Math.abs(v-initial[i])<.001),"rig did not reset");
    function picture(){
        // Read during the same turn as a draw. The canvas is transient.
        const {width:w,height:h}=e.canvas;
        let pixels;
        if(gl){
            pixels=new Uint8Array(w*h*4);
            gl.readPixels(0,0,w,h,gl.RGBA,gl.UNSIGNED_BYTE,pixels);
            expect(!gl.getError()&&!gl.isContextLost(),"WebGL frame failed");
        }else{
            const copy=new OffscreenCanvas(w,h).getContext("2d",{willReadFrequently:true});
            copy.drawImage(e.canvas,0,0);
            pixels=copy.getImageData(0,0,w,h).data;
            expect(!e.device.error,"WebGPU frame failed");
        }
        let sum=0,square=0,hash=1;
        for(let i=0;i<pixels.length;i+=4){
            const y=(pixels[i]+2*pixels[i+1]+pixels[i+2])/4;
            sum+=y;square+=y*y;
            hash=Math.imul(hash^Math.round(y),16777619);
        }
        const n=pixels.length/4;
        expect(e.stats[1]>0&&square/n-(sum/n)**2>16,"blank frame");
        return hash;
    }
    async function checkLights(toggle){
        // The emissive trim, underbody, two headlights and rear lamp
        // share one switch. Let the next pose upload each new value.
        const glow=lamps();
        toggle(false);await tick();
        expect(lamps().every((v,i)=>v<glow[i]*.05),"lamps stayed on");
        toggle(true);await tick();
        expect(lamps().every((v,i)=>v===glow[i]),"lamp intensity changed");
    }
    if(f){
        const backend=new URLSearchParams(location.search).get("backend");
        expect((e.backend??"webgl2")===backend,"wrong rendering backend");
        expect(f.duration===32&&f.step===4&&f.aspect===2.2,"capture timing");
        const frames=new Set();
        let stats,peakMesh=0;
        function still(){
            e.api.rewind_effects();
            for(let k=0;k<8;k++)f.draw(0);
            return picture();
        }
        for(let i=0;i<8;i++){
            expect(f.time===i*4,"shot clock");
            for(let attempt=0;attempt<80;attempt++){
                f.draw(0);
                stats=e.geometryStats();
                expect(!stats.faults&&!stats.lastError,"mesh page failure");
                if(!stats.pending&&!stats.requested&&!stats.fallbacks&&!stats.uploads)break;
                await tick();
            }
            expect(!stats.pending&&!stats.requested&&!stats.fallbacks&&!stats.uploads,"mesh did not settle");
            expect(stats.limited===0&&stats.errorPx===0,"vehicle detail was unnecessarily reduced");
            expect(stats.models===2&&stats.resident>stats.models&&stats.gpuBytes>0&&
                stats.triangles>0&&stats.totalRead>0,"empty streamed car");
            expect(stats.gpuBytes<=stats.budget.bytes&&stats.resident<=stats.budget.pages&&
                stats.triangles<=stats.budget.triangles,"geometry budget exceeded");
            peakMesh=Math.max(peakMesh,stats.sourceTriangles);
            const hash=still();
            if(i===0)expect(hash===still(),"first shot changed on replay");
            frames.add(hash);
            f.next();
        }
        expect(frames.size===8&&f.time===0,"missing shot or broken loop");
        f.seek(9.5);
        const moving=pose();
        f.draw(.05);f.seek(9.5);
        expect(moving.every((v,i)=>Math.abs(v-pose()[i])<.001),"car pose changed on seek");
        f.seek(0);
        await checkLights(on=>{f.car.lights(on);f.draw(0)});
        f.draw(.05);
        expect(f.car.distance>0&&e.actors[3][6]!==0,"stationary drive rig");
        f.car.reset();f.next(0);
        restored();
        const {left,right,rate}=await f.renderAudio();
        expect(rate===48000&&left.length===f.duration*rate&&left.length===right.length,"wrong stereo timing");
        let peak=0,stereo=0,l=0,r=0;
        for(let i=0;i<left.length;i++){
            peak=Math.max(peak,Math.abs(left[i]),Math.abs(right[i]));
            stereo+=Math.abs(left[i]-right[i]);
            l+=left[i]*left[i];r+=right[i]*right[i];
        }
        expect(peak>.1&&peak<=1&&Math.min(l,r)>1&&stereo/left.length>.001,"silent, invalid, clipped or mono mix");
        return {shots:frames.size,pages:stats.resident,gpuBytes:stats.gpuBytes,peakMesh,rate,peak};
    }
    lab.play(true);
    await tick();await tick();
    lab.play(false);
    expect(lab.time>0&&e.actors[3][6]!==0,"drive control");
    button("restart").click();
    await tick();restored();
    if(name==="Nightshift"){
        await checkLights(()=>button("lights").click());
        const count=e.actors.length;
        button("race").click();button("rightLane").click();
        await tick();await tick();
        expect(lab.playing&&e.actors.length>count&&e.actors[0][3]>0,"gate run or steering");
        button("race").click();await tick();
        expect(!lab.playing&&e.actors.length===count,"gate cleanup");
        restored();
    }else{
        lab.setMode(1);
        expect(!e.taa&&button("clear").disabled,"spatial mode");
        lab.setMode(2);await tick();
        const s=e.lightingStats();
        expect(e.taa&&s.width===s.outputWidth,"full-resolution mode");
        lab.setMode(0);
    }
    e.draw(0);picture();
    return {triangles:e.stats[1],actors:e.actors.length};
}
const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
    args:[...(webgpu?["--enable-unsafe-webgpu"]:[]),...(process.argv.includes("--hardware")?
        ["--ignore-gpu-blocklist","--enable-gpu","--use-angle=vulkan","--enable-features=Vulkan","--use-vulkan=native"]:
        webgpu?["--use-angle=vulkan","--enable-features=Vulkan","--enable-unsafe-swiftshader",
            "--use-vulkan=swiftshader","--use-webgpu-adapter=swiftshader"]:["--use-angle=swiftshader","--enable-unsafe-swiftshader"])]});
try{
    for(const name of ["Neon Run","Nightshift","Slipstream"]){
        const page=await browser.newPage({viewport:{width:484,height:270}});
        const errors=[];
        page.on("pageerror",error=>errors.push(error.message));
        const url=pathToFileURL(resolve(dir,name+".html"));
        if(name==="Neon Run")url.search="?capture&backend="+(webgpu?"webgpu":"webgl2");
        await page.goto(url.href);
        await page.waitForFunction(()=>window.film||window.lab&&document.getElementById("boot").hidden||
            document.querySelector("#wait")?.dataset.failed);
        if(await page.locator("#wait[data-failed]").count())throw Error(await page.locator("#wait").textContent());
        const result=await page.evaluate(exercise,name);
        if(errors.length)throw Error(errors.join("\n"));
        console.log(name,result);
        await page.close();
    }
}finally{await browser.close()}
