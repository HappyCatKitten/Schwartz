// Record matched 60 Hz crops from two served builds of the gallery.
// node examples/showcase/temporal.mjs http://localhost:8000/ http://localhost:8001/ ./Upgrades
// Requires Playwright, Chromium and FFmpeg. Startup flags match tests/showcase.
import {spawn,execFileSync} from "node:child_process";
import {once} from "node:events";
import {mkdirSync,mkdtempSync,rmSync} from "node:fs";
import {join,resolve} from "node:path";
import {tmpdir} from "node:os";
import {pathToFileURL} from "node:url";
const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,SCHWARTZ_VULKAN}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT ?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href : "playwright");
const [before,after,out]=process.argv.slice(2);
if(!out)throw Error("Supply the old gallery URL, new gallery URL and output folder.");
const samples=[
    {name:"rail",scene:"lower-sector",time:9.6,x:243,y:28,scale:67},
    {name:"petals",scene:"namaqualand",time:17.6,x:380,y:129,scale:100}
];
const fps=60,frames=4*fps;
const dir=mkdtempSync(join(tmpdir(),"schwartz-temporal-"));
const args=SCHWARTZ_VULKAN?["--ignore-gpu-blocklist","--use-angle=vulkan",
    "--enable-features=Vulkan","--disable-vulkan-surface"]:[];
const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,args});
const ff=(...opts)=>execFileSync("ffmpeg",["-nostdin","-y","-v","error",...opts]);
async function shoot(root,s,side){
    const tmp=join(dir,side+".mkv");
    const page=await browser.newPage();
    const url=new URL("scenes/"+s.scene+"/?quality=full&capture&light=day",root);
    await page.goto(url.href,{waitUntil:"domcontentloaded"});
    await page.waitForFunction(()=>window.film,null,{timeout:90000});
    const info=await page.evaluate(({time,scale,x,y})=>{
        const e=film.e,gl=e.device.gl;
        const meter=film.inputs.get("meter");
        if(meter?.checked){meter.checked=false;meter.onchange()}
        e.canvas.width=768;e.canvas.height=432;e.resolution=1;e.quality=3;
        e.setRenderScale(scale);e.taa=true;
        film.seek(time);
        e.settings[36]=0;e.updateSettings();
        e.reset=true;
        for(let i=0;i<48;i++)e.draw(0);
        const camera=e.camera.slice();
        const pixels=new Uint8Array(320*180*4);
        const ppr=216/Math.tan(camera[5]*Math.PI/360);
        window.capturePairFrame=offset=>{
            e.camera[3]=camera[3]+offset/ppr;
            e.draw(0);
            gl.readPixels(x,432-y-180,320,180,gl.RGBA,gl.UNSIGNED_BYTE,pixels);
            if(gl.getError()||gl.isContextLost())throw Error("Frame capture failed");
            const chunks=[];
            for(let i=0;i<pixels.length;i+=16384)
                chunks.push(String.fromCharCode(...pixels.subarray(i,i+16384)));
            return btoa(chunks.join(""));
        };
        return [camera,e.lightingStats().width,e.lightingStats().height];
    },s);
    const enc=spawn("ffmpeg",["-y","-v","error","-f","rawvideo","-pix_fmt","rgba","-s","320x180",
        "-framerate",String(fps),"-i","pipe:0","-vf","vflip","-c:v","ffv1","-pix_fmt","bgr0",tmp],
        {stdio:["pipe","ignore","inherit"]});
    const finished=once(enc,"close");
    try{
        for(let i=0;i<frames;i++){
            // Hold the view for 80 frames, then ease through a short yaw and back.
            const offset=22*(1-Math.cos(2*Math.PI*Math.max(0,i-80)/(frames-80)));
            const bytes=Buffer.from(await page.evaluate(d=>window.capturePairFrame(d),offset),"base64");
            if(bytes.length!==320*180*4)throw Error("Incomplete frame");
            if(!enc.stdin.write(bytes))await once(enc.stdin,"drain");
        }
    }finally{
        enc.stdin.end();
        await page.close();
    }
    if((await finished)[0]!==0)throw Error("Video encoder failed");
    const still=join(out,"7-"+s.name+"-"+side+".png");
    ff("-i",tmp,"-vf","scale=1920:1080:flags=bicubic","-frames:v","1",still);
    console.log(s.name,side,info);
    return {tmp,info};
}
try{
    mkdirSync(out,{recursive:true});
    for(const s of samples){
        const a=await shoot(before,s,"before"),b=await shoot(after,s,"after");
        if(JSON.stringify(a.info)!==JSON.stringify(b.info))throw Error("Mismatched views");
        ff("-i",a.tmp,"-i",b.tmp,"-filter_complex",
            "[0:v][1:v]vstack=inputs=2,scale=960:1080:flags=bicubic,format=yuv420p",
            "-c:v","libx264","-preset","medium","-crf","16","-threads","4","-movflags","+faststart",
            join(out,"7-"+s.name+".mp4"));
    }
}finally{
    await browser.close();
    rmSync(dir,{recursive:true,force:true});
}
