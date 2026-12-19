// Encode a Schwartz tour on a local GPU with fixed simulation time.
// Dependencies: Node 22+, Chromium (CHROME_BIN), ffmpeg with libx264.
// Usage: node record.mjs film.html out.mp4 [width=2560] [fps=30]
import {createServer} from "node:http";
import {spawn} from "node:child_process";
import {once} from "node:events";
import {createReadStream,existsSync,mkdtempSync,rmSync,writeFileSync} from "node:fs";
import {resolve,join} from "node:path";
import {tmpdir} from "node:os";
import {randomUUID} from "node:crypto";

const [page,output,width="2560",rate="30"]=process.argv.slice(2);
const w=Number(width),h=Math.round(w*15/64)*2,fps=Number(rate);
if(!page||!output||!existsSync(page)||existsSync(output)||!Number.isInteger(w)||w%2||w<480||w>4096||
   !Number.isInteger(fps)||fps<15||fps>60)throw Error("Choose an input file, a new output file, even width 480–4096 and 15–60 fps.");
const root=mkdtempSync(join(tmpdir(),"schwartz-capture-"));
const audio=join(root,"score.f32");
const silent=join(root,"frames.mp4");
let browser,encoder,count=0,frames=0,code,encoded,timer,deadline;
const route="/"+randomUUID();
let finish;
const status=new Promise(resolve=>finish=resolve);
const err=error=>finish({error:String(error)});
const worker=(async function run(w,h,rate,root){
    const send=async(path,data)=>{
        const res=await fetch(root+path,{method:"POST",body:data});
        if(!res.ok)throw Error(path+" "+res.status);
    };
    try{
        for(let i=0;i<1800&&!window.film;i++){
            if(document.querySelector("#progress")?.hidden)throw Error(document.querySelector("#state").textContent);
            await new Promise(resolve=>setTimeout(resolve,50));
        }
        const f=window.film,e=f.e,gl=e.device.gl;
        const total=f.duration*rate;
        const {left,right,rate:sampleRate}=f.renderAudio();
        if(sampleRate!==24000||left.length!==f.duration*sampleRate)throw Error("Incorrect audio length");
        const stereo=new Float32Array(2*left.length);
        for(let i=0;i<left.length;i++){stereo[i*2]=left[i];stereo[i*2+1]=right[i]}
        await send("/audio",stereo);
        e.canvas.width=w;e.canvas.height=h;e.reset=true;
        const pixels=new Uint8Array(w*h*4),samples=[];
        for(let i=0;i<total;i++){
            const cut=i%(rate*f.step)===0;
            f.draw(i===0?0:1/rate);
            // After a cut, fill temporal history with subpixel samples
            // of the exact same instant. This never advances the clock.
            if(cut)for(let k=0;k<8;k++)f.draw(0);
            gl.readPixels(0,0,w,h,gl.RGBA,gl.UNSIGNED_BYTE,pixels);
            if(gl.getError()!==0||gl.isContextLost())throw Error("Readback failed at "+i);
            if(i%rate===0)samples.push([i,f.time,e.stats[1],e.stats[2],e.stats[3]]);
            await send("/frame/"+i,pixels);
        }
        await send("/done",JSON.stringify({name:e.device.name,samples}));
    }catch(error){await send("/error",String(error.stack))}
}).toString();
async function body(req,limit){
    let n=0,parts=[];
    for await(const b of req){
        if((n+=b.length)>limit)throw Error("Oversized upload");
        parts.push(b);
    }
    return Buffer.concat(parts);
}
const server=createServer(async(req,res)=>{
    const path=req.url;
    try{
        if(req.method==="GET"&&path===route+"?capture"){
            res.setHeader("Content-Type","text/html; charset=utf-8");
            const stream=createReadStream(page);
            stream.pipe(res,{end:false});
            stream.on("end",()=>res.end("<script>("+worker+")("+[w,h,fps,JSON.stringify(route)].join(",")+")</script>"));
            stream.on("error",err);
            return;
        }
        if(req.method!=="POST"||!path.startsWith(route+"/")){
            res.writeHead(404);res.end();return;
        }
        if(path===route+"/audio" && !encoder){
            const pcm=await body(req,128<<20);
            if(pcm.length%192000!==0)throw Error("Invalid score");
            writeFileSync(audio,pcm);
            frames=pcm.length*fps/192000;
            encoder=spawn("ffmpeg",["-nostdin","-v","error","-f","rawvideo","-pix_fmt","rgba","-s",w+"x"+h,
                "-r",String(fps),"-i","pipe:0","-an","-vf","vflip,scale=out_color_matrix=bt709:out_range=tv,format=yuv420p",
                "-colorspace","bt709","-color_primaries","bt709","-color_trc","bt709","-c:v","libx264",
                "-threads","5","-preset","fast","-crf","15","-g",String(4*fps),"-force_key_frames","expr:gte(t,n_forced*4)",silent],
                {stdio:["pipe","ignore","inherit"]});
            encoder.stdin.on("error",err);
            encoder.on("error",err);
            encoded=once(encoder,"close");
        }else if(path===route+"/frame/"+count && encoder && count<frames && Number(req.headers["content-length"])===w*h*4){
            for await(const part of req)if(!encoder.stdin.write(part))await once(encoder.stdin,"drain");
            if(++count%(2*fps)===0)console.log(count+"/"+frames,new Date().toISOString());
        }else if(path===route+"/done"&&count===frames){
            finish(JSON.parse(await body(req,1<<20)));
        }else if(path===route+"/error"){
            err(await body(req,1<<18));
        }else throw Error("Unexpected capture request");
        clearTimeout(timer);
        timer=setTimeout(()=>err("Browser timed out"),120000);
        res.end("OK");
    }catch(e){res.writeHead(500);res.end();err(e);}
});
try{
    server.listen(0,"127.0.0.1");
    await once(server,"listening");
    const flags=["--headless","--disable-dev-shm-usage","--enable-gpu","--no-first-run",
        "--no-default-browser-check","--disable-background-networking","--user-data-dir="+join(root,"profile"),
        "--window-size="+w+","+(h+130)];
    if(process.env.SCHWARTZ_VULKAN)flags.push("--use-angle=vulkan","--enable-features=Vulkan",
        "--disable-vulkan-surface","--ignore-gpu-blocklist");
    const url="http://127.0.0.1:"+server.address().port+route+"?capture";
    browser=spawn(process.env.CHROME_BIN||"chromium",[...flags,url],{stdio:["ignore","ignore","inherit"]});
    browser.on("error",err);
    const closed=once(browser,"exit");
    browser.on("exit",()=>err("Browser closed early"));
    deadline=setTimeout(()=>err("Capture timeout"),3600000);
    const result=await status;
    browser.kill();
    await closed;
    if(result.error)throw Error(result.error);
    encoder.stdin.end();
    [code]=await encoded;
    if(code!==0||!frames||count!==frames)throw Error("Incomplete video");
    const mux=spawn("ffmpeg",["-v","error","-nostdin","-i",silent,"-f","f32le","-ar","24000","-ac","2",
        "-i",audio,"-c:v","copy","-c:a","aac","-b:a","192k","-ar","48000","-movflags","+faststart",resolve(output)],
        {stdio:["ignore","ignore","inherit"]});
    [code]=await once(mux,"close");
    if(code!==0)throw Error("Mux failed");
    console.log(JSON.stringify({w,h,fps,count,...result}));
}finally{
    clearTimeout(deadline);clearTimeout(timer);
    browser?.kill();encoder?.kill();
    server.closeAllConnections();server.close();
    rmSync(root,{recursive:true,force:true,maxRetries:5,retryDelay:300});
}
