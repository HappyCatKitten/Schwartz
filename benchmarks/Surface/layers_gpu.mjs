// Compare identical cameras and light rigs on both browser renderers.
// Build with python3 examples/materials/pack.py --layers dist/Dynamo-layers.html
// node benchmarks/Surface/layers_gpu.mjs dist/Dynamo-layers.html --hardware --out dist/layers
import assert from "node:assert/strict";
import {spawn} from "node:child_process";
import {once} from "node:events";
import {createHash} from "node:crypto";
import {mkdirSync,readFileSync,writeFileSync} from "node:fs";
import {join,resolve} from "node:path";
import {pathToFileURL} from "node:url";
import {parseArgs} from "node:util";
import {readFrame} from "../../tests/webgpu_web.mjs";

const {values:flags,positionals:[pageFile]}=parseArgs({allowPositionals:true,options:{
    hardware:{type:"boolean"},video:{type:"boolean"},width:{type:"string",default:"960"},
    out:{type:"string"},frames:{type:"string",default:"48"},backend:{type:"string",default:"both"},
    fps:{type:"string",default:"30"},start:{type:"string",default:"17"}
}});
assert.ok(pageFile&&flags.out,"Supply a packed layered Dynamo page and --out directory");
const backends=flags.backend==="both"?["webgpu","webgl2"]:[flags.backend];
assert.ok(backends.every(b=>["webgpu","webgl2"].includes(b)));
const width=Number(flags.width),height=width*9/16,frames=Number(flags.frames);
const fps=Number(flags.fps),start=Number(flags.start);
assert.ok([30,60].includes(fps),"Use --fps 30 or --fps 60");
assert.ok(Number.isFinite(start)&&start>=0&&start<32&&
    Math.floor(start/8)===Math.floor((start+(frames-1)/fps)/8),"Motion samples must fit within one eight-second shot");
assert.ok(Number.isInteger(width)&&width%32===0&&width>=320&&width<=3840,"Use a 16:9 width divisible by 32");
assert.ok(Number.isInteger(frames)&&frames>=12&&frames<=240,"Use 12 to 240 moving samples");
const out=resolve(flags.out),url=pathToFileURL(resolve(pageFile)).href;
const sha=data=>createHash("sha256").update(data).digest("hex");
const {CHROME_BIN,SCHWARTZ_PLAYWRIGHT}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");

// All metrics use the pre-presentation RGBA8 bytes. Presentation, PNG
// compression and optional H.264 encoding cannot affect the measurements.
async function shot({finish,time,count,advance,video}){
    const {film}=window,{e}=film,d=e.device;
    const {width:w,height:h}=e.canvas;
    const canvas=Object.assign(document.createElement("canvas"),{width:w,height:h});
    const ctx=canvas.getContext("2d");
    function png(rgba){
        ctx.putImageData(new ImageData(new Uint8ClampedArray(rgba.buffer),w,h),0,0);
        return canvas.toDataURL("image/png").split(",")[1];
    }
    async function readOptics(){
        const gl=d.gl;
        if(gl){
            const saved=gl.getParameter(gl.READ_FRAMEBUFFER_BINDING);
            const bytes=new Uint8Array(w*h*4);
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,d.targets[6].fbo);
            const attachment=gl.getParameter(gl.READ_BUFFER);
            gl.readBuffer(gl.COLOR_ATTACHMENT3);
            gl.readPixels(0,0,w,h,gl.RGBA,gl.UNSIGNED_BYTE,bytes);
            gl.readBuffer(attachment);
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,saved);
            return bytes;
        }
        const {gpu}=d,texture=d.textures[39].tex;
        if(texture.width!==w||texture.height!==h)throw Error("Unexpected render scale");
        const stride=Math.ceil(w/64)*256;
        const buffer=gpu.createBuffer({size:stride*h,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
        try{
            const encoder=gpu.createCommandEncoder();
            encoder.copyTextureToBuffer({texture},{buffer,bytesPerRow:stride},[w,h]);
            gpu.queue.submit([encoder.finish()]);
            await buffer.mapAsync(GPUMapMode.READ);
            const raw=new Uint8Array(buffer.getMappedRange()),bytes=new Uint8Array(w*h*4);
            for(let y=0;y<h;y++)bytes.set(raw.subarray(y*stride,y*stride+w*4),y*w*4);
            return bytes;
        }finally{buffer.destroy();}
    }
    const channel=document.getElementById("layers")?13:12;
    film.setFinish(channel===13?(finish==="base"?"graph":"layers"):finish);
    film.seek(time);
    for(let i=0;i<16;i++){
        film.draw();
        if(d.gpu&&i%4===3)await d.gpu.queue.onSubmittedWorkDone();
    }
    const cameras=[],triangles=[],series=[];
    const temporal=new Uint32Array(256);
    let last,previous,saved,clipped=0,second=0,rough=0,changed=0,sum=0;
    const index=advance?Math.floor(count/2):count-1;
    for(let frame=0;frame<count;frame++){
        film.draw(frame===0?0:advance);
        const rgba=await window.readFrame(e);
        cameras.push([...e.camera]);
        triangles.push(e.stats[4]);
        let error=0,large=0;
        for(let i=0;i<rgba.length;i+=4){
            if(rgba[i]===255&&rgba[i+1]===255&&rgba[i+2]===255)clipped++;
            if(!previous)continue;
            // Absolute temporal second difference, in display luma codes.
            // This statistic includes real motion, so compare paired paths.
            const a=rgba[i]-2*last[i]+previous[i];
            const b=rgba[i+1]-2*last[i+1]+previous[i+1];
            const c=rgba[i+2]-2*last[i+2]+previous[i+2];
            const v=Math.abs(0.2126*a+0.7152*b+0.0722*c)*0.5;
            error+=v;
            temporal[Math.min(255,Math.round(v))]++;
            if(v>32)large++;
        }
        if(previous){
            second+=error;
            rough+=large;
            series.push([error/(w*h),large/(w*h)]);
        }
        previous=last;
        last=rgba;
        if(index===frame)saved=rgba;
        if(video)await window.pushFrame(png(rgba));
    }
    const layer=await readOptics();
    let markers=0,coat=0,aniso=0,water=0;
    for(let i=0;i<layer.length;i+=4){
        if(layer[i+3]!==1)continue;
        markers++;
        const value=layer[i]|(layer[i+1]<<8)|(layer[i+2]<<16);
        if(value&31)coat++;
        if((value>>10)&31)aniso++;
        if((value>>15)&3)water++;
    }
    if(finish==="base"){
        window.original=saved;
    }else{
        for(let i=0;i<saved.length;i+=4){
            let delta=0;
            for(let j=0;j<3;j++)delta+=Math.abs(saved[i+j]-window.original[i+j]);
            sum+=delta;
            if(delta>=12)changed++;
        }
        window.original=null;
    }
    const actors=e.actors.map(row=>Array.from(row));
    const selector=actors[1][channel];
    actors[1][channel]=0;
    const samples=(count-2)*w*h;
    let p99=0,n=temporal[0];
    while(n<samples*.99)n+=temporal[++p99];
    if(d.error||d.gl&&(d.gl.isContextLost()||d.gl.getError()))throw Error("Rendering failed");
    return {image:png(saved),poses:{cameras,actors,settings:Array.from(e.settings),triangles},
        width:w,height:h,selector,device:d.name,backend:e.backend,savedFrame:index,markers,coat,aniso,water,
        clipped:clipped/(w*h*count),temporal:{mean:second/samples,p99,over32:rough/samples,series},
        comparison:finish==="base"?null:{mae:sum/(w*h*3),changed:changed/(w*h)}};
}

const browser=await chromium.launch({executablePath:CHROME_BIN,args:[
    "--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-gpu","--enable-features=Vulkan",
    ...(flags.hardware?["--use-angle=vulkan","--use-vulkan=native"]:
        ["--use-angle=swiftshader","--enable-unsafe-swiftshader","--use-vulkan=swiftshader"])]});
const report={schema:1,page:sha(readFileSync(pageFile)),browser:browser.version(),
    resolution:[width,height],movingFps:fps,frames,hardware:!!flags.hardware,tests:[]};
try{
    for(const backend of backends){
        const folder=join(out,backend);
        mkdirSync(folder,{recursive:true});
        const errors=[],page=await browser.newPage({viewport:{width,height},deviceScaleFactor:1});
        page.on("pageerror",error=>errors.push(String(error)));
        page.on("console",msg=>{if(msg.type()==="error")errors.push(msg.text())});
        let encoder;
        if(flags.video)await page.exposeFunction("pushFrame",async base64=>{
            if(!encoder.stdin.write(Buffer.from(base64,"base64")))await once(encoder.stdin,"drain");
        });
        await page.goto(url+"?capture&finish=base&backend="+backend);
        await page.waitForFunction(()=>window.film||document.querySelector("#wait").dataset.failed);
        assert.deepEqual(errors,[]);
        await page.addScriptTag({content:"function check(ok,msg){if(!ok)throw Error(msg)}\n"+readFrame.toString()});
        for(const [name,time,advance] of [["mid",0,0],["macro",8,0],["moving",start,1/fps]]){
            const row={name,backend,time,advance};
            let reference;
            for(const finish of ["base","graph"]){
                const suffix=finish==="base"?"before":"after";
                const stem=join(folder,name+"-"+suffix);
                const video=!!advance&&!!flags.video;
                if(video)encoder=spawn("ffmpeg",["-loglevel","error","-y","-f","image2pipe","-vcodec","png",
                    "-framerate",String(fps),"-i","pipe:0","-an","-threads","2","-c:v","libx264","-crf","16",
                    "-pix_fmt","yuv420p","-movflags","+faststart",stem+".mp4"],{stdio:["pipe","ignore","inherit"]});
                let capture;
                try{
                    capture=await page.evaluate(shot,{finish,time,advance,count:advance?frames:6,video});
                }finally{
                    if(video){
                        encoder.stdin.end();
                        const [status]=await once(encoder,"close");
                        assert.equal(status,0,"ffmpeg failed");
                    }
                }
                const {image,poses,...stats}=capture;
                assert.deepEqual(errors,[]);
                if(flags.hardware)assert.doesNotMatch(stats.device,/swiftshader|llvmpipe|software/i);
                assert.deepEqual([stats.backend,stats.width,stats.height],[backend,width,height]);
                assert.ok(Math.min(...poses.triangles)>40000,"Missing rotor geometry");
                if(!reference)reference=poses;
                else assert.deepEqual(poses,reference,"Camera, geometry or lighting changed");
                const png=Buffer.from(image,"base64");
                writeFileSync(stem+".png",png);
                row[suffix]={...stats,png:sha(png)};
            }
            row.poseHash=sha(JSON.stringify(reference));
            row.camera=reference.cameras[row.after.savedFrame];
            const {before,after}=row;
            assert.equal(before.selector,0);
            assert.equal(after.selector,1);
            assert.equal(before.markers,0,"Baseline should have no active optical records");
            assert.ok(after.markers>width*height*.01&&after.coat>0&&after.aniso>0,"Missing optical materials");
            assert.ok(after.comparison.mae>.1&&after.comparison.changed>.002,"Unchanged image");
            if(advance)assert.notDeepEqual(reference.cameras.at(0),reference.cameras.at(-1));
            if(name==="mid")assert.ok(after.water>0,"Missing wet film");
            assert.ok(after.clipped<=before.clipped+.01,"White clipping increased by over one percentage point");
            assert.ok(after.temporal.mean<=before.temporal.mean*1.6+1,"Excessive temporal variation");
            assert.ok(after.temporal.over32<=before.temporal.over32*1.8+.005,"Large brightness excursions");
            console.log(backend,name,after.comparison,"temporal",before.temporal.mean,after.temporal.mean);
            report.tests.push(row);
        }
        await page.evaluate(()=>film.dispose());
        await page.close();
    }
    writeFileSync(join(out,"results.json"),JSON.stringify(report,null,2)+"\n");
}finally{await browser.close();}
