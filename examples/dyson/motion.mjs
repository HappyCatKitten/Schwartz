// Render four synchronized one-second excerpts at half speed in two builds.
// Each panel uses a 1:1 crop of a native 1280 × 600 frame. FFmpeg
// assembles pairs of lossless frames before encoding the final clip.
import {spawn} from "node:child_process";
import {once} from "node:events";
import {resolve} from "node:path";
import {pathToFileURL} from "node:url";
import {existsSync} from "node:fs";

const [before,after,output]=process.argv.slice(2);
if(!before||!after||!output?.endsWith(".mp4")||existsSync(output))
    throw Error("Supply two packed Dyson Sphere HTML files and a new Motion.mp4 path.");
const {CHROME_BIN,SCHWARTZ_PLAYWRIGHT,SCHWARTZ_VULKAN}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,args:[
    "--disable-dev-shm-usage","--enable-unsafe-webgpu","--enable-gpu",
    ...(SCHWARTZ_VULKAN?["--ignore-gpu-blocklist","--use-angle=vulkan",
        "--enable-features=Vulkan","--use-vulkan=native"]:[])
]});
// Start time and crop left edge for the moon, impeller, convoy and rails.
const cuts=[[.1,116],[5.3,462],[16,508],[28,356]];
const filter=[
    "tile=2x1:nb_frames=2","pad=1138:546:0:54:color=0x090c12",
    "drawbox=x=567:y=0:w=2:h=546:color=0x090c12:t=fill",
    "drawtext=font='DejaVu Sans Bold':fontsize=18:x=20:y=16:fontcolor=white:text='SCHWARTZ   /   Previous'",
    "drawtext=font='DejaVu Sans Bold':fontsize=18:x=588:y=16:fontcolor=0xffac82:text='SCHWARTZ   /   Updated'",
    "drawtext=font='DejaVu Sans':fontsize=16:x=w-112:y=18:fontcolor=white:text='0.5x speed'",
    "format=yuv420p"
].join(",");
let encoder;
try{
    const scenes=[];
    for(const file of [before,after]){
        const page=await browser.newPage({offline:true,viewport:{width:1280,height:600}});
        await page.goto(pathToFileURL(resolve(file)).href+"?capture&backend=webgpu");
        await page.waitForFunction(()=>window.film||document.querySelector("#wait[data-failed]"));
        await page.evaluate(cuts=>{
            if(!window.film)throw Error(document.querySelector("#wait").textContent);
            const {e,seek,draw}=film;
            if(e.canvas.width!==1280||e.canvas.height!==600||e.backend!=="webgpu")
                throw Error("Expected WebGPU at 1280 × 600");
            const crop=document.createElement("canvas");
            crop.width=568;crop.height=492;
            window.captureFrame=n=>{
                const [start,left]=cuts[Math.floor(n/60)],frame=n%60;
                if(frame)draw(1/60);
                else{
                    e.api.rewind_effects();
                    seek(start);
                    for(let i=0;i<8;i++)draw(0);
                }
                if(Math.abs(film.time-start-frame/60)>.001||e.device.error)
                    throw Error("Lost synchronization at frame "+n);
                crop.getContext("2d").drawImage(e.canvas,left,54,568,492,0,0,568,492);
                return crop.toDataURL();
            };
        },cuts);
        scenes.push(page);
    }
    encoder=spawn("ffmpeg",["-nostdin","-v","error","-n","-f","image2pipe","-framerate","60","-i","-",
        "-filter_threads","2","-vf",filter,"-threads","4","-c:v","libx264","-preset","medium",
        "-crf","16","-maxrate","4400k","-bufsize","5400k","-movflags","+faststart",resolve(output)],
        {stdio:["pipe","ignore","inherit"]});
    const finished=once(encoder,"close");
    for(let n=0;n<cuts.length*60;n++){
        for(const view of scenes){
            const frame=await view.evaluate(i=>window.captureFrame(i),n);
            const data=Buffer.from(frame.split(",")[1],"base64");
            await new Promise((ok,fail)=>encoder.stdin.write(data,error=>error?fail(error):ok()));
        }
    }
    encoder.stdin.end();
    const [code]=await finished;
    if(code!==0)throw Error("FFmpeg failed to encode the comparison.");
}finally{
    encoder?.kill();
    await browser.close();
}
