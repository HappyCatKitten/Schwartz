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

function measure(start){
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
        seek(start);
        for(let i=0;i<16;i++)draw(dt);
        let sum=0,square=0,flash=0,isolated=0,grad=0,mean=0,contrast=0,n=0;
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
                if(b[i]-a[i]>48&&b[i]-v>48){
                    flash++;
                    // A point moving a pixel or two is less likely to be shimmer.
                    // Check both neighbours for nearby light at the same intensity.
                    const stride=x1-x0,x=i%stride,y=Math.floor(i/stride);
                    let peak=0;
                    for(let row=Math.max(0,y-2);row<=Math.min(y1-y0-1,y+2);row++){
                        for(let col=Math.max(0,x-2);col<=Math.min(stride-1,x+2);col++){
                            const j=row*stride+col;
                            peak=Math.max(peak,a[j],c[j]);
                        }
                    }
                    if(b[i]-peak>48)isolated++;
                }
                if(i%(x1-x0))grad+=Math.abs(v-c[i-1]);
            }
            n+=c.length;
            a=b;b=c;
        }
        const round=v=>Math.round(v*1000)/1000;
        return {mean:round(mean/n),contrast:round(Math.sqrt(contrast/n-(mean/n)**2)),
            horizontalGradient:round(grad/n),meanDelta:round(sum/n),rmsDelta:round(Math.sqrt(square/n)),
            flashesPerMillion:round(flash*1e6/n),isolatedPerMillion:round(isolated*1e6/n)};
    }
    const still=run(0),moving=run(1/60);
    if(e.device.error||e.device.gl?.isContextLost())throw Error("GPU failed");
    return {at:start,backend:e.backend,scale:e.lightingStats().scale,width:w,height:h,history:e.lightingStats().motion.history,still,moving};
}

const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
    args:["--disable-dev-shm-usage","--ignore-gpu-blocklist","--enable-gpu",
        "--use-angle=vulkan","--enable-features=Vulkan","--use-vulkan=native","--enable-unsafe-webgpu"]});
try{
    const viewport={width:+width,height:+width*15/32};
    const p=await browser.newPage({offline:true,viewport});
    await p.goto(pathToFileURL(resolve(file)).href+"?capture&backend="+backend);
    await p.waitForFunction(()=>window.film||document.querySelector("#wait[data-failed]"));
    const starts=process.argv.includes("--tour")?[.15,5.25,9.37,13.07,16.01,22.07,26.35,28.15]:[28.15];
    for(const start of starts){
        const result=await p.evaluate(measure,start);
        console.log(JSON.stringify(result));
        assert.equal(result.backend,backend);
        assert.equal(result.width,viewport.width);
        assert.equal(result.height,viewport.height);
        assert.ok(result.history);
        if(start!==28.15)continue;
        assert.ok(result.still.contrast>40&&result.moving.contrast>40,"lost dynamic range");
        if(+width===1280&&!process.argv.includes("--baseline")){
            assert.ok(result.still.flashesPerMillion<5,"held frame twinkles");
            assert.ok(result.moving.flashesPerMillion<300,"moving metal shimmers");
            assert.ok(result.moving.horizontalGradient>5.4,"surface detail lost");
        }
    }
}finally{await browser.close()}
