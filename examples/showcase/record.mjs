// Encode a Schwartz tour on a local GPU with fixed simulation time.
// Dependencies: Node 22+, Chromium (CHROME_BIN), ffmpeg with libx264.
// Usage: node record.mjs film.html out.mp4 [width=2560] [fps=30]
// Neon Run at 2.2:1: node record.mjs "Neon Run.html" movie.mp4 2640 60
// A ?capture page publishes window.film with duration and step in seconds,
// synchronous draw(deltaSeconds), and renderAudio() returning {left,right,rate}
// or a promise for it. Supply the engine as e, or a canvas and WebGL context
// as canvas and gl. Tours default to 32:15 unless film.aspect is specified.
import {createServer} from "node:http";
import {spawn} from "node:child_process";
import {once} from "node:events";
import {createReadStream,createWriteStream,existsSync,linkSync,mkdtempSync,rmSync} from "node:fs";
import {pipeline} from "node:stream/promises";
import {resolve,join,dirname} from "node:path";
import {tmpdir} from "node:os";
import {randomUUID,createHash} from "node:crypto";

const [page,output,width="2560",rate="30"]=process.argv.slice(2);
const w=Number(width),fps=Number(rate);
if(!page||!output||!existsSync(page)||existsSync(output)||!Number.isInteger(w)||w%2||w<480||w>4096||
   !Number.isInteger(fps)||fps<15||fps>60)throw Error("Choose an input file, a new output file, even width 480–4096 and 15–60 fps.");
const root=mkdtempSync(join(tmpdir(),"schwartz-capture-"));
const audio=join(root,"score.f32");
// Stage beside the destination so even a long recording stays off the
// browser's temporary filesystem. Publish the completed file exclusively.
const movie=join(dirname(resolve(output)),".schwartz-"+randomUUID()+".mp4");
let browser,encoder,connection,count=0,frames=0,h,step,sampleRate,audioBytes,encoded,timer,deadline;
const route="/"+randomUUID();
let finish;
const status=new Promise(resolve=>finish=resolve);
const err=error=>finish({error:String(error)});
process.once("SIGINT",()=>err("Interrupted"));
process.once("SIGTERM",()=>err("Terminated"));
const worker=(async function run(w,rate,root){
    const send=async(path,data)=>{
        const res=await fetch(root+path,{method:"POST",body:data});
        if(!res.ok)throw Error(path+" "+res.status);
        return res.text();
    };
    try{
        for(let i=0;i<1800&&!window.film;i++){
            if(document.querySelector("#progress")?.hidden)throw Error(document.querySelector("#state").textContent);
            await new Promise(resolve=>setTimeout(resolve,50));
        }
        const f=window.film,e=f?.e;
        const canvas=e?.canvas??f?.canvas,gl=e?.device?.gl??f?.gl;
        if(!canvas||(!gl&&e?.backend!=="webgpu")||!f.draw||!f.renderAudio)throw Error("Missing film capture interface");
        const {duration,step=duration,aspect=32/15}=f;
        const total=Math.round(duration*rate);
        async function prepare(){
            const {left,right,rate:sampleRate}=await f.renderAudio();
            if(left.length!==Math.round(duration*sampleRate)||right.length!==left.length)
                throw Error("Incorrect audio length");
            const height=await send("/setup",JSON.stringify({duration,step,aspect,sampleRate}));
            const stereo=new Float32Array(2*left.length);
            for(let i=0;i<left.length;i++){
                if(!Number.isFinite(left[i])||!Number.isFinite(right[i]))throw Error("Nonfinite audio");
                stereo[i*2]=left[i];stereo[i*2+1]=right[i];
            }
            await send("/audio",stereo);
            return Number(height);
        }
        const h=await prepare();
        canvas.width=w;canvas.height=h;
        if(e)e.reset=true;
        // Chromium can retain a separate fetch request body per frame.
        // Transfer one frame at a time through the same binary socket.
        const sink=new WebSocket("ws://"+location.host+root+"/frames");
        const ready=event=>new Promise((resolve,reject)=>{
            sink[event]=resolve;
            sink.onerror=sink.onclose=()=>reject(Error("Frame stream disconnected"));
        });
        await ready("onopen");
        const samples=[];
        let pixels;
        // The encoder expects bottom-up RGBA. Flip WebGPU canvas copies here
        // to use the same FFmpeg graph and the same per-frame backpressure.
        const readback=gl?null:new OffscreenCanvas(w,h).getContext("2d",{willReadFrequently:true});
        if(gl)pixels=new Uint8Array(w*h*4);
        else readback.setTransform(1,0,0,-1,0,h);
        let last=-1;
        for(let i=0;i<total;i++){
            const shot=Math.floor((i/rate+1e-8)/step),cut=shot!==last;
            last=shot;
            f.draw(i===0?0:1/rate);
            // After a cut, fill temporal history with subpixel samples
            // of the exact same instant. This never advances the clock.
            if(cut)for(let k=0;k<8;k++)f.draw(0);
            if(canvas.width!==w||canvas.height!==h)throw Error("Unexpected canvas size");
            if(gl){
                if(gl.drawingBufferWidth!==w||gl.drawingBufferHeight!==h)throw Error("Unexpected framebuffer size");
                gl.readPixels(0,0,w,h,gl.RGBA,gl.UNSIGNED_BYTE,pixels);
                if(gl.getError()!==0||gl.isContextLost())throw Error("Readback failed at "+i);
            }else{
                readback.drawImage(canvas,0,0);
                pixels=readback.getImageData(0,0,w,h).data;
                if(e.device.error)throw e.device.error;
            }
            if(i%rate===0)samples.push([i,f.time??i/rate,e?.stats?.[1],e?.stats?.[2],e?.stats?.[3]]);
            // Wait until FFmpeg accepts this frame before reusing the pixel buffer.
            const accepted=ready("onmessage");
            sink.send(pixels);
            await accepted;
        }
        sink.close();
        await send("/done",JSON.stringify({name:e?.device?.name??document.title,samples}));
    }catch(error){await send("/error",String(error.stack??error))}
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
            stream.on("end",()=>res.end("<script>("+worker+")("+[w,fps,JSON.stringify(route)].join(",")+")</script>"));
            stream.on("error",err);
            return;
        }
        if(req.method!=="POST"||!path.startsWith(route+"/")){
            res.writeHead(404);res.end();return;
        }
        if(path===route+"/setup"&&!frames){
            const config=JSON.parse(await body(req,1024));
            const {duration,aspect}=config;
            ({sampleRate,step}=config);
            frames=Math.round(duration*fps);
            h=Math.round(w/(2*aspect))*2;
            audioBytes=Math.round(duration*sampleRate)*8;
            if(!Number.isFinite(duration)||frames<1||!Number.isFinite(step)||step<=0||
               !Number.isFinite(aspect)||h<16||h>4096||!Number.isInteger(sampleRate)||
               sampleRate<8000||sampleRate>192000||audioBytes>(128<<20))
                throw Error("Invalid film timing, aspect or audio format");
        }else if(path===route+"/audio"&&frames&&!encoder&&Number(req.headers["content-length"])===audioBytes){
            await pipeline(req,createWriteStream(audio,{flags:"wx"}));
            encoder=spawn("ffmpeg",["-nostdin","-v","error","-f","rawvideo","-pix_fmt","rgba","-s",w+"x"+h,
                "-r",String(fps),"-i","pipe:0","-f","f32le","-ar",String(sampleRate),"-ac","2","-i",audio,
                "-filter_threads","2","-vf","vflip,scale=out_color_matrix=bt709:out_range=tv,format=yuv420p",
                "-colorspace","bt709","-color_primaries","bt709","-color_trc","bt709","-c:v","libx264",
                "-threads:v","5","-preset","fast","-crf","15","-g",String(Math.max(1,Math.round(step*fps))),
                "-force_key_frames","expr:gte(t,n_forced*"+step+")","-c:a","aac","-b:a","192k","-ar","48000",
                "-movflags","+faststart",movie],{stdio:["pipe","ignore","inherit"]});
            encoder.stdin.on("error",err);
            encoder.on("error",err);
            encoded=new Promise(done=>encoder.once("close",code=>{
                if(code!==0)err("Video encoder exited with code "+code);
                done(code);
            }));
        }else if(path===route+"/done"&&encoder&&count===frames){
            finish(JSON.parse(await body(req,1<<20)));
        }else if(path===route+"/error"){
            err(await body(req,1<<18));
        }else throw Error("Unexpected capture request");
        watchdog();
        if(path===route+"/setup")res.end(String(h));
        else {res.writeHead(204);res.end()}
    }catch(e){res.writeHead(500);res.end();err(e);}
});
function watchdog(){
    clearTimeout(timer);
    timer=setTimeout(()=>err("Browser timed out"),120000);
}

// This loopback endpoint accepts only the recorder's binary messages.
// A browser may fragment one message across several masked WebSocket
// frames. TCP can split headers anywhere or combine many frames at once.
// Retain one header and write each unmasked chunk directly to FFmpeg.
async function receive(socket){
    const header=Buffer.alloc(14),ack=Buffer.from([0x81,1,43]);
    const size=w*h*4;
    let used=0,need=2,left=0,mask,phase,fin,bytes=0;
    for await(const buf of socket){
        for(let i=0;i<buf.length;){
            if(!left){
                const n=Math.min(need-used,buf.length-i);
                buf.copy(header,used,i,i+n);
                i+=n;used+=n;
                if(used<need)continue;
                const len=header[1]&127;
                if(need===2){
                    if(header[0]===0x88&&count===frames){
                        socket.end(Buffer.from([0x88,0]));
                        return;
                    }
                    if(!(header[1]&128)||(header[0]&127)!==(bytes?0:2)||count>=frames)
                        throw Error("Unexpected WebSocket message");
                    fin=!!(header[0]&128);
                    need=6+(len===127?8:len===126?2:0);
                    continue;
                }
                left=len===127?Number(header.readBigUInt64BE(2)):len===126?header.readUInt16BE(2):len;
                if(!left||left>size-bytes||fin!==(left+bytes===size))throw Error("Invalid frame length");
                mask=header.subarray(need-4,need);
                phase=used=0;need=2;
            }
            const n=Math.min(left,buf.length-i);
            const part=buf.subarray(i,i+n);
            for(let j=0;j<n;j++)part[j]^=mask[(phase+j)&3];
            if(!encoder.stdin.write(part))await once(encoder.stdin,"drain");
            phase+=n;bytes+=n;left-=n;i+=n;
            if(bytes===size){
                bytes=0;
                if(++count%(2*fps)===0)console.log(count+"/"+frames,new Date().toISOString());
                watchdog();
                socket.write(ack);
            }
        }
    }
    if(count!==frames)throw Error("Disconnected during capture");
}
server.on("upgrade",(req,socket,head)=>{
    const key=req.headers["sec-websocket-key"];
    if(!encoder||connection||req.url!==route+"/frames"||!key)return socket.destroy();
    connection=socket;
    const accept=createHash("sha1").update(key+"258EAFA5-E914-47DA-95CA-C5AB0DC85B11").digest("base64");
    socket.write("HTTP/1.1 101 Switching Protocols\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n"+
        "Sec-WebSocket-Accept: "+accept+"\r\n\r\n");
    if(head.length)socket.unshift(head);
    receive(socket).catch(err);
});
try{
    server.listen(0,"127.0.0.1");
    await once(server,"listening");
    const flags=["--headless","--disable-dev-shm-usage","--enable-gpu","--no-first-run",
        "--no-default-browser-check","--disable-background-networking","--user-data-dir="+join(root,"profile"),
        "--window-size="+w+","+(Math.round(w*15/64)*2+130)];
    if(process.env.SCHWARTZ_VULKAN)flags.push("--use-angle=vulkan","--enable-features=Vulkan",
        "--use-vulkan=native","--ignore-gpu-blocklist");
    if(process.env.SCHWARTZ_WEBGPU)flags.push("--enable-unsafe-webgpu");
    const url="http://127.0.0.1:"+server.address().port+route+"?capture";
    browser=spawn(process.env.CHROME_BIN||"chromium",[...flags,url],{stdio:["ignore","ignore","inherit"]});
    browser.on("error",err);
    const closed=new Promise(done=>browser.once("close",done));
    browser.on("exit",()=>err("Browser closed early"));
    watchdog();
    deadline=setTimeout(()=>err("Capture timeout"),3600000);
    const result=await status;
    browser.kill();
    await closed;
    if(result.error)throw Error(result.error);
    encoder.stdin.end();
    if((await encoded)!==0||!frames||count!==frames)throw Error("Incomplete video");
    linkSync(movie,resolve(output));
    console.log(JSON.stringify({w,h,fps,count,sampleRate,...result}));
}finally{
    clearTimeout(deadline);clearTimeout(timer);
    connection?.destroy();browser?.kill();encoder?.kill();
    server.closeAllConnections();server.close();
    rmSync(movie,{force:true});
    rmSync(root,{recursive:true,force:true,maxRetries:5,retryDelay:300});
}
