// Measure temporal aliasing in the final, backlit pullback. Run against
// two standalone builds at the same resolution on the same GPU.
import assert from "node:assert/strict";
import {resolve} from "node:path";
import {pathToFileURL} from "node:url";

const {CHROME_BIN,SCHWARTZ_PLAYWRIGHT}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const [file,backend="webgpu",width="1280"]=process.argv.slice(2);
if(!file||!["webgl2","webgpu"].includes(backend)||!(+width>0&&+width%64===0))
    throw Error("Supply a packed HTML file, webgl2 or webgpu, and a width divisible by 64.");

function measure(){
    const {e,seek,draw}=window.film;
    const {width:w,height:h}=e.canvas;
    // Keep an identical crop for WebGL and WebGPU, including the lattice,
    // receivers and left foreground rail. Exclude the empty corners of space.
    const x0=Math.floor(w*.30),x1=w-x0,y0=Math.floor(h*.09),y1=h-y0;
    const sampler=new OffscreenCanvas(w,h).getContext("2d",{willReadFrequently:true});
    const frame=()=>{
        sampler.drawImage(e.canvas,0,0);
        const {data}=sampler.getImageData(x0,y0,x1-x0,y1-y0);
        const luma=new Float32Array(data.length/4);
        for(let i=0;i<luma.length;i++)
            luma[i]=(data[i*4]+2*data[i*4+1]+data[i*4+2])/4;
        return luma;
    };
    function run(dt){
        e.api.rewind_effects();
        seek(28.15);
        for(let i=0;i<16;i++)draw(dt);
        let sum=0,square=0,flash=0,grad=0,mean=0,contrast=0,n=0;
        let a=frame();
        draw(dt);
        let b=frame();
        for(let f=0;f<16;f++){
            draw(dt);
            const c=frame();
            for(let i=0;i<c.length;i++){
                const v=c[i],delta=v-b[i];
                mean+=v;
                contrast+=v*v;
                sum+=Math.abs(delta);
                square+=delta*delta;
                // Single-frame peaks above *both* neighbouring frames.
                if(b[i]-a[i]>48&&b[i]-v>48)flash++;
                if(i%(x1-x0))grad+=Math.abs(v-c[i-1]);
            }
            n+=c.length;
            a=b;b=c;
        }
        const round=v=>Math.round(v*1000)/1000;
        return {mean:round(mean/n),contrast:round(Math.sqrt(contrast/n-(mean/n)**2)),
            horizontalGradient:round(grad/n),meanDelta:round(sum/n),rmsDelta:round(Math.sqrt(square/n)),
            flashesPerMillion:round(flash*1e6/n)};
    }
    const still=run(0),moving=run(1/60);
    if(e.device.error||e.device.gl?.isContextLost())throw Error("GPU failed");
    return {backend:e.backend,width:w,height:h,history:e.lightingStats().motion.history,still,moving};
}

const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
    args:["--disable-dev-shm-usage","--ignore-gpu-blocklist","--enable-gpu",
        "--use-angle=vulkan","--enable-features=Vulkan","--use-vulkan=native","--enable-unsafe-webgpu"]});
try{
    const viewport={width:+width,height:+width*15/32};
    const p=await browser.newPage({offline:true,viewport});
    await p.goto(pathToFileURL(resolve(file)).href+"?capture&backend="+backend);
    await p.waitForFunction(()=>window.film||document.querySelector("#wait[data-failed]"));
    const result=await p.evaluate(measure);
    console.log(JSON.stringify(result));
    assert.equal(result.backend,backend);
    assert.ok(result.history);
    assert.ok(result.still.contrast>40&&result.moving.contrast>40,"lost dynamic range");
    if(+width===1280&&!process.argv.includes("--baseline")){
        assert.ok(result.still.flashesPerMillion<180,"held frame twinkles");
        assert.ok(result.moving.flashesPerMillion<1800,"moving metal shimmers");
        assert.ok(result.moving.horizontalGradient>4,"surface detail lost");
    }
}finally{await browser.close()}
