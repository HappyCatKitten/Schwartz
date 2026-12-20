// Analytic wall and silhouette cases, using the same readback as indirect_gpu.
//   node tests/horizon_ao.mjs [--hardware] [path/to/sdk.mjs]
import {execFileSync} from "node:child_process";
import {mkdtempSync,rmSync} from "node:fs";
import {tmpdir} from "node:os";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";
const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const root=fileURLToPath(new URL("../",import.meta.url));
const options=process.argv.slice(2);
const hardware=options.includes("--hardware");
const supplied=options.find(a=>!a.startsWith("--"));

async function fixture({hardware}){
    const sdk=await import("/sdk.mjs"),{read}=await import("/read.mjs");
    const check=(ok,message)=>{if(!ok)throw new Error(message)};
    const width=512,height=288,center=width/2;
    const pixel=8*Math.tan(25*Math.PI/180)/height;
    const reference=new Map(),output={};
    const round=n=>+n.toFixed(5);
    const distances=[.025,.075,.15,.25,.4,.6,.9,1.3,1.9];
    // Integrate an infinitely tall 0.45 m step against the cosine kernel,
    // with finite radius R. At azimuth a the nearest wall lies at l=d/cos(a).
    // For elevation b, visibility loses sin(b)cos(b)*(1-l²/(R*cos(b))²).
    function analytic(distance){
        const d=(Math.floor(distance/pixel)+.5)*pixel;
        const radius=1.6,h=.45,count=2048;
        let sum=0;
        for(let i=0;i<count;i++){
            const l=d/Math.cos((i+.5)*Math.PI/(2*count));
            if(l>=radius)continue;
            const cosine2=l*l/Math.min(l*l+h*h,radius*radius);
            sum+=1-cosine2+(l*l/(radius*radius))*Math.log(cosine2);
        }
        return sum/(2*count);
    }
    const expected=output.analytic=distances.map(analytic);
    function profile(image,origin=center,spacing=pixel){
        const line=[];
        for(let x=0;x<width;x++){
            let s=0;
            for(let y=72;y<216;y++)s+=image[4*(x+y*width)];
            line.push(1-s/144);
        }
        const sample=d=>round(line[origin-1-Math.floor(d/spacing)]);
        return {line,samples:distances.map(sample)};
    }
    async function readField({gpu,gl,targets,textures}){
        const {width:w,height:h,fbo}=targets[62];
        const data=new Uint8Array(4*w*h);
        if(gl){
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,fbo);
            gl.readPixels(0,0,w,h,gl.RGBA,gl.UNSIGNED_BYTE,data);
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,null);
            check(gl.getError()===gl.NO_ERROR,"AO readback failed");
        }else{
            // The analytic scene uses 512 or 256 pixels per row.
            const buffer=gpu.createBuffer({size:data.length,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
            try{
                const encoder=gpu.createCommandEncoder();
                encoder.copyTextureToBuffer({texture:textures[62].tex},{buffer,bytesPerRow:4*w},[w,h]);
                gpu.queue.submit([encoder.finish()]);
                await buffer.mapAsync(GPUMapMode.READ);
                data.set(new Uint8Array(buffer.getMappedRange()));
            }finally{buffer.destroy()}
        }
        return data;
    }
    for(const backend of ["webgpu","webgl2"]){
        const canvas=Object.assign(document.createElement("canvas"),{width,height});
        const e=await sdk.createEngine(canvas,0,{backend});
        const stats=output[backend]={adapter:e.device.name,cases:{}};
        try{
            check(e.backend===backend&&e.device.hdr,"Expected HDR "+backend);
            if(hardware)check(!/swiftshader|llvmpipe/i.test(stats.adapter),"Expected hardware");
            e.quality=2;e.taa=false;e.setRenderScale(100);
            e.camera=[0,100,4,0,0,50];e.debug=3;
            Object.assign(e.settings,{4:0,6:1,7:0,17:1,18:0});
            e.updateSettings();
            const box=(x,z,w,h,d)=>{
                const a=e.createActor(0,[x,100,z]);
                a.splice(9,10,w,h,d,.82,.82,.82,.91,0,0,-1);
                e.addActor(a);return a;
            };
            const sample=async(slot=19)=>{
                e.draw(0);
                const image=await read(e,slot);
                check(image.every(Number.isFinite),"Invalid samples in "+slot);
                return image;
            };
            const control=(name,image)=>{
                if(backend==="webgpu")reference.set(name,image);
                else{
                    const before=reference.get(name);
                    let err=0;
                    for(let i=0;i<image.length;i+=4)err+=Math.abs(image[i]-before[i]);
                    stats.cases[name].mae=round(err/(image.length/4));
                    check(stats.cases[name].mae<.001,name+" backend mismatch");
                }
            };
            e.actors=[];
            const wall=box(0,-.05,16,12,.1);
            const block=box(1.5,.225,3,9,.45);
            e.updateActors();
            check(e.device.targets[62]?.width===1||!e.device.targets[62],"AO enabled by default");
            let legacy;
            for(const [name,mode] of [["legacy",null],["half",{}],["full",{full:true}]]){
                e.setHorizonAO(mode);
                e.api.rewind_effects();
                const image=await sample();
                const a=profile(image),b=profile(await sample());
                const drift=Math.max(...a.line.map((v,i)=>Math.abs(v-b.line[i])));
                const result=stats.cases[name]={samples:a.samples,drift:round(drift)};
                control(name,image);
                check(e.device.targets[62].width===(mode?width/(mode.full?1:2):1),"AO target size");
                if(mode){
                    const bent=await readField(e.device);
                    const w=e.device.targets[62].width;
                    let shift=0;
                    for(let y=w/8;y<3*w/8;y++)shift+=bent[4*(y*w+w/2-3)];
                    result.bent=round(shift*4/w/255);
                    const mae=expected.reduce((sum,v,i)=>sum+Math.abs(v-a.samples[i]),0)/expected.length;
                    result.analyticMAE=round(mae);
                    check(mae<.054&&a.samples[0]>.34&&a.samples[4]>.07&&a.samples.at(-1)<.001,
                        name+" wall profile "+JSON.stringify(result));
                    check(drift<.0005&&result.bent<.43&&result.bent>.1,"Unstable horizon or reversed bent normal");
                }else legacy=image;
            }
            e.camera[2]=6;
            const remote=profile(await sample(),center,pixel*1.5).samples;
            const close=stats.cases.full.samples;
            stats.reframe=round(Math.max(...close.map((v,i)=>Math.abs(v-remote[i]))));
            check(stats.reframe<.068,"Step changed size with distance");
            e.camera[2]=4;
            e.actors.pop();e.updateActors();
            stats.flat=Math.max(...profile(await sample()).line.map(Math.abs));
            wall[7]=30;e.updateActors();
            stats.tilted=round(Math.max(...profile(await sample()).line.slice(64,-64).map(Math.abs)));
            check(stats.flat<.003&&stats.tilted<.01,"Flat receiver self-occlusion");
            wall[7]=0;
            box(0,.68,.045,10,.04);e.updateActors();
            for(const [name,mode] of [["thinLegacy",null],["thinFull",{full:true}],["thinHalf",{}]]){
                e.setHorizonAO(mode);
                const image=await sample();
                const a=profile(image,center-3);
                const peak=Math.max(...a.line.slice(center-40,center-3));
                stats.cases[name]={peak:round(peak),samples:a.samples};
                if(mode)check(peak<.09&&a.samples[2]<.02,"Elevated narrow rail halo");
                control(name,image);
            }
            e.actors.pop();e.addActor(block);e.updateActors();
            e.setHorizonAO(null);e.api.rewind_effects();
            const restored=await sample();
            check(legacy.every((v,i)=>v===restored[i]),"Disabling changed legacy AO");
            e.setHorizonAO({full:true});
            for(const bad of [{strength:NaN},{radius:0},{full:1},{thickness:-1},{wrong:1},true]){
                let rejected=false;
                try{e.setHorizonAO(bad)}catch{rejected=true}
                check(rejected,"Invalid settings accepted");
            }
            e.setRenderGraph(true,[11]);
            e.debug=0;
            const lit=await sample(11);
            const l=profile(lit).line;
            stats.contrast=round(1-(1-l[center-4])/(1-l[center-136]));
            check(stats.contrast>.24&&stats.contrast<.62,"Missing diffuse contact");
            async function change(){
                e.updateActors();e.updateSettings();
                e.setHorizonAO({strength:0});
                const plain=profile(await sample(11)).line;
                e.setHorizonAO({full:true});
                const shaded=profile(await sample(11)).line;
                const i=center-4;
                check(plain[i]<.999,"No receiver signal");
                return round(1-(1-shaded[i])/(1-plain[i]));
            }
            wall[15]=.08;wall[16]=1;
            stats.mirror=await change();
            check(Math.abs(stats.mirror)<.03,"Unoccluded polished reflection lost energy");
            wall[16]=0;wall[17]=2;e.settings[6]=0;
            stats.emissive=await change();
            check(!stats.emissive,"Ambient occlusion darkened emission");
            wall[17]=0;
            const lamp=box(-.6,2,.1,.1,.1);
            lamp[1]=15;lamp[17]=12;lamp[27]=8;
            stats.direct=await change();
            check(!stats.direct,"Ambient occlusion darkened direct light");
            e.quality=0;await sample();
            check(e.device.targets[62].width===1,"Low quality ran the horizon pass");
            e.quality=3;e.settings[17]=0;e.updateSettings();
            await sample();
            check(e.device.targets[62].width===1,"Master AO control ignored");
            e.settings[17]=1;e.updateSettings();
            e.setRenderScale(67);e.taa=true;
            await sample();
            check(e.device.targets[62].width<width&&e.device.targets[62].width>width/2,
                "Horizon pass ignored render scale");
            e.setHorizonAO(null);await sample();
            check(e.device.targets[62].width===1,"Full-size AO storage retained");
        }finally{e.dispose()}
    }
    return output;
}
async function main(dir){
    const file=supplied?resolve(supplied):join(dir,"horizon.mjs");
    if(!supplied)execFileSync(PYTHON||"python3",["build.py","--modules",
        "render_graph,horizon_ao,upscale,profiling","--sdk-only","--compact","--sdk",file],{cwd:root,stdio:"inherit"});
    const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
        args:["--enable-gpu","--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-features=Vulkan",
            ...(hardware?["--use-angle=vulkan","--use-vulkan=native"]:
                ["--use-angle=swiftshader","--use-vulkan=swiftshader","--enable-unsafe-swiftshader"])]});
    try{
        const page=await browser.newPage();
        page.on("console",m=>console.log(m.type(),m.text().slice(0,600)));
        await page.route("http://127.0.0.1/**",route=>{
            const path=new URL(route.request().url()).pathname;
            if(path==="/")return route.fulfill({contentType:"text/html",body:"<html/>",
                headers:{"Cross-Origin-Opener-Policy":"same-origin","Cross-Origin-Embedder-Policy":"require-corp"}});
            if(path==="/sdk.mjs"||path==="/read.mjs")return route.fulfill({
                contentType:"text/javascript",path:path==="/sdk.mjs"?file:join(root,"tests/indirect_gpu.mjs")});
            return route.abort();
        });
        await page.goto("http://127.0.0.1/");
        console.log(JSON.stringify(await page.evaluate(fixture,{hardware})));
    }finally{await browser.close()}
}
const directory=mkdtempSync(join(tmpdir(),"schwartz-horizon-"));
try{await main(directory)}finally{rmSync(directory,{recursive:true,force:true})}
