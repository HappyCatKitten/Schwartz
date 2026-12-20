// node tests/tiled_lights.mjs [--hardware] [--save path] [--hd] [--movie]
import {createServer} from "node:http";
import {execFileSync,spawn} from "node:child_process";
import {mkdirSync,mkdtempSync,readFileSync,rmSync,writeFileSync} from "node:fs";
import {tmpdir} from "node:os";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";
import {png} from "./showcase/rgba.mjs";

const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const args=process.argv.slice(2);
const hardware=args.includes("--hardware");
const save=args.includes("--save")?resolve(args[args.indexOf("--save")+1]):null;
const movie=args.includes("--movie");
if(movie&&!save)throw Error("--movie requires --save directory");
const width=args.includes("--hd")?1280:640,height=width*9/16;
const root=fileURLToPath(new URL("../",import.meta.url));
const dir=mkdtempSync(join(tmpdir(),"schwartz-tunnel-"));
const sdk=join(dir,"sdk.mjs");
let browser,server,encoder,encoded;
try{
    if(save)mkdirSync(save,{recursive:true});
    const modules="tiled_lights,rect_lights,surfaces,material_layers,render_graph,transmission,weather,cinematic,reflections";
    execFileSync(PYTHON||"python3",["build.py","--modules",modules,"--compact","--sdk-only","--sdk",sdk],
        {cwd:root,stdio:"inherit"});
    const resources=new Map([["/sdk.mjs",readFileSync(sdk)],
        ["/reel.mjs",readFileSync(join(root,"tests/showcase/tunnel_reel.mjs"))],
        ["/tunnel.mjs",readFileSync(join(root,"tests/showcase/light_tunnel.mjs"))],
        ["/frames.mjs",readFileSync(join(root,"tests/webgpu_web.mjs"))]]);
    browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
        args:["--enable-gpu","--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-features=Vulkan",
            ...(hardware?["--use-angle=vulkan","--use-vulkan=native"]:
                ["--use-angle=swiftshader","--use-vulkan=swiftshader","--enable-unsafe-swiftshader"])]});
    const page=await browser.newPage();
    page.on("console",m=>console.log(m.type(),m.text().slice(0,1200)));
    page.on("pageerror",error=>console.error(error));
    if(save)await page.exposeFunction("dumpFrame",(name,data)=>{
        if(!/^(tunnel|close|beam)-(before|after)$/.test(name))throw Error("Invalid image name");
        writeFileSync(join(save,name+".png"),png(Buffer.from(data,"base64"),width,height));
    });
    let received=0,origin;
    const errors=[];
    server=createServer(async(req,res)=>{
        try{
            if(req.url==="/")return res.writeHead(200,{"content-type":"text/html"}).end("<html/>");
            if(req.url==="/favicon.ico")return res.writeHead(204).end();
            if(resources.has(req.url))return res.writeHead(200,{"content-type":"text/javascript"}).end(resources.get(req.url));
            if(!encoder||req.method!=="POST"||req.headers.origin!==origin||
               req.url!=="/frame/"+received||Number(req.headers["content-length"])!==1920*540*4)
                return res.writeHead(400).end();
            const blocks=[];
            for await(const block of req)blocks.push(block);
            const bytes=Buffer.concat(blocks);
            if(bytes.length!==1920*540*4)throw Error("Short read");
            await new Promise((ok,fail)=>encoder.stdin.write(bytes,err=>err?fail(err):ok()));
            received++;
            res.writeHead(204).end();
        }catch(error){errors.push(String(error));res.writeHead(500).end()}
    });
    await new Promise((ok,fail)=>server.once("error",fail).listen(0,"127.0.0.1",ok));
    origin="http://127.0.0.1:"+server.address().port;
    await page.goto(origin+"/");
    const result=await page.evaluate(async params=>(await import("/tunnel.mjs")).inspect(params),
        {hardware,save:!!save,width,height});
    if(save)writeFileSync(join(save,"route.json"),JSON.stringify(result,null,2)+"\n");
    if(movie){
        encoder=spawn(process.env.FFMPEG||"ffmpeg",["-nostdin","-v","error","-y","-f","rawvideo","-pix_fmt","rgba",
            "-video_size","1920x540","-r","60","-i","pipe:0","-an","-c:v","libx264","-preset","fast",
            "-threads","3","-pix_fmt","yuv420p","-crf","15","-g","30","-movflags","+faststart",
            join(save,"tunnel.mp4")],{stdio:["pipe","ignore","inherit"]});
        encoder.stdin.on("error",err=>errors.push(String(err)));
        encoder.on("error",err=>errors.push(String(err)));
        encoded=new Promise(resolve=>encoder.once("close",resolve));
        result.movie=await page.evaluate(async useHardware=>(await import("/reel.mjs")).reel(useHardware),hardware);
        encoder.stdin.end();
        if(await encoded!==0||received!==240||errors.length)
            throw Error("Incomplete tunnel movie "+JSON.stringify({received,errors}));
        writeFileSync(join(save,"route.json"),JSON.stringify(result,null,2)+"\n");
    }
    console.log("tunnel",JSON.stringify(result));
}finally{
    if(encoder&&!encoder.stdin.writableEnded)encoder.stdin.end();
    await encoded;
    await browser?.close();
    server?.close();
    rmSync(dir,{recursive:true,force:true});
}
