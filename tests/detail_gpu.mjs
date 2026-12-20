// Exercise authored paint/glass, procedural stone and tyre/chassis contact on
// identical WebGL 2 and WebGPU scenes. node tests/detail_gpu.mjs [SDK.mjs] [--hardware]
import {execFileSync} from "node:child_process";
import {mkdtempSync,rmSync} from "node:fs";
import {tmpdir} from "node:os";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";

const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const root=fileURLToPath(new URL("../",import.meta.url));
const args=process.argv.slice(2),hardware=args.includes("--hardware");
const bundle=args.find(arg=>!arg.startsWith("--"));
const scratch=mkdtempSync(join(tmpdir(),"schwartz-detail-"));
const sdk=bundle?resolve(bundle):join(scratch,"sdk.mjs");

async function exercise(){
    const {createEngine}=await import("/sdk.mjs");
    const {readFrame}=await import("/frames.mjs");
    function check(ok,msg){if(!ok)throw Error(msg)}
    // SCWORLD v1. A custom mesh contains two adjacent panels with different
    // vertex styles. Its actor rotates both, preserving the local pattern.
    function scene(e,coated){
        const verts=[],indices=[];
        for(let i=0;i<2;i++){
            const start=i*4;
            for(const [u,v] of [[0,0],[1,0],[1,1],[0,1]])
                verts.push(i+u-1,v-.5,0,0,0,1,u,v,.24,.64,.78,coated?8+i:0);
            indices.push(start,start+1,start+2,start,start+2,start+3);
        }
        const actors=[];
        function box(p,size,finish=-1,flags=0){
            const actor=e.createActor(0,p);
            actor[0]=1+actors.length;
            actor[4]+=20; // Keep all panels above the default terrain.
            actor.splice(9,10,...size,.72,.49,.35,.32,.4,0,finish);
            actor[2]=flags;actor[19]=flags?2:0;
            actors.push(actor);
            return actor;
        }
        const panel=box([0,1.45,0],[1.35,.96,1]);
        panel[1]=100;panel[7]=19;panel[15]=.8;
        for(let i=0;i<4;i++)box([(i-1.5)*.8,.5,-.4],[.76,.86,.12],-2-i);
        box([0,-.2,0],[16,.4,10]);
        box([-.54,.32,1.23],[.88,.45,.82],-1,32)[7]=19;
        box([.58,.26,1.23],[.43,.5,.5],-1,32|64)[6]=23;
        const parts=[new TextEncoder().encode("SCWORLD\x01"),new Uint32Array([actors.length,0,1]),
            new Float32Array([...e.settings,0,21.5,4,0,-.16,40]),...actors.map(a=>new Float32Array(a)),
            new Uint32Array([verts.length/12,indices.length]),new Float32Array(verts),new Uint32Array(indices)];
        const bytes=new Uint8Array(parts.reduce((n,a)=>n+a.byteLength,0));
        let offset=0;
        for(const a of parts){bytes.set(new Uint8Array(a.buffer),offset);offset+=a.byteLength}
        e.loadLevel(bytes);
    }
    function difference(a,b){
        let sum=0,large=0,changed=0;
        for(let i=0;i<a.length;i+=4){
            let peak=0;
            for(let c=0;c<3;c++){
                const d=Math.abs(a[i+c]-b[i+c]);
                peak=Math.max(peak,d);sum+=d;
            }
            if(peak>12)large++;
            if(peak>1)changed++;
        }
        return {mean:+(sum*4/(a.length*3)).toFixed(4),large,changed};
    }
    async function run(backend){
        const canvas=Object.assign(document.createElement("canvas"),{width:384,height:216});
        const e=await createEngine(canvas,0,{backend});
        try {
            check(e.backend===backend,"Wrong renderer");
            e.quality=2;e.resolution=1;e.taa=false;
            e.setRenderScale?.(100);
            if(e.mountSurfaces)await e.mountSurfaces({version:1,layers:[],
                materials:[[1,1,1,-1,.2,0,0,0,0,0,0,0]]},()=>{throw Error("Unexpected material image")});
            e.settings[38]=0;
            e.settings[9]=-500; // Keep a wet road's horizon out of the panel comparison.
            for(const i of [7,15,16,17,18,19,20,21,22,30,31,36,37,39])e.settings[i]=0;
            const images={};
            async function shot(key,mode=0){
                e.debug=mode;e.reset=true;
                e.draw(0);
                images[key]=await readFrame(e);
            }
            scene(e,false);
            e.setContactShadows(false);
            await shot("flat",1);
            await shot("flatProps",7);
            scene(e,true);
            e.setContactShadows(false);
            await shot("color",1);
            await shot("props",7);
            await shot("normal",2);
            if(e.setWeather){
                e.setWeather({rain:.8,wetness:1});
                await shot("wetProps",7);
                await shot("wetNormal",2);
                e.setWeather(null);
            }
            await shot("clear");
            e.setContactShadows(true);
            await shot("contact");
            e.setContactShadows(false);
            for(const actor of e.actors)actor[18]=-1;
            e.updateActors();
            await shot("plain",1);
            await shot("plainNormal",2);
            const signals={
                coating:difference(images.color,images.flat),
                roughness:difference(images.props,images.flatProps),
                finish:difference(images.color,images.plain),
                grain:difference(images.normal,images.plainNormal),
                contact:difference(images.clear,images.contact)
            };
            let occlusion=0;
            for(let i=0;i<images.clear.length;i++)occlusion+=images.clear[i]-images.contact[i];
            check(occlusion>400,"Contact should darken the ground");
            if(images.wetNormal)signals.rain=difference(images.normal,images.wetNormal);
            for(const [key,value] of Object.entries(signals))
                check(value.changed>50,backend+" missing "+key+" "+JSON.stringify(signals));
            check(!e.device.error,String(e.device.error));
            if(e.device.gl)check(!e.device.gl.getError(),"WebGL error");
            return {images,signals};
        } finally {e.dispose()}
    }
    const a=await run("webgl2"),b=await run("webgpu"),errors={};
    for(const key in a.images){
        const err=errors[key]=difference(a.images[key],b.images[key]);
        check(err.mean<.9&&err.large<400,"Backend mismatch in "+key+" "+JSON.stringify(err));
    }
    return {signals:b.signals,errors};
}

try {
    if(!bundle)execFileSync(PYTHON||"python3",["build.py","--modules",
        "webgpu,levels,finishes,coatings,contact_shadows","--sdk-only","--sdk",sdk],{cwd:root});
    const options=["--ignore-gpu-blocklist","--enable-gpu","--use-angle=vulkan","--enable-features=Vulkan",
        "--disable-vulkan-surface","--enable-unsafe-webgpu"];
    if(!hardware)options.push("--enable-unsafe-swiftshader","--use-vulkan=swiftshader");
    const browser=await chromium.launch({executablePath:CHROME_BIN,args:options});
    try {
        const page=await browser.newPage();
        const scripts={"/sdk.mjs":sdk,"/frames.mjs":join(root,"tests/webgpu_web.mjs")};
        await page.route("http://127.0.0.1/**",r=>{
            const path=scripts[new URL(r.request().url()).pathname];
            return r.fulfill(path?{contentType:"text/javascript",path}:{contentType:"text/html",body:"<html/>"});
        });
        await page.goto("http://127.0.0.1/");
        console.log("WebGPU detail passed",JSON.stringify(await page.evaluate(exercise)));
    } finally {await browser.close()}
} finally {rmSync(scratch,{recursive:true,force:true})}
