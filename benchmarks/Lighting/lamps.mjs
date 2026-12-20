// Run against an actual packed Lower Sector site. No engine internals are replaced.
// node benchmarks/Lighting/lamps.mjs dist/lower dist/test-lamp
import assert from "node:assert/strict";
import {png} from "../../tests/showcase/rgba.mjs";
import {createHash} from "node:crypto";
import {mkdirSync,readFileSync,writeFileSync} from "node:fs";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";

const {CHROME_BIN,SCHWARTZ_PLAYWRIGHT}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const [site,output,api="both"]=process.argv.slice(2);
assert(site&&output&&["both","webgpu","webgl2"].includes(api),"Expected site directory, output, [both|webgpu|webgl2]");
const root=resolve(site),out=resolve(output),width=960,height=540;
mkdirSync(out,{recursive:false});
const sha=bytes=>createHash("sha256").update(bytes).digest("hex");
const index=readFileSync(join(root,"index.html"));
const capture=fileURLToPath(new URL("../../tests/webgpu_web.mjs",import.meta.url));
const report={width,height,pageSha256:sha(index),tests:{}};
async function trial({api,width,height,colour}){
    const check=(v,m)=>{if(!v)throw new Error(m)};
    const {film}=window,{e}=film,{gpu}=e.device;
    const {readFrame}=await import("/gpu-read.mjs");
    check(api===e.backend&&!gpu?.adapterInfo?.isFallbackAdapter&&!/swiftshader|llvmpipe|software raster|lavapipe/i.test(e.device.name),"Hardware "+api+" required");
    check(film.mode===0&&e.quality===3,"Wrong camera or quality");
    e.canvas.width=width;e.canvas.height=height;
    // Keep auto exposure, temporal jitter and camera motion out of the comparison.
    const options=film.inputs;
    function set(id,value){
        const el=options.get(id);
        if(el.type==="checkbox")el.checked=value;else el.value=value;
        el.dispatchEvent(new Event("change"));
    }
    if(options.has("meter"))set("meter",false);
    e.taa=false;
    const position=colour==="amber"?0.3:2.9;
    film.seek(position);
    const reference=JSON.stringify(Array.from(e.camera));
    async function read(){
        e.api.rewind_effects();
        e.reset=true;
        for(let i=0;i<8;i++){
            film.draw(0);
            if(i===3)await gpu?.queue.onSubmittedWorkDone();
        }
        check(JSON.stringify(Array.from(e.camera))===reference,"Camera moved");
        const pixels=await readFrame(e);
        check(!e.device.error,String(e.device.error));
        return pixels;
    }
    function image(bytes){
        let data="";
        for(let i=0;i<bytes.length;i+=32768)data+=String.fromCharCode(...bytes.subarray(i,i+32768));
        return btoa(data);
    }
    function metric(a,b){
        let mae=0,pixels=0,large=0,max=0;
        for(let i=0;i<a.length;i+=4){
            let err=0;
            for(let k=0;k<3;k++){
                const v=Math.abs(a[i+k]-b[i+k]);
                mae+=v;err=Math.max(err,v);
            }
            pixels+=+(err>0);large+=+(err>=8);max=Math.max(max,err);
        }
        return {mae:mae/(width*height*3),pixels,large,max};
    }
    set("lamp","off");
    const off=await read(),ids=e.actors.map(x=>x[0]);
    set("lamp",colour);
    const lamp=e.actors.at(-1),flags=lamp[2];
    check(lamp[1]===15&&(flags&2048),"Live lamp missing the unbaked flag");
    check(e.actors.length===ids.length+1&&ids.every((id,i)=>e.actors[i][0]===id),
        "Adding a work light replaced an existing actor");
    const xyz=lamp.slice(3,6);
    lamp[2]=flags&~2048;e.updateActors();
    const before=await read();
    lamp[2]=flags;e.updateActors();
    const after=await read();
    const tile=e.tiledLightStats?.();
    if(api==="webgpu")check(tile?.active&&tile.sources>32,"Dense lighting was not exercised");
    lamp[3]+=3;e.updateActors();
    const moved=await read();
    lamp[3]=xyz[0];e.updateActors();
    const home=await read();
    set("lamp","off");
    const end=await read();
    check(JSON.stringify(ids)===JSON.stringify(e.actors.map(x=>x[0])),"Original fixtures changed");
    return {device:e.device.name,camera:JSON.parse(reference),xyz,actors:ids.length,tile,
        brightening:metric(before,after),motion:metric(after,moved),lampReturn:metric(after,home),offReturn:metric(off,end),
        images:{before:image(before),after:image(after),moved:image(moved),off:image(off)}};
}
// Hold the night lightmaps and the emission layer fixed. A lamp behind the
// camera cannot illuminate the screen directly. The two flag states must
// have the same indirect contribution for the same power and transform.
async function indirect(){
    const {e}=window.film,d=e.device,{gl,targets,gpu}=d;
    const eye=[-7,1.55,8.5],pitch=-.11,w=640,h=360;
    const check=(v,m)=>{if(!v)throw Error(m)};
    e.canvas.width=w;e.canvas.height=h;
    e.camera=[...eye,0,pitch,65];
    e.quality=0;e.taa=false;e.setRenderScale?.(100);
    // Sun, sky, fog, bloom, AO, shafts, focus, aperture, mist.
    for(const k of [4,6,7,15,17,19,35,36,37])e.settings[k]=0;
    e.settings[18]=1.55;e.updateSettings();
    e.actors=e.actors.filter(a=>a[1]!==15);
    const light=e.createActor(15,[-7,1.65,12.5]);
    light[27]=3.65;light.splice(12,3,1,.08,.03);
    e.addActor(light);
    const steps=[];
    async function draw(x,enabled,power,added=true){
        light[2]=4|(added?2048:0);light[3]=x;light[17]=power;
        const maxDepth=Math.sin(pitch)*(light[4]-eye[1])-Math.cos(pitch)*(light[5]-eye[2])+light[27];
        check(maxDepth<0,"Source can reach visible pixels directly");
        e.updateActors();e.reset=true;e.setRadiance(enabled);
        for(let i=0;i<11;i++)e.draw(0);
        const {active,occupied,updated,pending,bytes}=e.lightingStats().radiance;
        check(enabled?active>0&&occupied>0&&!updated&&!pending:bytes===0,"Transport still unsettled");
        steps.push({x,enabled,power,added,maxDepth,active,occupied,bytes});
        const data=new Float32Array(w*h*4);
        check(d.hdr,"Expected HDR");
        if(gl){
            const prev=gl.getParameter(gl.READ_FRAMEBUFFER_BINDING);
            try{
                gl.bindFramebuffer(gl.READ_FRAMEBUFFER,targets[11].fbo);
                gl.readPixels(0,0,w,h,gl.RGBA,gl.FLOAT,data);
                check(gl.getError()===gl.NO_ERROR&&!gl.isContextLost(),"GL read failed");
            }finally{gl.bindFramebuffer(gl.READ_FRAMEBUFFER,prev)}
        }else{
            const b=gpu.createBuffer({size:w*h*8,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
            try{
                const enc=gpu.createCommandEncoder();
                enc.copyTextureToBuffer({texture:d.textures[11].tex},{buffer:b,bytesPerRow:w*8},[w,h]);
                gpu.queue.submit([enc.finish()]);await b.mapAsync(GPUMapMode.READ);
                data.set(new Float16Array(b.getMappedRange()));
            }finally{b.destroy()}
        }
        check(!d.error,String(d.error));
        return data;
    }
    function diff(a,b){
        let max=0,large=0,total=0;
        for(let i=0;i<a.length;i+=4){
            let err=0;
            for(let c=0;c<3;c++){
                const v=Math.abs(b[i+c]-a[i+c]);
                err=Math.max(err,v);total+=v;
            }
            if(err>.001)large++;
            max=Math.max(max,err);
        }
        check(Number.isFinite(max),"Invalid HDR");
        return {max,large,mae:total/(w*h*3)};
    }
    const a=await draw(-8.7,false,0),b=await draw(-8.7,false,240);
    const c=await draw(-8.7,true,0),f=await draw(-8.7,true,240,false);
    const l=await draw(-8.7,true,240),r=await draw(-5.3,true,240);
    const h0=await draw(-8.7,true,240),z=await draw(-8.7,true,0);
    return {width:w,height:h,steps,direct:diff(a,b),bounce:diff(c,l),flag:diff(f,l),
        motion:diff(l,r),restored:diff(l,h0),dark:diff(c,z)};
}

const browser=await chromium.launch({executablePath:CHROME_BIN,args:["--enable-unsafe-webgpu","--ignore-gpu-blocklist",
    "--use-angle=vulkan","--enable-gpu","--enable-features=Vulkan","--use-vulkan=native","--disable-gpu-shader-disk-cache"]});
try{
    report.browser=browser.version();
    for(const backend of api==="both"?["webgpu","webgl2"]:[api]){
        const p=await browser.newPage({viewport:{width,height},reducedMotion:"reduce"}),errors=[];
        p.on("pageerror",e=>errors.push(String(e)));
        await p.route("**/*",route=>{
            const {origin,pathname}=new URL(route.request().url());
            if(origin!=="http://127.0.0.1")return route.abort();
            if(pathname==="/")return route.fulfill({contentType:"text/html",body:index});
            if(pathname==="/gpu-read.mjs")return route.fulfill({contentType:"text/javascript",path:capture});
            if(/^\/chunks\/[a-f0-9]{64}\.bin$/.test(pathname))
                return route.fulfill({contentType:"application/octet-stream",path:join(root,pathname)});
            return route.fulfill({status:404});
        });
        await p.goto("http://127.0.0.1/?capture&quality=full&shot=1&backend="+backend);
        await p.waitForFunction(()=>window.film||document.querySelector("#loading.failed"),null,{timeout:60000});
        assert.deepEqual(errors,[]);
        for(const colour of ["amber","cyan"]){
            const key=backend+"-"+colour,run=await p.evaluate(trial,{api:backend,width,height,colour});
            const {images,...row}=run;
            row.images={};
            for(const [name,base64] of Object.entries(images)){
                const bytes=png(Buffer.from(base64,"base64"),width,height),file=key+"-"+name+".png";
                writeFileSync(join(out,file),bytes);
                row.images[file]=sha(bytes);
            }
            report.tests[key]=row;
            writeFileSync(join(out,"lower-lamps.json"),JSON.stringify(report,null,2)+"\n");
            console.log(key,JSON.stringify(row));
            assert(row.brightening.large>1000&&row.motion.large>1000);
            assert.equal(row.lampReturn.pixels,0,"Light position failed to restore");
            assert.equal(row.offReturn.pixels,0,"Lights out failed to restore");
        }
        const bounce=await p.evaluate(indirect);
        console.log(backend,"Bounce",JSON.stringify({...bounce,steps:undefined}));
        report.indirect??={};
        report.indirect[backend]=bounce;
        writeFileSync(join(out,"lower-lamps.json"),JSON.stringify(report,null,2)+"\n");
        for(const tag of ["direct","flag","restored","dark"])assert.equal(bounce[tag].max,0,tag);
        assert(bounce.bounce.large>0&&bounce.motion.large>0,"Expected a reflected light change");
        assert.deepEqual(errors,[]);
        await p.close();
    }
}finally{await browser.close()}
