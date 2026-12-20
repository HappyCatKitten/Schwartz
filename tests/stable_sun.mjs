// Matched WebGPU trial. Run docs/stable_sun.md's arcade build first.
import assert from "node:assert/strict";
import {createHash} from "node:crypto";
import {readFile,mkdir,writeFile} from "node:fs/promises";
import {join,resolve} from "node:path";
import {pathToFileURL} from "node:url";
import {parseArgs} from "node:util";

async function record({stable,width,height,hardware,gl}){
    const sdk=await import("/sdk.mjs"),{readFrame}=await import("/read.mjs");
    const canvas=Object.assign(document.createElement("canvas"),{width,height});
    const e=await sdk.createEngine(canvas,0,{backend:gl?"webgl2":"webgpu"});
    const h=e.device,gpu=h.gpu,pipe=h.shadowFeedback;
    const check=(ok,message)=>{if(!ok)throw new Error(message)};
    const errors=[],images={},records=[],shots={};
    const save=(bytes,key)=>{
        const c=Object.assign(document.createElement("canvas"),{width,height});
        c.getContext("2d").putImageData(new ImageData(new Uint8ClampedArray(bytes),width,height),0,0);
        images[key]=c.toDataURL().split(",")[1];
    };
    async function hdr(){
        const texture=h.textures[11].tex;
        const buffer=gpu.createBuffer({size:width*height*8,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
        try{
            const encoder=gpu.createCommandEncoder();
            encoder.copyTextureToBuffer({texture},{buffer,bytesPerRow:width*8},[width,height]);
            gpu.queue.submit([encoder.finish()]);
            await buffer.mapAsync(GPUMapMode.READ);
            return new Float16Array(buffer.getMappedRange()).slice();
        }finally{buffer.destroy();}
    }
    let span=7;
    const position=(x,y)=>4*((Math.floor(height/2-(y-3.35)*height/span))*width+Math.floor(width/2+x*height/span));
    const each=(x0,y0,x1,y1,fn)=>{
        let total=0,n=0;
        for(let y=y0;y<y1;y+=span/height)for(let x=x0;x<x1;x+=span/height){
            total+=fn(position(x,y));n++;
        }
        return total/n;
    };
    // True railing centres and the gaps halfway between them, projected
    // onto z=0 from the sun-facing edge of the arcade.
    function rails(shade,altitude){
        const az=118*Math.PI/180;
        const dx=2.15*Math.tan(az),dy=-2.15*Math.tan(altitude*Math.PI/180)/Math.cos(az);
        let lit=0,shadow=0,rows=0;
        for(let y=2.23-dy;y<3.32-dy;y+=span/height)for(let k=1;k<=17;k++){
            const x=.91+dx+k*.15;
            lit+=shade[position(x+.075,y)];
            shadow+=shade[position(x,y)];
            rows++;
        }
        return {contrast:(lit-shadow)/rows,lit:lit/rows,shadow:shadow/rows};
    }
    const branch=(shade)=>each(.32,4.52,2.88,5.67,i=>
        0.5*(Math.abs(shade[i]-shade[i-4])+Math.abs(shade[i]-shade[i-4*width])));
    const delta=(a,b,dx=0)=>each(-3.39,.8,-.52,5.49,i=>Math.abs(a[i]-b[i+dx*4]));
    const move=z=>{
        span=z===8?7:16;
        e.camera=[0,3.35,z,0,0,2*Math.atan(span/(2*z))*180/Math.PI];
        e.reset=true;
    };
    const sun=(elevation,azimuth=118)=>{
        e.settings[2]=azimuth;
        e.settings[3]=elevation;
        e.updateSettings();
    };
    async function step(label,debug=6,photo){
        e.debug=debug;
        e.draw(0);
        const capture=photo?readFrame(e):null;
        if(!gl)await Promise.all(pipe.slots.map(s=>s.pending));
        if(capture)save(await capture,photo);
        const p=e.lightingStats().shadowPages,s=e.sunPageStats();
        check(s.enabled===stable&&p.drawn<=3&&p.requested<=44&&p.resident<=64,"Atlas budget violation");
        check(s.near+s.far===p.requested&&s.missing===p.requested-p.hits-p.drawn+p.refreshed,"Inconsistent planner counters");
        const data=pipe?.ready?.data;
        if(!gl)check(data?.length===512,"Missing receiver packet");
        let samples=0,misses=0,weight=0,inner=0,outer=0;
        for(let i=0;i<(data?.length??0);i+=2){
            const n=data[i],w=data[i+1];
            if(stable&&i>=488)check(!n&&!w,"Metadata was sampled as a shadow page");
            check(w===0||n<=w&&w<=n*256,"Invalid shadow feedback weight");
            samples+=n;
            if(w)weight+=w-n;
            else misses+=n;
            if(stable&&i>=288)outer+=n;
            else inner+=n;
        }
        const camera=Array.from(e.stats.slice(8,14));
        check(Math.abs(camera[5]-e.camera[5])<1e-4,"Lens was clipped");
        const f={label,debug,camera,sun:e.settings.slice(2,4),...p,...s,
            samples,misses,weight:weight/255/Math.max(1,samples),inner,outer};
        records.push(f);
        check(!errors.length&&!h.error&&(!gl?!pipe.errors:!h.gl.getError()),errors[0]||h.error?.message||"Graphics error");
        return f;
    }
    // Test the exposed wall under both the old and new projected medal.
    // Samples sit inside the bronze hub's shadow, below its narrow rail.
    const hubs=shade=>{
        const az=118*Math.PI/180;
        const x=-2.2+.54*Math.tan(az),y=4.55+.54*Math.tan(7*Math.PI/180)/Math.cos(az);
        const probe=u=>each(u-.06,y-.09,u+.06,y+.03,i=>shade[i]);
        return {old:probe(x),moved:probe(x+1.53)};
    };
    let staticHubs;
    async function settle(label,altitude){
        const frames=[];
        let initial;
        for(let i=0;i<28;i++){
            frames.push(await step(label));
            if(!gl&&label==="edit"&&!i)initial=hubs(await hdr());
        }
        let full=frames.findIndex((f,i)=>f.missing===0&&frames.slice(i).every(g=>!g.missing));
        const shot=shots[label]={recovery:full<0?null:full+1,first:frames[0],last:frames.at(-1),
            draws:frames.reduce((n,f)=>n+f.drawn,0)};
        if(!gl){
            const shade=await hdr();
            shot.rail=rails(shade,altitude);
            shot.branches=branch(shade);
            if(label==="low")staticHubs=hubs(shade);
            if(label==="edit")shot.hubs={original:staticHubs,initial,settled:hubs(shade)};
            await step(label,8);
            const coverage=await hdr();
            // The common wall rectangle is inside the view and lit by the
            // same sun for both configurations, even outside the old table.
            shot.unmapped=each(-4.3,.62,3.8,5.85,i=>Number(coverage[i]>=coverage[i+1]));
        }
        await step(label,0,label);
        await step(label,6,label+"-visibility");
        return gl?null:hdr();
    }
    try{
        if(!gl){
            check(!hardware||!(/swiftshader|llvmpipe/i.test(h.name)||gpu.adapterInfo?.isFallbackAdapter),"Hardware required");
            gpu.addEventListener("uncapturederror",event=>errors.push(event.error.message));
        }
        e.quality=2;e.taa=false;e.setStableSun(stable);
        e.setShadowFeedback(true);
        move(8);
        const home=await settle("near",17);
        const jitter=[];
        if(!gl){
            let previous=home;
            for(let i=1;i<=16;i++){
                e.camera[0]=i*7/height;
                await step("travel");
                const current=await hdr();
                jitter.push(delta(current,previous,1));
                previous=current;
            }
        }
        move(60);
        await settle("far",17);
        move(8);
        const origin=await settle("return",17);
        const drift=[];
        if(!gl){
            let previous=origin;
            for(let i=1;i<=20;i++){
                sun(17,118+i*.00005);
                const f=await step("sun");
                const current=await hdr();
                drift.push({held:f.heldSun,drawn:f.drawn,shimmer:delta(current,previous),loss:delta(current,origin)});
                previous=current;
            }
        }
        sun(7);
        await settle("low",7);
        const medal=e.actors.find(a=>a[0]===47111);
        check(medal,"Expected the arcade level");
        medal[3]+=1.53;
        e.updateActors();
        await settle("edit",7);
        const device=gl?h.gl.getParameter(h.gl.getExtension("WEBGL_debug_renderer_info")?.UNMASKED_RENDERER_WEBGL??h.gl.RENDERER):h.name;
        if(hardware)check(!/swiftshader|llvmpipe/i.test(device),"Hardware required");
        return {device,shots,records,jitter,drift,images};
    }finally{e.dispose();}
}

const {values:arg}=parseArgs({options:{
    sdk:{type:"string"},out:{type:"string"},hardware:{type:"boolean"},gl:{type:"boolean"},
    width:{type:"string",default:"960"}
}});
assert(arg.sdk&&arg.out,"Supply --sdk and --out");
const width=Number(arg.width),height=width*9/16;
assert(Number.isInteger(width)&&width%32===0&&width>=512&&width<=1920);
await mkdir(arg.out);
const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const sdk=await readFile(arg.sdk),read=await readFile(new URL("webgpu_web.mjs",import.meta.url));
const sha=bytes=>createHash("sha256").update(bytes).digest("hex");
const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,args:[
    "--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-gpu","--use-angle=vulkan",
    "--enable-features=Vulkan","--disable-vulkan-surface",...(arg.hardware?
    ["--use-vulkan=native"]:["--use-vulkan=swiftshader","--enable-unsafe-swiftshader","--use-webgpu-adapter=swiftshader"])
]});
const report={width,height,sdk:sha(sdk),browser:browser.version(),api:arg.gl?"WebGL 2":"WebGPU"};
try{
    for(const mode of ["before","after"]){
        const page=await browser.newPage({viewport:{width,height}});
        const errors=[];
        page.on("pageerror",e=>errors.push(e.message));
        page.on("console",m=>{if(m.type()==="error")console.error(m.text());});
        await page.route("http://localhost/**",route=>{
            const file=new URL(route.request().url()).pathname;
            if(file==="/")return route.fulfill({contentType:"text/html",body:"<!doctype html>"});
            return route.fulfill({contentType:"text/javascript",body:file==="/sdk.mjs"?sdk:read});
        });
        await page.goto("http://localhost/");
        const result=await page.evaluate(record,{stable:mode==="after",width,height,hardware:arg.hardware,gl:arg.gl});
        await page.close();
        assert.deepEqual(errors,[]);
        result.photos={};
        for(const [key,data] of Object.entries(result.images)){
            const file=mode+"-"+key+".png",bytes=Buffer.from(data,"base64");
            result.photos[file]=sha(bytes);
            await writeFile(join(arg.out,file),bytes);
        }
        delete result.images;
        report[mode]=result;
        console.log(mode,result.device);
        for(const [name,s] of Object.entries(result.shots))
            console.log(name,"missing",s.last.missing,"recovery",s.recovery,"draws",s.draws,
                "unmapped",s.unmapped,"rail",s.rail?.contrast,"branch",s.branches,"outer",s.last.outer,"invalidated",s.first.invalidated);
        if(!arg.gl)console.log("object",result.shots.edit.hubs);
        const mean=a=>a.reduce((x,y)=>x+y,0)/Math.max(1,a.length);
        console.log("travel",mean(result.jitter),"sun",mean(result.drift.map(f=>f.shimmer)),mean(result.drift.map(f=>f.loss)));
    }
}finally{await browser.close();}
const {before,after}=report;
assert.deepEqual(before.records.map(f=>[f.camera,f.sun]),after.records.map(f=>[f.camera,f.sun]));
await writeFile(join(arg.out,"results.json"),JSON.stringify(report,null,2)+"\n");
