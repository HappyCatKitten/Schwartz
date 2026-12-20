// G-buffer pixel checks on one mesh with 24 independently styled swatches.
//   node tests/material_graph.mjs [--hardware] [--extended]
import {execFileSync} from "node:child_process";
import {mkdtempSync,readFileSync,rmSync,writeFileSync} from "node:fs";
import {tmpdir} from "node:os";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";

const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const root=fileURLToPath(new URL("../",import.meta.url));
const hardware=process.argv.includes("--hardware");

function build(dir){
    const run=(command,args)=>execFileSync(command,args,{cwd:root,stdio:"inherit"});
    run("cargo",["run","--release","--example","dynamo","--features","levels,clusters","--",dir]);
    const graph=JSON.parse(readFileSync(join(root,"examples/materials/dynamo.json")));
    Object.assign(graph.nodes,{
        decoded:["linear","vertex"],roundTrip:["srgb","decoded"],slope:["mul","world.x",.2],
        wide:["width","uv"],magnitude:["length",[.3,.4]],unitPair:["vec2",.3,.4],
        sum:["add","unitPair",.2],low:["min",.6,"sum.y"],high:["max",.3,"sum.x"],
        negative:["sub","low",1],positive:["abs","negative"],half:["div","positive",2],
        swatch:["vec3","high","half","magnitude"],test:["sin",1.3],waves:["fract","test"],
        step:["floor","test"],bound:["saturate","test"],normalView:["add","normal.z",0],
    });
    Object.assign(graph.styles,{
        22:{base:"roundTrip",ao:.72,roughness:.64,metallic:.28},
        23:{base:[.213,.544,.291],emission:3},
        24:{base:"base",height:"slope",metallic:"metallic",roughness:"roughness"},
        25:{base:[-1,2,.5],roughness:-1,metallic:3,ao:-.2,emission:500},
        26:{base:"swatch",roughness:"normalView"},
        27:{base:"wide.xyx",roughness:"bound",metallic:"step",ao:"waves"},
    });
    const path=join(dir,"test.json");
    writeFileSync(path,JSON.stringify(graph));
    const modules="visibility_buffer,upscale"+(process.argv.includes("--extended")?
        ",surfaces,texture_stream,canopy,stellar,finishes,coatings,weather,rect_lights":"");
    run(PYTHON||"python3",["build.py","--modules",modules,
        "--level",join(dir,"swatches.scw"),"--virtual","0="+join(dir,"swatches.scmesh"),
        "--materials",path,"--compact","--sdk-only","--sdk",join(dir,"test.mjs")]);
}

async function exercise(hardware){
    const {createEngine}=await import("/test.mjs");
    const width=1024,height=384,count=width*height*4;
    const check=(v,m)=>{if(!v)throw Error(m)};
    const results={},errors=[];
    async function read(e,slot){
        const {gl,targets,gpu,textures}=e.device;
        if(gl){
            const raw=new Uint8Array(count),bytes=new Uint8Array(count);
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,targets[6].fbo);
            gl.readBuffer(gl.COLOR_ATTACHMENT0+slot-6);
            gl.readPixels(0,0,width,height,gl.RGBA,gl.UNSIGNED_BYTE,raw);
            gl.readBuffer(gl.COLOR_ATTACHMENT0);
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,null);
            check(gl.getError()===gl.NO_ERROR,"GL readback");
            for(let y=0;y<height;y++)bytes.set(raw.subarray(y*4*width,(y+1)*4*width),(height-y-1)*width*4);
            return bytes;
        }
        const buffer=gpu.createBuffer({size:count,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
        try{
            const encoder=gpu.createCommandEncoder();
            encoder.copyTextureToBuffer({texture:textures[slot].tex},{buffer,bytesPerRow:width*4},[width,height]);
            gpu.queue.submit([encoder.finish()]);
            await buffer.mapAsync(GPUMapMode.READ);
            check(!e.device.error&&!errors.length,e.device.error?.message||errors[0]);
            return new Uint8Array(buffer.getMappedRange()).slice();
        }finally{buffer.destroy()}
    }
    const compare=(x,y)=>x.map((a,i)=>{
        const b=y[i];
        let sum=0,large=0;
        for(let j=0;j<a.length;j++){
            const d=a[j]-b[j];sum+=d*d;large+=Math.abs(d)>4;
        }
        return {rms:Math.sqrt(sum/a.length),large};
    });
    let baseline;
    for(const backend of ["webgl2","webgpu"]){
        const canvas=Object.assign(document.createElement("canvas"),{width,height});
        const e=await createEngine(canvas,0,{backend});
        try{
            const h=e.device;
            check(e.backend===backend&&(!hardware||!(/swiftshader|llvmpipe/i.test(h.name)||h.gpu?.adapterInfo?.isFallbackAdapter)),
                "Expected "+backend+", got "+h.name);
            h.gpu?.addEventListener("uncapturederror",event=>errors.push(event.error.message));
            e.quality=2;e.taa=false;e.setRenderScale(100);
            const capture=async()=>{
                e.draw(0);
                return Promise.all([6,7,8].map(slot=>read(e,slot)));
            };
            const sample=await capture();
            const [a,b,c]=sample;
            const expect=(data,col,row,values,limit=1)=>{
                const at=((128*row+64)*width+128*col+64)*4;
                const actual=Array.from(data.subarray(at,at+4));
                check(values.every((v,i)=>v===null||Math.abs(actual[i]-v)<=limit),
                    backend+" swatch "+col+","+row+" expected "+values+" got "+actual);
            };
            expect(c,4,0,[1,0,255*Math.log2(5.3)/8]);
            expect(b,6,0,[128,128,.41*255,.84*255]);  // Existing steel style.
            expect(a,7,0,[.3*255,.52*255,.76*255,255]);
            expect(a,0,2,[.3*255,.52*255,.76*255,.72*255],2);
            expect(b,0,2,[128,128,.64*255,.28*255]);
            expect(a,1,2,[.213*255,.544*255,.291*255,255]);
            expect(c,1,2,[1,0,64]);
            expect(b,2,2,[106,128]);
            expect(a,3,2,[0,255,128,0]);
            expect(b,3,2,[128,128,.045*255,255]);
            expect(c,3,2,[1,0,255]);
            expect(a,4,2,[.5*255,.2*255,.5*255,255]);
            expect(a,5,2,[2,2,2,Math.sin(1.3)*255]);
            expect(a,7,2,[.3*255,.52*255,.76*255,255]); // Unassigned positive style.
            const ranges=[];
            for(const col of [0,7]){
                let lo=256,hi=-1;
                for(let y=147;y<237;y++)for(let x=19;x<109;x++){
                    const red=a[(width*y+col*128+x)*4];
                    lo=Math.min(lo,red);hi=Math.max(hi,red);
                }
                ranges.push([lo,hi]);
            }
            check(ranges[0][0]<20&&ranges[0][1]===255&&ranges[1][0]>=135&&ranges[1][1]<=137,
                "Unfiltered minification "+JSON.stringify(ranges));
            results[backend]={adapter:h.name,ranges};
            if(!baseline){baseline=sample;continue}
            const parity=results.parity=compare(baseline,sample);
            check(parity.every(x=>x.rms<1.5),"Backend mismatch "+JSON.stringify(parity));
            e.setVisibilityBuffer(true);
            const viaId=results.visibility=compare(await capture(),sample);
            check(e.visibilityBufferStats().active&&e.visibilityBufferStats().resolveCalls===1,
                "Visibility path inactive "+e.visibilityBufferStats().reason);
            check(viaId.every(x=>x.rms<.8)&&!viaId[2].large,"Visibility mismatch "+JSON.stringify(viaId));
            // Non-uniform scale and oblique projection change the UV gradients.
            e.actors[0][7]=27;e.actors[0][9]=.65;e.actors[0][10]=.81;e.updateActors();
            const rotated=await capture();
            check(e.visibilityBufferStats().active,"Rotated visibility inactive");
            e.setVisibilityBuffer(false);
            const oblique=results.oblique=compare(rotated,await capture());
            check(oblique.every(x=>x.rms<1.5),"Oblique visibility mismatch "+JSON.stringify(oblique));
        }finally{e.dispose()}
    }
    return results;
}

async function main(dir){
    build(dir);
    const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
        args:["--enable-gpu","--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-features=Vulkan",
            ...(hardware?["--use-angle=vulkan","--use-vulkan=native"]:
                ["--use-angle=swiftshader","--use-vulkan=swiftshader","--enable-unsafe-swiftshader"])]});
    try{
        const page=await browser.newPage();
        page.on("console",m=>console.log(m.type(),m.text().slice(0,800)));
        await page.route("http://127.0.0.1/**",r=>r.request().url().endsWith("/test.mjs")?
            r.fulfill({contentType:"text/javascript",path:join(dir,"test.mjs")}):
            r.fulfill({contentType:"text/html",body:"<html/>"}));
        await page.goto("http://127.0.0.1/");
        console.log(JSON.stringify(await page.evaluate(exercise,hardware)));
    }finally{await browser.close()}
}
const directory=mkdtempSync(join(tmpdir(),"schwartz-materials-"));
try{await main(directory)}finally{rmSync(directory,{recursive:true,force:true})}
