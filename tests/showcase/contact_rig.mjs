// Hardware readbacks of two original levels, with identical cameras and
// source geometry in the legacy and integrated arms. See docs/contact.md.
import assert from "node:assert/strict";
import {createHash} from "node:crypto";
import {mkdirSync,readFileSync,writeFileSync} from "node:fs";
import {createServer} from "node:http";
import {resolve,join} from "node:path";
import {pathToFileURL} from "node:url";
import {png} from "./rgba.mjs";

const [folder,out]=process.argv.slice(2);
assert(out,"Provide the input folder and output folder.");
const sdk=readFileSync(join(folder,"sdk.mjs")),rig=readFileSync(join(folder,"rig.scw"));
const car=readFileSync(join(folder,"slipstream.scw"));
const hash=b=>createHash("sha256").update(b).digest("hex");
mkdirSync(out,{recursive:true});
const server=createServer((req,res)=>{
    const send=(type,bytes)=>res.writeHead(200,{"Content-Type":type}).end(bytes);
    if(req.url==="/")return send("text/html",'<link rel="icon" href="data:,"><canvas id="view"></canvas>');
    if(req.url==="/sdk.mjs")return send("text/javascript",sdk);
    if(req.url==="/rig")return send("application/octet-stream",rig);
    if(req.url==="/car")return send("application/octet-stream",car);
    if(req.url==="/read.mjs")return send("text/javascript",readFileSync(new URL("../webgpu_web.mjs",import.meta.url)));
    res.writeHead(404).end();
});

async function evaluate(backend){
    const sdk=await import("/sdk.mjs"),{readFrame}=await import("/read.mjs");
    const e=await sdk.createEngine(document.querySelector("#view"),0,{backend});
    const load=async path=>e.loadLevel(await (await fetch(path)).arrayBuffer());
    const errors=[];
    const info=e.device.gpu?.adapterInfo;
    const adapter=info?{vendor:info.vendor,architecture:info.architecture,fallback:info.isFallbackAdapter}:e.device.name;
    const result={backend:e.backend,adapter,errors};
    e.device.gpu?.addEventListener("uncapturederror",event=>errors.push(String(event.error)));
    const size=width=>{e.canvas.width=width;e.canvas.height=width*9/16;};
    const horizon={radius:1.6,strength:1,thickness:0.15,full:true};
    const checkpoint=async name=>{
        e.api.rewind_effects();
        e.reset=true;
        e.draw(0);
        const bytes=await readFrame(e);
        if(name&&backend==="webgpu"){
            let data="";
            if(bytes.toBase64)data=bytes.toBase64();
            else {
                for(let i=0;i<bytes.length;i+=8192)data+=String.fromCharCode(...bytes.subarray(i,i+8192));
                data=btoa(data);
            }
            await window.save(name,data);
        }
        return bytes;
    };
    const mode=control=>{
        e.setContactShadows(control!=="off");
        if(control!=="off")e.setContactMode(control);
    };
    const diff=(a,b)=>{
        let sum=0,changed=0,max=0,gain=0;
        for(let i=0;i<a.length;i+=4){
            let peak=0;
            for(let c=0;c<3;c++){
                const value=b[i+c]-a[i+c];
                sum+=Math.abs(value);
                gain+=value;
                peak=Math.max(peak,Math.abs(value));
            }
            max=Math.max(max,peak);
            if(peak>1)changed++;
        }
        return {changed,max,mae:sum/(a.length*0.75),meanGain:gain/(a.length*0.75)};
    };
    async function compare(name){
        mode("off");
        const off=await checkpoint();
        mode("legacy");
        const before=await checkpoint(name+"-before");
        const legacy=e.contactStats();
        mode("integrated");
        const after=await checkpoint(name+"-after");
        return {camera:e.camera.slice(),legacy,integrated:e.contactStats(),
            localShadows:e.localShadowStats?.(),sun:e.sunPageStats?.(),
            offToLegacy:diff(off,before),offToIntegrated:diff(off,after),beforeToAfter:diff(before,after)};
    }
    const foot=(x,y,z,angle)=>({point:[x,y,z],halfSize:[0.13,0.25],yaw:-angle*Math.PI/180,
        feather:0.052,strength:0.88,roundness:0.68});
    const soles=[foot(-1.03,0,0.09,11),foot(-0.59,0,-0.085,-8)];
    try{
        size(960);
        e.quality=2;
        e.taa=false;
        e.resolution=1;
        await load("/rig");
        await e.mountSurfaces({version:1,layers:[],materials:[[0.24,0.58,0.099,-1,1,0.67,0,0,128,0,1,1]]},
            ()=>{throw Error("Unexpected texture request");});
        e.setCanopy({motion:0,transmission:1});
        e.setContactPatches(soles);
        e.setHorizonAO(horizon);
        e.setRadiance(true);
        result.workshop=await compare("workshop");
        size(512);
        const wheel=e.actors.find(a=>a[0]===3),prop=e.actors.find(a=>a[0]===4);
        const flags=[wheel[2],prop[2]];
        const isolate=(selected,patches=[])=>{
            wheel[2]=selected==="tyre"?flags[0]:flags[0]&~32;
            prop[2]=selected==="case"?flags[1]:flags[1]&~32;
            e.updateActors();
            e.setContactPatches(patches);
        };
        // Isolate each family with the other objects and real shadows still
        // present. The changed pixels must stay near its support rectangle.
        const supports={feet:soles,tyre:[{point:[0.11,0,0],halfSize:[0.16,0.2],yaw:36*Math.PI/180}],
            case:[{point:[1.01,0,0.035],halfSize:[0.27,0.19],yaw:13*Math.PI/180}]};
        const footprint=(clear,shaded,rects)=>{
            const [x,y,z,yaw,pitch,fov]=e.camera;
            const tx=Math.sin(yaw),tz=Math.cos(yaw),py=Math.sin(pitch),pz=Math.cos(pitch);
            const {width:w,height:h}=e.canvas;
            const scale=Math.tan(fov*Math.PI/360)*2/h;
            let nearby=0,affected=0,nearest=Infinity;
            for(let j=0;j<h;j++)for(let i=0;i<w;i++){
                const at=4*(i+w*j);
                if(Math.max(clear[at]-shaded[at],clear[at+1]-shaded[at+1],clear[at+2]-shaded[at+2])<=2)continue;
                const u=(i+0.5-w*0.5)*scale,v=(h*0.5-j-0.5)*scale;
                const t=-y/(py+v*pz);
                if(t<=0)continue;
                const px=x+t*(tx*(pz-v*py)+u*tz);
                const pz0=z+t*(-tz*(pz-v*py)+u*tx);
                let gap=Infinity;
                for(const r of rects){
                    const dx=px-r.point[0],dz=pz0-r.point[2],c=Math.cos(r.yaw),s=Math.sin(r.yaw);
                    gap=Math.min(gap,Math.hypot(Math.max(0,Math.abs(c*dx+s*dz)-r.halfSize[0]),
                        Math.max(0,Math.abs(c*dz-s*dx)-r.halfSize[1])));
                }
                affected++;
                if(gap<=0.17)nearby++;
                nearest=Math.min(nearest,gap);
            }
            return {affected,nearby,nearestMetres:affected?nearest:null};
        };
        result.supports={};
        for(const [key,rects] of Object.entries(supports)){
            isolate(key,key==="feet"?soles:[]);
            mode("off");
            const clear=await checkpoint();
            mode("integrated");
            const shaded=await checkpoint();
            result.supports[key]={...footprint(clear,shaded,rects),...diff(clear,shaded),stats:e.contactStats()};
        }
        // A short swing and a return use the same poses for geometry and
        // supplied anchors. Each reference keeps the other foot planted.
        const leg=e.actors.find(a=>a[0]===1);
        result.stride=[];
        for(const [height,dz] of [[0,0],[0.045,0.045],[0.12,0.17],[0.19,0.26],[0,0.38],[0,0]]){
            leg[4]=height;
            leg[5]=0.09+dz;
            isolate(null,[soles[1]]);
            // Moving the mesh can dirty the sun and local shadow caches.
            // Settle both before comparing the two support sets.
            await checkpoint();
            const reference=await checkpoint();
            const repeat=await checkpoint();
            e.setContactPatches([soles[1],foot(leg[3],leg[4],leg[5],leg[7])]);
            const active=await checkpoint();
            result.stride.push({height,dz,repeat:diff(reference,repeat),
                ...diff(reference,active)});
        }
        // Independent, unobstructed receiver isolates overlap, lift and
        // temporal reprojection from the actual boots and their sun shadows.
        isolate(null);
        e.setRadiance(false);
        e.camera=[-5,1.3,1.64,0,-0.66,52];
        const support=foot(-5,0,0,11);
        result.overlap={};
        for(const control of ["legacy","integrated"]){
            mode(control);
            e.setContactPatches([]);
            const clean=await checkpoint();
            e.setContactPatches([support]);
            const single=await checkpoint();
            e.setContactPatches([support,support]);
            const duplicate=await checkpoint();
            e.setContactPatches([{...support,point:[-5,0.12,0]}]);
            const lifted=await checkpoint();
            result.overlap[control]={single:diff(clean,single),duplicate:diff(single,duplicate),lifted:diff(clean,lifted)};
        }
        e.camera=[6,1.35,1.57,0,-0.68,42];
        e.setContactPatches([{...support,point:[6,0.04,0]}]);
        mode("off");
        e.setCanopy(null);
        const opaque=await checkpoint();
        e.setCanopy({motion:0,transmission:1});
        const leaf=await checkpoint();
        mode("legacy");
        const oldLeaf=await checkpoint();
        mode("integrated");
        const newLeaf=await checkpoint();
        result.foliage={transmission:diff(opaque,leaf),legacy:diff(leaf,oldLeaf),integrated:diff(leaf,newLeaf)};
        // Do not rewind or reset between the frames of either turn.
        const yaws=[0,0.25,0.47,0.58,0.68,0.79,0.95,1.15,1.28,1.47,1.65,1.84,2.1,2.12,2.12,2.12,2.12];
        const turn=async control=>{
            mode(control);
            e.taa=true;
            e.api.rewind_effects();
            e.reset=true;
            const frames=[];
            for(const angle of yaws){
                e.camera=[-5,1.3,1.64,angle,-0.66,52];
                e.draw(1/60);
                frames.push({pixels:await readFrame(e),stats:e.contactStats()});
            }
            return frames;
        };
        e.setContactPatches([support]);
        const baseline=await turn("off"),active=await turn("integrated");
        result.turn=yaws.map((angle,i)=>({angle,active:active[i].stats.active,
            offscreen:active[i].stats.offscreen,...diff(baseline[i].pixels,active[i].pixels)}));
        e.taa=false;
        e.camera=[-5,1.3,1.64,0,-0.66,52];
        e.setContactPatches([...Array(11).fill(support),{...support,point:[-5,0,200]},
            {...support,point:[-5,0,8]},{...support,strength:0}]);
        let rejected=0;
        for(const invalid of [[{...support,halfSize:[0,1]}],[{...support,point:[0,NaN,0]}],Array(65).fill(support)]){
            try{e.setContactPatches(invalid);}catch{rejected++;}
        }
        await checkpoint();
        result.caps={...e.contactStats(),invalidRejected:rejected};
        size(960);
        await load("/car");
        e.setHorizonAO(horizon);
        e.setRadiance(true);
        result.car=await compare("slipstream");
        await e.device.gpu?.queue.onSubmittedWorkDone();
        if(e.device.error)errors.push(String(e.device.error));
        if(e.device.gl?.getError())errors.push("WebGL error");
        return result;
    }finally{e.dispose();}
}

const {CHROME_BIN,SCHWARTZ_PLAYWRIGHT}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const browser=await chromium.launch({executablePath:CHROME_BIN,args:["--enable-unsafe-webgpu",
    "--ignore-gpu-blocklist","--enable-gpu","--use-angle=vulkan","--enable-features=Vulkan","--use-vulkan=native"]});
const report={sdk:hash(sdk),rig:hash(rig),car:hash(car),size:[960,540],diagnosticSize:[512,288],frames:{}};
try{
    await new Promise(resolve=>server.listen(0,"127.0.0.1",resolve));
    for(const backend of ["webgpu","webgl2"]){
        const page=await browser.newPage();
        const errors=[];
        page.on("pageerror",error=>errors.push(error.message));
        page.on("console",m=>{if(m.type()==="error")console.error(m.text().slice(0,260));});
        await page.exposeFunction("save",(label,b64)=>{
            assert.match(label,/^(workshop|slipstream)-(before|after)$/);
            const rgba=Buffer.from(b64,"base64"),name=label+".png";
            report.frames[name]=hash(rgba);
            writeFileSync(join(out,name),png(rgba,...report.size));
        });
        await page.goto("http://127.0.0.1:"+server.address().port+"/");
        const r=report[backend]=await page.evaluate(evaluate,backend);
        r.errors.push(...errors);
        writeFileSync(join(out,"result.json"),JSON.stringify(report,null,2)+"\n");
        console.log(backend,JSON.stringify({support:r.supports,overlap:r.overlap,leaf:r.foliage,
            stats:r.caps,turn:r.turn.at(-1),car:r.car.beforeToAfter}));
        await page.close();
    }
    for(const backend of ["webgpu","webgl2"]){
        const r=report[backend];
        assert.equal(r.backend,backend);
        assert(!r.adapter?.fallback);
        assert.deepEqual(r.errors,[]);
        assert.equal(r.workshop.integrated.active,4);
        assert.equal(r.car.integrated.active,5);
        assert.equal(r.car.integrated.submitted,0,"Stale anchors after a level change");
        assert(r.car.beforeToAfter.changed>30&&r.workshop.beforeToAfter.changed>30);
        for(const [name,item] of Object.entries(r.supports)){
            assert(item.affected>10&&item.nearestMetres<0.03&&item.nearby/item.affected>0.9,name+" detached");
        }
        assert(r.overlap.legacy.duplicate.changed>10&&r.overlap.legacy.lifted.changed>10);
        assert(r.overlap.integrated.single.changed>10);
        assert.equal(r.overlap.integrated.duplicate.max,0);
        assert.equal(r.overlap.integrated.lifted.max,0);
        assert(r.stride[0].changed>10&&r.stride.at(-1).changed===r.stride[0].changed);
        assert(r.stride.filter(s=>s.height>0.1).every(s=>s.max===0));
        assert(r.foliage.transmission.changed>10&&r.foliage.legacy.changed>10);
        assert.equal(r.foliage.integrated.max,0);
        assert(r.turn[0].changed>10&&r.turn.at(-1).offscreen===1);
        assert(r.turn.slice(-3).every(f=>!f.changed),"Remaining screen-edge contact");
        assert.deepEqual([r.caps.active,r.caps.overflow,r.caps.rejected,r.caps.offscreen,r.caps.distant,
            r.caps.invalidRejected],[8,3,1,1,1,3]);
    }
}finally{
    await browser.close();
    server.close();
}
