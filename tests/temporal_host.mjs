// node tests/temporal_host.mjs [SDK.mjs] [--webgpu] [--hardware] [--taa]
// Run with Playwright, defaulting to WebGL2 and the upscale module.
// --taa builds just the full-resolution module. --report-only also accepts
// older SDKs for comparisons without enforcing the newer quality targets.
import {execFileSync} from "node:child_process";
import {mkdtempSync,readFileSync,rmSync} from "node:fs";
import {tmpdir} from "node:os";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";
const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT ?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href : "playwright");
const flags=process.argv.slice(2), basic=flags.includes("--taa"), backend=flags.includes("--webgpu")?"webgpu":"webgl2";
const feature=basic?"taa":"upscale";
function bundle() {
    const file=flags.find(arg=>!arg.startsWith("--"));
    if(file)return readFileSync(file,"utf8");
    const dir=mkdtempSync(join(tmpdir(),"schwartz-temporal-"));
    try {
        const path=join(dir,"test.mjs");
        execFileSync(PYTHON||"python3",["build.py","--modules",feature+",webgpu","--sdk-only","--sdk",path],
            {cwd:fileURLToPath(new URL("../",import.meta.url))});
        return readFileSync(path,"utf8");
    } finally {rmSync(dir,{recursive:true,force:true})}
}

async function measure({source,backend,basic}){
    const url=URL.createObjectURL(new Blob([source],{type:"text/javascript"}));
    const {createEngine}=await import(url);
    URL.revokeObjectURL(url);
    const canvas=document.createElement("canvas"),W=320,H=180;
    canvas.width=W;canvas.height=H;
    const e=await createEngine(canvas,0,{backend}),d=e.device,{gl,gpu}=d;
    const check=(ok,message)=>{if(!ok)throw Error(message)};
    check((e.backend??"webgl2")===backend,"Unexpected renderer");
    const errors=[];
    gpu?.addEventListener("uncapturederror",event=>errors.push(event.error.message));
    // Linear display-resolution histories alternate between 17 and 18.
    // Motion keys (t8) are in the input-resolution G-buffer. Normalize
    // both backends to a bottom-left origin before measuring coverage.
    async function read(slot,w=W,h=H){
        const tags=slot===8;
        const out=tags?new Uint8Array(w*h*4):new Float32Array(w*h*4);
        if(gl){
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,d.targets[tags?6:slot].fbo);
            if(tags)gl.readBuffer(gl.COLOR_ATTACHMENT2);
            gl.readPixels(0,0,w,h,gl.RGBA,tags?gl.UNSIGNED_BYTE:gl.FLOAT,out);
            if(tags)gl.readBuffer(gl.COLOR_ATTACHMENT0);
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,null);
            check(!gl.getError(),"GL frame or read failed");
        }else{
            const stride=Math.ceil(w*(tags?4:8)/256)*256;
            const buffer=gpu.createBuffer({size:stride*h,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
            try{
                const enc=gpu.createCommandEncoder();
                enc.copyTextureToBuffer({texture:d.textures[slot].tex},{buffer,bytesPerRow:stride},[w,h]);
                gpu.queue.submit([enc.finish()]);
                await buffer.mapAsync(GPUMapMode.READ);
                const bytes=buffer.getMappedRange();
                const packed=!tags&&typeof Float16Array==="undefined";
                const view=tags?new Uint8Array(bytes):packed?new Uint16Array(bytes):new Float16Array(bytes);
                for(let y=0;y<h;y++){
                    const start=(h-1-y)*stride/view.BYTES_PER_ELEMENT;
                    if(!packed)out.set(view.subarray(start,start+4*w),4*w*y);
                    else for(let i=0;i<4*w;i++){
                        const bits=view[start+i],p=(bits>>10)&31,f=bits&1023;
                        check(p!==31,"Nonfinite half-float");
                        out[y*4*w+i]=(bits&32768?-1:1)*(p?(1024+f)*2**(p-25):f*2**-24);
                    }
                }
                check(!d.error&&!errors.length,d.error?.message||errors[0]);
            }finally{buffer.destroy()}
        }
        check(tags||out.every(Number.isFinite),"Nonfinite history");
        return out;
    }
    const unit=20*Math.tan(Math.PI/6)/H;
    const black=[0,0,0],white=[1,1,1];
    let frame=0;
    function draw(count=1){
        for(let i=0;i<count;i++){e.draw(1/60);frame++}
        return 17+((frame-1)%2);
    }
    // Place an unshadowed emissive box by its front face in display
    // pixels at the initial camera. One white unit stays near 1.0 HDR.
    function card(cx,cy,w,h,color,angle=0,z=0){
        const u=unit*(1-z/10);
        const row=e.createActor(0,[(cx-W/2)*u,100+(cy-H/2)*u,z-.0025]);
        row[2]=4;row[8]=angle;
        row.splice(9,10,w*u,h*u,.005,...color,.9,0,1,-1);
        row[27]=.05;
        e.addActor(row);
        return row;
    }
    function reset(){
        e.actors=[];e.camera=[0,100,10,0,0,60];e.reset=true;
    }
    const step=2.37, angle=14*Math.PI/180, half=.4/Math.cos(angle);
    const rounded=n=>+n.toFixed(5);
    // Compare against projected coverage integrated analytically along X
    // and at eight subpixel rows along Y. During the pan RMS measures
    // changes in the error, excluding the signal from the intended motion.
    async function pattern(panning){
        const bars=[0,0,0,0],edge=[0,0,0,0],last=new Float32Array(W*H);
        const speed=panning ? .4 : 0;
        for(let i=0;i<16;++i){
            const pan=speed*i;
            e.camera[0]=pan*unit;
            const pixels=await read(draw());
            for(let y=10;y<H-10;y++){
                const center=225-pan-Math.tan(angle)*(y+.5-H/2);
                for(let x=28;x<260;++x){
                    const dense=x<135,total=dense?bars:edge;
                    if(!dense&&Math.abs(x+.5-center)>2.5)continue;
                    const mid=dense?16-pan+step*Math.round((x+.5+pan-16)/step):center;
                    const radius=dense ? .425 : half;
                    let coverage=0;
                    for(let r=0;r<8;++r){
                        const m=mid-(dense?0:Math.tan(angle))*((r+.5)/8-.5);
                        coverage+=Math.max(0,Math.min(x+1,m+radius)-Math.max(x,m-radius))/8;
                    }
                    const index=x+y*W,err=pixels[4*index]-coverage;
                    total[0]++;
                    total[1]+=Math.abs(err);
                    if(i&&(dense||Math.abs(x+.5-center-speed)<=2.5)){
                        total[2]+=(err-last[index])**2;
                        total[3]++;
                    }
                    last[index]=err;
                }
            }
        }
        const metrics=([n,abs,sum,pairs])=>({mae:rounded(abs/n),rms:rounded(Math.sqrt(sum/pairs))});
        return {bars:metrics(bars),edge:metrics(edge)};
    }
    async function silhouette(){
        reset();
        card(160,90,600,300,[0,1,1],0,-1);
        const actor=card(80,90,44.6,70.5,[1,0,0]);
        e.updateActors();draw(32);
        let trail=0,lead=0,count=0;
        for(let i=1;i<=16;i++){
            const cx=80+4.25*i,left=cx-22.3,right=cx+22.3;
            actor[3]=(cx-W/2)*unit;
            e.buffer().set(actor);
            check(e.api.set_actor(1),"Failed to update actor");
            const pixels=await read(draw());
            if(!basic){
                const m=e.lightingStats().motion;
                check(m.moving===1&&m.history,"Motion invalidated history");
            }
            const middle=4*(Math.floor(cx)+W*90);
            check(pixels[middle]>.9&&pixels[middle-4*40+1]>.9,"Missing red actor or cyan wall");
            // Look for red newly exposed on the wall and cyan on the
            // approaching silhouette, outside the AA footprint.
            for(let y=70;y<110;y++){
                const at=x=>4*(x+y*W);
                for(let offset=2;offset<=4;offset++){
                    trail+=pixels[at(Math.floor(left)-offset)];
                    lead+=pixels[at(Math.floor(right)-offset)+1];
                    count++;
                }
            }
        }
        return {trail:rounded(trail/count),lead:rounded(lead/count)};
    }
    async function flash(){
        reset();
        // The near-coplanar reveal changes lighting across the viewport
        // without changing material or invalidating the upscale history.
        const whiteCard=card(160,90,600,300,white);
        card(160,90,600,300,black,0,-.01);
        e.updateActors();
        const at=4*(W*90+160);
        const whiteRef=(await read(draw(16)))[at];
        whiteCard[3]=100;
        e.buffer().set(whiteCard);
        check(e.api.set_actor(0),"Failed to darken panel");
        const dark=(await read(draw()))[at];
        const history=e.lightingStats?.().motion.history;
        check(basic||history,"Reveal reset history");
        check(whiteRef>.9&&dark<.005,"White flash contaminated the next frame");
        return {white:rounded(whiteRef),dark:rounded(dark)};
    }
    async function overflow(){
        reset();
        for(let i=0;i<210;++i)card(18+20*(i%15),12+12*Math.floor(i/15),12,8,white);
        e.updateActors();
        draw(3);
        for(const actor of e.actors)actor[3]+=unit;
        e.updateActors();
        await read(draw());
        const {width,height,motion}=e.lightingStats(),id=await read(8,width,height);
        const keys=new Set();
        for(let i=3;i<id.length;i+=4)keys.add(id[i]);
        check(motion.history&&motion.moving===192&&motion.rejected===18,"Motion budget not enforced");
        check(keys.has(255),"Overflow did not reject history");
        for(let key=3;key<=194;key++)check(keys.has(key),"Missing motion key "+key);
        return {moving:motion.moving,rejected:motion.rejected};
    }
    try{
        check(d.hdr,"Expected RGBA16F history");
        if(e.mountSurfaces)await e.mountSurfaces({version:1,layers:[],materials:[[1,1,1,-1,.2,0,0,0,0,0,0,0]]},
            ()=>{throw Error("Unexpected material image")});
        e.setRadiance?.(false);
        e.setProbe?.(false);
        e.setContactShadows?.(false);
        e.setIllumination?.(null);
        e.quality=2;e.taa=true;e.resolution=1;e.debug=0;
        for(const i of [4,6,7,11,12,15,16,17,18,19,31,35,36,37,38,39])e.settings[i]=0;
        e.settings[13]=e.settings[14]=1;
        e.updateSettings();
        const results=[];
        for(const scale of basic?[100]:[100,67,50]){
            reset();
            if(!basic)e.setRenderScale(scale);
            card(160,90,600,300,black,0,-.25);
            for(let i=0;i<56;++i)card(16+step*i,90,.85,250,white);
            card(225,90,.8,250,white,14);
            e.updateActors();
            draw(33);
            if(!basic){
                const {width,height,outputWidth,outputHeight,motion}=e.lightingStats();
                check(outputWidth===W&&outputHeight===H&&motion.history,"History not active at output size");
                check(Math.abs(width-scale*W/100)<=1&&Math.abs(height-scale*H/100)<=1,"Wrong input scale");
            }
            results.push({scale,still:await pattern(false),pan:await pattern(true),
                motion:await silhouette(),flash:await flash(),overflow:basic?undefined:await overflow()});
        }
        return results;
    }finally{e.dispose()}
}
// Rounded bounds allow small differences in rasterization between
// hardware and software devices. Limit both flicker and absolute error
// so turning thin geometry into a uniform grey patch cannot pass.
function validate({scale,still,pan,motion}){
    const [barLimit,edgeLimit,panLimit]={
        100:[.075,.04,.22],67:[.125,.075,.255],50:[.21,.105,.295]
    }[scale];
    if(still.bars.rms>.06||still.edge.rms>.045||
       still.bars.mae>barLimit||still.edge.mae>edgeLimit||
       pan.bars.mae>panLimit||pan.edge.mae>.155){
        throw Error("Temporal coverage or stability regression at "+scale+"%");
    }
    if(motion.trail>.01||motion.lead>.01)throw Error("Motion trail at "+scale+"%");
}

const source=bundle();
const hardware=flags.includes("--hardware");
const args=hardware||backend==="webgpu"?
    ["--ignore-gpu-blocklist","--enable-gpu","--use-angle=vulkan","--enable-features=Vulkan","--disable-vulkan-surface"] :
    ["--use-angle=swiftshader"];
if(!hardware)args.push("--enable-unsafe-swiftshader","--use-vulkan=swiftshader");
if(backend==="webgpu")args.push("--enable-unsafe-webgpu");
const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,args});
try{
    const page=await browser.newPage();
    // WebGPU needs a secure origin. Fulfil the navigation in memory.
    await page.route("http://127.0.0.1/**",r=>r.fulfill({contentType:"text/html",body:"<html/>"}));
    await page.goto("http://127.0.0.1/");
    const rows=await page.evaluate(measure,{source,backend,basic});
    console.log(backend,feature,JSON.stringify(rows));
    if(!flags.includes("--report-only"))rows.forEach(validate);
}finally{await browser.close()}
