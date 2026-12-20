// End-to-end moving reflection probe. No external level or images required.
//   node tests/probe_webgpu.mjs [--hardware] [path/to/probe.mjs]
import {execFileSync} from "node:child_process";
import {mkdtempSync,rmSync} from "node:fs";
import {tmpdir} from "node:os";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";

const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const hardware=process.argv.includes("--hardware");
const supplied=process.argv.slice(2).find(arg=>!arg.startsWith("--"));
const root=fileURLToPath(new URL("../",import.meta.url));

async function probeTest(hardware){
    const {createEngine}=await import("/sdk.mjs");
    const check=(ok,message)=>{if(!ok)throw new Error(message)};
    const width=320,height=180;
    const reports=[],reference=new Map(),errors=[];
    const colors=[[1,0,0],[0,1,0],[0,0,1],[1,1,0],[1,0,1],[0,1,1]];
    const difference=(a,b)=>{
        check(a.length===b.length,"Attachment dimensions changed");
        let sum=0;
        for(let i=0;i<a.length;i++)sum+=Math.abs(a[i]-b[i]);
        check(Number.isFinite(sum),"Non-finite probe value");
        return sum/a.length;
    };
    // Read the stored face bytes directly, including the overscan. WebGPU
    // and GL use identical row order inside this data texture. Only the
    // lighting pass needs its viewport flipped for comparison.
    async function read(e,id){
        const {targets,gl,gpu,textures}=e.device;
        const {width:w,height:h}=targets[id];
        const hdr=id===11;
        let pixels;
        if(gl){
            pixels=hdr?new Float32Array(w*h*4):new Uint8Array(w*h*4);
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,targets[id].fbo);
            gl.readPixels(0,0,w,h,gl.RGBA,hdr?gl.FLOAT:gl.UNSIGNED_BYTE,pixels);
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,null);
            check(gl.getError()===gl.NO_ERROR,"WebGL readback error");
        }else{
            const row=w*(hdr?8:4),stride=Math.ceil(row/256)*256;
            const buffer=gpu.createBuffer({size:stride*h,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
            try{
                const encoder=gpu.createCommandEncoder();
                encoder.copyTextureToBuffer({texture:textures[id].tex},{buffer,bytesPerRow:stride},[w,h]);
                gpu.queue.submit([encoder.finish()]);
                await buffer.mapAsync(GPUMapMode.READ);
                const raw=new Uint8Array(buffer.getMappedRange());
                const data=new Uint8Array(row*h);
                for(let y=0;y<h;y++)data.set(raw.subarray(y*stride,y*stride+row),y*row);
                pixels=hdr?new Float16Array(data.buffer):data;
            }finally{buffer.destroy()}
            check(!e.device.error&&!errors.length,e.device.error?.message||errors[0]);
        }
        if(!hdr)return pixels;
        const image=new Float32Array(w*h*3);
        for(let y=0;y<h;y++)for(let x=0;x<w;x++){
            const i=4*((gl?h-y-1:y)*w+x),j=3*(y*w+x);
            for(let c=0;c<3;c++){
                const v=pixels[i+c];
                check(v>=0&&Number.isFinite(v),"Invalid radiance");
                image[j+c]=v/(.18+v);
            }
        }
        return image;
    }
    const stats={};
    for(const backend of ["webgl2","webgpu"]){
        const canvas=Object.assign(document.createElement("canvas"),{width,height});
        const e=await createEngine(canvas,0,{backend});
        try{
            const name=stats[backend]=e.device.name;
            check(!hardware||!(/swiftshader|llvmpipe/i.test(name)||e.device.gpu?.adapterInfo?.isFallbackAdapter),
                "Requested hardware, got "+name);
            e.device.gpu?.addEventListener("uncapturederror",event=>errors.push(event.error.message));
            e.quality=2;e.taa=false;e.setRenderScale?.(100);
            e.setRadiance?.(false);
            Object.assign(e.settings,{4:0,6:0,7:0,11:0,38:0});
            e.updateSettings();
            e.camera=[0,25,7.5,0,0,43];
            e.actors=[];
            function actor(kind,pos,size,color,glow,flags=0){
                const row=e.createActor(kind,pos);
                row.splice(9,10,...size,...color,.115,1,glow,-1);
                row[2]=flags;
                e.addActor(row);
                return row;
            }
            // Six static lights with distinct colors and asymmetric silhouettes.
            const panels=colors.map((color,i)=>{
                const axis=i>>1,pos=[0,25,0],size=[5.7,6.3,4.35];
                pos[axis]+=(i%2?-1:1)*11;
                pos[(axis+1)%3]+=.76;
                size[axis]=.45;
                return actor(0,pos,size,color,3);
            });
            // A white sibling would hide the red +X marker without PROBE_OMIT.
            actor(0,[3,25,0],[.4,1.8,1.8],[1,1,1],4,16);
            const anchor=actor(1,[0,25,0],[3,3,3],[.9,.9,.9],0,8);
            e.updateActors();
            const capture=async (label,expected,side)=>{
                e.draw(0);
                const s=e.probeStats();
                check(s.faces===expected&&s.side===side&&s.active===(side!==1),
                    label+" unexpected refresh "+JSON.stringify(s));
                const atlas=side>1?await read(e,31):new Uint8Array();
                const image=await read(e,11);
                if(backend==="webgl2")reference.set(label,{s,atlas,image});
                else{
                    const ref=reference.get(label);
                    check(JSON.stringify(s)===JSON.stringify(ref.s),label+" changed face selection");
                    const bytes=side>1?difference(atlas,ref.atlas):0;
                    const error=difference(image,ref.image);
                    check(bytes<.45&&error<.003,label+" mismatch "+JSON.stringify({bytes,error}));
                    reports.push({label,faces:s.faces,side,bytes:+bytes.toPrecision(3),error:+error.toPrecision(3)});
                }
                return {s,atlas,image};
            };
            const sample=(a,i,side=224)=>{
                const x=(i%3)*side+side/2;
                const start=4*((Math.floor(i/3)*side+side/2)*(3*side)+x);
                return a.slice(start,start+4);
            };
            const first=await capture("first",6,224);
            check(first.s.triangles>=72,"Incomplete static geometry");
            for(let i=0;i<6;i++){
                const p=sample(first.atlas,i);
                check(colors[i].every((v,k)=>v?p[k]>100:p[k]<5)&&Math.abs(p[3]-43)<=1,
                    "Incorrect axis, self capture or bad radial range "+i+" "+p);
            }
            const still=await capture("still",0,224);
            check(!difference(first.atlas,still.atlas),"Changed static atlas");
            const move=dx=>{anchor[3]+=dx;e.updateActors()};
            move(.06);
            await capture("small",0,224);
            move(.34);
            const partial=await capture("partial",2,224);
            const row=3*224*224*4;
            check(!difference(partial.atlas.subarray(row),first.atlas.subarray(row)),
                "Cleared a cached row during a two-face refresh");
            check(difference(partial.atlas,first.atlas)>.05,"No moving capture");
            await capture("middle",2,224);
            await capture("final",2,224);
            const updated=await capture("settled",0,224);
            e.setProbe(false);
            const off=await capture("off",0,1);
            const effect=stats[backend+"Effect"]=difference(updated.image,off.image);
            check(effect>.002,"Probe does not affect the receiver");
            e.setProbe(true);
            await capture("enabled",6,224);
            panels[4][3]+=45;e.updateActors();e.setProbe(true);
            const clear=await capture("removed",6,224);
            check(!sample(clear.atlas,4).some(Boolean),"Stale face after caster removal");
            panels[4][3]-=45;panels[4][5]=20;
            panels[4].splice(12,3,0,0,1);
            e.updateActors();e.setProbe(true);
            const behind=await capture("farther replacement",6,224);
            const blue=sample(behind.atlas,4);
            check(Math.abs(blue[3]-79)<=1&&blue[2]>100&&blue[0]<5,
                "Old face depth hid replacement geometry");
            move(6);
            await capture("teleport",6,224);
            e.quality=1;
            await capture("resize",6,144);
            move(.34);
            await capture("low budget",1,144);
            e.quality=0;
            await capture("smallest tiles",6,96);
            move(.34);
            await capture("minimum budget",1,96);
            e.camera[2]=80;
            await capture("distant",0,1);
            e.camera[2]=7.5;e.quality=3;
            await capture("return",6,320);
            anchor[2]=0;e.updateActors();
            await capture("unmarked",0,1);
        }finally{e.dispose()}
    }
    return {...stats,reports};
}
async function main(dir){
    const file=supplied?resolve(supplied):join(dir,"probe.mjs");
    if(!supplied)execFileSync(PYTHON||"python3",["build.py","--modules","webgpu,probes",
        "--sdk-only","--compact","--sdk",file],{cwd:root,stdio:"inherit"});
    const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
        args:["--enable-gpu","--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-features=Vulkan",
            ...(hardware?["--use-angle=vulkan","--use-vulkan=native"]:
                ["--use-angle=swiftshader","--use-vulkan=swiftshader","--enable-unsafe-swiftshader"])]});
    try{
        const page=await browser.newPage();
        await page.route("http://127.0.0.1/**",route=>{
            const path=new URL(route.request().url()).pathname;
            if(path==="/")return route.fulfill({contentType:"text/html",body:"<html/>"});
            if(path==="/sdk.mjs")return route.fulfill({contentType:"text/javascript",path:file});
            return route.abort();
        });
        await page.goto("http://127.0.0.1/");
        console.log(JSON.stringify(await page.evaluate(probeTest,hardware)));
    }finally{await browser.close()}
}
const directory=mkdtempSync(join(tmpdir(),"schwartz-probe-"));
try{await main(directory)}finally{rmSync(directory,{recursive:true,force:true})}
