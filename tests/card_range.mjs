// node tests/card_range.mjs [--hardware] [path/to/sdk.mjs]
// Verify direct HDR precision, black occlusion and fractional coverage.
import {execFileSync} from "node:child_process";
import {mkdtempSync,rmSync} from "node:fs";
import {tmpdir} from "node:os";
import {resolve,join} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";
const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const hardware=process.argv.includes("--hardware");
const supplied=process.argv.slice(2).find(a=>!a.startsWith("--"));
const scratch=mkdtempSync(join(tmpdir(),"schwartz-card-range-"));
const file=supplied?resolve(supplied):join(scratch,"test.mjs");

async function verify({backend,hardware}){
    const check=(ok,message)=>{if(!ok)throw new Error(message)};
    const {createEngine}=await import("/test.mjs");
    const canvas=Object.assign(document.createElement("canvas"),{width:160,height:90});
    const e=await createEngine(canvas,0,{backend}),d=e.device,{gpu,gl}=d,errors=[];
    gpu?.addEventListener("uncapturederror",event=>errors.push(event.error.message));
    // One row of cards for two facing planes, 16 × 16 each.
    const count=512,meta=64+2048*4,base=meta+count*4,tile=count*16;
    function fixture(coverage=255,sweep=false,dim=false){
        const data=new Uint8Array(base+tile*3);
        data.set(new TextEncoder().encode("SCCARDS1"));
        new Uint32Array(data.buffer,8,4).set([16,16,5,count]);
        new Float32Array(data.buffer,24,4).set([-1,99,-.0625,.125]);
        for(let y=0;y<16;y++)for(let z=0;z<5;z++)for(let x=0;x<16;x++){
            const offset=64+4*(x+16*(z+5*y));
            if(z&&z<4){data[offset+3]=8*Math.min(z,4-z);continue;}
            const i=x+y*16+(z?256:0);
            data[offset]=(i+1)&255;data[offset+1]=(i+1)>>8;
            data.set([x,y,z,2],meta+4*i);
            for(const q of [0,1,1024,1025]){
                const p=base+4*(2*i+q);
                if(sweep&&i===511)continue;
                data.set([200,200,200,128],p);
                data.set([z?255:128,z?255:128,z?coverage:255,0],p+tile);
                if(sweep)data.set([i&255,i>255?1:i>>2,i>255?127:i],p+2*tile);
                else if(z)data[p+2*tile]=dim?1:51;
            }
        }
        return data;
    }
    async function read(id){
        const {width:w,height:h}=d.targets[id],pixels=new Uint8Array(w*h*4);
        if(gl){
            const old=gl.getParameter(gl.READ_FRAMEBUFFER_BINDING);
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,d.targets[id].fbo);
            gl.readPixels(0,0,w,h,gl.RGBA,gl.UNSIGNED_BYTE,pixels);
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,old);
            check(!gl.getError(),"WebGL readback");
        }else{
            const b=gpu.createBuffer({size:pixels.length,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
            try{
                const enc=gpu.createCommandEncoder();
                enc.copyTextureToBuffer({texture:d.textures[id].tex},{buffer:b,bytesPerRow:4*w},[w,h]);
                gpu.queue.submit([enc.finish()]);
                await b.mapAsync(GPUMapMode.READ);pixels.set(new Uint8Array(b.getMappedRange()));
            }finally{b.destroy()}
        }
        check(!d.error&&!errors.length,d.error?.message||errors[0]);
        return pixels;
    }
    function samplers(){
        if(!gl)return;
        const counts={};
        for(const id of [18,19,20,21,22,23]){
            const program=d.programs[id]?.handle;
            if(!program)continue;
            let count=0;
            for(let i=0;i<gl.getProgramParameter(program,gl.ACTIVE_UNIFORMS);i++){
                const v=gl.getActiveUniform(program,i);
                if([gl.SAMPLER_2D,gl.SAMPLER_2D_ARRAY,gl.SAMPLER_CUBE,gl.SAMPLER_2D_SHADOW].includes(v.type))
                    count+=v.size;
            }
            counts[id]=count;
            check(count<=16,"Exceeded the minimum WebGL 2 sampler limit");
        }
        return counts;
    }
    try{
        check(e.backend===backend&&d.hdr,"Expected HDR "+backend);
        check(hardware?!/swiftshader/i.test(d.name):/swiftshader/i.test(d.name),"Unexpected adapter "+d.name);
        e.actors=[];e.camera=[0,100,.25,0,0,60];
        for(const i of [4,6,7,11,15,17,19,20,21,22,30,31,35,36,37,38,39])e.settings[i]=0;
        e.settings[18]=1;e.quality=2;e.taa=false;e.resolution=1;
        e.updateSettings();e.updateActors();e.setRadiance(false);
        const data=fixture(255,true);
        e.setSurfaceCache(data);
        let max=0,weak=0,error=0,old=0,total=0;
        for(const emission of [0,2**-16,.003,.1,1,128]){
            e.configureSurfaceCache({emission});
            e.draw(0);
            const bytes=await read(54);
            for(let p=0;p<bytes.length;p+=4){
                const code=bytes[p+3];
                if(data[base+p+3]===0){
                    check(code===0,"A hole gained coverage");
                    continue;
                }
                check(code>0,"A black surface became transparent");
                const scale=Math.min(255,2**((code-160)/8));
                const target=[0,1,2].map(k=>Math.min(255,(2**(8*data[base+tile*2+p+k]/255)-1)*emission));
                const peak=Math.max(...target);
                for(let k=0;k<3;k++){
                    const value=(bytes[p+k]/255)**2*scale;
                    const ideal=target[k];
                    const previous=2**(8*Math.round(Math.log2(1+ideal)*255/8)/255)-1;
                    if(!ideal)check(!value,"Light leaked into black");
                    if(ideal===255)check(value===255,"Clipped upper endpoint");
                    if(peak>0)max=Math.max(max,Math.abs(value-ideal)/Math.max(peak,2**-16));
                    if(ideal>.00001&&ideal<.01&&peak<.01){
                        weak++;
                        check(value>0,"Dim channel was lost");
                    }
                    total+=ideal;
                    old+=Math.abs(previous-ideal);
                    error+=Math.abs(value-ideal);
                }
            }
        }
        check(max<.005&&weak>1000&&error<old,"Excess quantization error "+JSON.stringify({max,weak,error,old}));
        // Exercise all 256 SCCARDS1 alpha bytes on zero RGB, equal codes,
        // mixed chroma and saturation. Check the packed output independently.
        const corrected=fixture();
        const direct=corrected.subarray(base+2*tile);
        for(let i=0;i<direct.length/4;i++){
            const group=i>>8;
            direct.set([[0,0,0],[1,1,1],[0,2,0],[32,32,32],[77,0,0],
                [127,127,127],[255,255,255],[255,17,0]][group],4*i);
            direct[4*i+3]=i&255;
        }
        e.setSurfaceCache(corrected);
        e.configureSurfaceCache({emission:1});
        e.draw(0);
        const packed=await read(54);
        let residualMax=0;
        for(let p=0;p<packed.length;p+=4){
            const n=direct[p+3]-1,second=n>=125;
            const target=[0,1,2].map(k=>{
                let code=direct[p+k];
                if(n>=0&&n<250){
                    const digit=Math.floor(n/[1,5,25][k])%5;
                    if(!code)code=[0,1,8,27,64][digit]/(second?640:160);
                    else code+=(second?[-.3,-.1,0,.1,.3]:[-.4,-.2,0,.2,.4])[digit];
                }
                return Math.min(255,2**(code*8/255)-1);
            });
            const scale=Math.min(255,2**((packed[p+3]-160)/8));
            const peak=Math.max(2**-16,...target);
            for(let k=0;k<3;k++){
                const v=(packed[p+k]/255)**2*scale;
                if(target[k]===0)check(!v,"Emission residual corrupted black");
                residualMax=Math.max(residualMax,Math.abs(v-target[k])/peak);
            }
        }
        check(residualMax<.008,"Incorrect emission residual "+residualMax);
        e.setRadiosity(1);
        async function transfer(area,dim=false){
            e.configureSurfaceCache({emission:dim ? .04 : 1});
            e.setSurfaceCache(fixture(area,false,dim));
            e.draw(0);e.draw(0);
            check(e.lightingStats().radiosity.visible===1,"No complete transfer");
            const bytes=await read(60);
            let sum=0;
            for(let i=0;i<256;i++){
                const p=4*i;
                check(!bytes[p+1]&&!bytes[p+2],"Cross-channel leakage");
                sum+=bytes[p]/255*2**(bytes[p+3]-32);
            }
            return sum/256;
        }
        const full=await transfer(255),half=await transfer(93),black=await transfer(1);
        const dim=await transfer(255,true);
        const a=(93/255-.03)/(.7-.03),expected=a*a*(3-2*a);
        check(full>.5&&Math.abs(half/full-expected)<.003&&black===0,"Incorrect coverage response");
        check(dim>.0001&&dim<.001,"Dim transfer dropped");
        return {backend,device:d.name,max,weak,residualMax,relativeL1:error/total,previousL1:old/total,
            response:[full,half,black,dim],samplers:samplers()};
    }finally{e.dispose()}
}

try{
    if(!supplied)execFileSync(PYTHON||"python3",["build.py","--modules","transport_links,reflections",
        "--compact","--sdk-only","--sdk",file],{cwd:fileURLToPath(new URL("../",import.meta.url)),stdio:"inherit"});
    const results=[];
    for(const backend of ["webgpu","webgl2"]){
        const args=["--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-gpu"];
        if(hardware||backend==="webgpu")args.push("--use-angle=vulkan","--enable-features=Vulkan");
        else args.push("--use-angle=swiftshader");
        if(!hardware)args.push("--enable-unsafe-swiftshader","--use-vulkan=swiftshader","--use-webgpu-adapter=swiftshader");
        const browser=await chromium.launch({executablePath:CHROME_BIN,args});
        try{
            const p=await browser.newPage();
            await p.route("http://127.0.0.1/**",r=>new URL(r.request().url()).pathname==="/test.mjs"?
                r.fulfill({contentType:"text/javascript",path:file}):r.fulfill({contentType:"text/html",body:"<html/>"}));
            await p.goto("http://127.0.0.1/");
            const result=await p.evaluate(verify,{backend,hardware});
            console.log(JSON.stringify(result));results.push(result.response);
        }finally{await browser.close();}
    }
    if(!results[0].every((x,i)=>Math.abs(x-results[1][i])<.003))throw Error("Backend disagreement");
}finally{rmSync(scratch,{recursive:true,force:true});}
