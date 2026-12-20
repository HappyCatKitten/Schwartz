// Check fully baked receivers under unbaked lights in WebGPU and WebGL 2.
// node tests/unbaked_lights.mjs [--hardware] [--point-only] [--tiled] [path/to/sdk.mjs]
import {execFileSync} from "node:child_process";
import {mkdtempSync,rmSync} from "node:fs";
import {tmpdir} from "node:os";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";
const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const options=process.argv.slice(2);
const hardware=options.includes("--hardware"),pointOnly=options.includes("--point-only");
const tiled=options.includes("--tiled");
const provided=options.find(s=>!s.startsWith("--"));
const scratch=mkdtempSync(join(tmpdir(),"schwartz-unbaked-"));
const sdk=provided?resolve(provided):join(scratch,"sdk.mjs");

async function checkLights({backend,hardware,pointOnly,tiled}){
    const {createEngine}=await import("/sdk.mjs");
    const check=(v,msg)=>{if(!v)throw Error(backend+" "+msg)};
    const flags={point:4,spot:260,panel:516,shadowedPanel:512};
    const size=128,canvas=Object.assign(document.createElement("canvas"),{width:size,height:size});
    const e=await createEngine(canvas,0,{backend}),d=e.device,{gl,gpu}=d;
    try{
        check(e.backend===backend&&d.hdr,"Expected HDR");
        check(hardware!==/swiftshader|llvmpipe/i.test(d.name),"Unexpected device "+d.name);
        // One front-facing square using a constant material and UV1.
        const row=e.createActor(100,[0,10,0]);
        row[0]=1;row.splice(9,3,1.8,1.8,1);
        const vertices=[];
        for(const [u,v] of [[0,0],[1,0],[1,1],[0,1]])
            vertices.push(2*u-1,2*v-1,0,0,0,1,u,v,u,v,4,32);
        const data=new Uint8Array(await new Blob([new TextEncoder().encode("SCWORLD\x01"),
            new Uint32Array([1,0,1]),new Float32Array([...e.settings,0,10,3.8,0,0,55,...row]),
            new Uint32Array([4,6]),new Float32Array(vertices),new Uint32Array([0,1,2,0,2,3])]).arrayBuffer());
        e.loadLevel(data);
        e.quality=2;e.taa=false;
        if(tiled)check(e.setTiledLights(true)===(backend==="webgpu"),"Wrong tile capability");
        for(const k of [4,6,7,11,15,17,18,19,20,21,30,31,36,37])e.settings[k]=0;
        e.updateSettings();
        const swatch=Object.assign(document.createElement("canvas"),{width:8,height:8});
        const ctx=swatch.getContext("2d");ctx.fillStyle="black";ctx.fillRect(0,0,8,8);
        const black=await new Promise(ok=>swatch.toBlob(ok,"image/png"));
        const lamp=e.createActor(15,[-.8,10,1.1]);
        lamp.splice(12,3,1,.6,.1);lamp[17]=4;lamp[27]=8;
        e.addActor(lamp);
        async function render(kind,unbaked,x){
            lamp[2]=flags[kind]|(unbaked?2048:0);
            lamp[3]=x;
            lamp.splice(9,3,...(kind==="spot"?[55,1,1]:[.6,.5,1]));
            e.updateActors();e.draw(0);
            if(tiled)check(e.tiledLightStats().active===(backend==="webgpu"),"Wrong active light list");
            const rgb=new Float32Array(size*size*4);
            if(gl){
                const previous=gl.getParameter(gl.READ_FRAMEBUFFER_BINDING);
                gl.bindFramebuffer(gl.READ_FRAMEBUFFER,d.targets[11].fbo);
                gl.readPixels(0,0,size,size,gl.RGBA,gl.FLOAT,rgb);
                gl.bindFramebuffer(gl.READ_FRAMEBUFFER,previous);
                check(!gl.getError(),"Readback error");
            }else{
                const b=gpu.createBuffer({size:size*size*8,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
                try{
                    const enc=gpu.createCommandEncoder();
                    enc.copyTextureToBuffer({texture:d.textures[11].tex},{buffer:b,bytesPerRow:size*8},[size,size]);
                    gpu.queue.submit([enc.finish()]);await b.mapAsync(GPUMapMode.READ);
                    rgb.set(new Float16Array(b.getMappedRange()));
                }finally{b.destroy()}
                check(!d.error,String(d.error));
            }
            const sample=px=>rgb[4*(64*size+px)];
            return [sample(38),sample(90)];
        }
        const report={device:d.name};
        for(const local of [false,true]){
            await e.mountSurfaces({version:1,layers:[],materials:[[.72,.5,.3,-1,1,1,0,0,0,0,1,1]],
                instances:[{id:1,rect:[.5,.5,0,0],map:0,local}],lightmaps:["sky","local"]},()=>black);
            for(const kind of pointOnly?["point"]:Object.keys(flags)){
                lamp[17]=0;
                const dark=await render(kind,false,-.8);
                lamp[17]=4;
                const fixed=await render(kind,false,-.8);
                const live=await render(kind,true,-.8);
                const moved=await render(kind,true,.8);
                const restored=await render(kind,false,-.8);
                const numbers=JSON.stringify({kind,local,fixed,live,moved,restored});
                check(live[0]>.05&&live[0]>2*live[1]&&moved[1]>2*moved[0],numbers);
                check(local?live[0]>3*fixed[0]:live.every((x,i)=>x===fixed[i]),numbers);
                check(restored.every((x,i)=>x===fixed[i]),numbers);
                if(local){
                    // Both fixtures contribute highlights, only the new one
                    // contributes diffuse. Sorting must not mix up the flags.
                    const other=lamp.slice();other[0]++;
                    e.addActor(other);
                    const mixed=await render(kind,true,.8);
                    check(mixed.every((x,i)=>Math.abs(x-moved[i]-fixed[i]+dark[i])<.001),numbers);
                    e.actors.pop();
                    report[kind]={fixed,live,moved};
                }
            }
        }
        // Conserve independent sums in linear HDR, before bloom or exposure.
        // Black vs warm irradiance isolate the local atlas. The same geometry
        // then carries an emissive coating with and without that irradiance.
        ctx.fillStyle="#48321d";ctx.fillRect(0,0,8,8);
        const warm=await new Promise(ok=>swatch.toBlob(ok,"image/png"));
        const terms={};
        const peak=(p,q)=>Math.max(...p.map((x,i)=>Math.abs(x-q[i])));
        const subtract=(p,q)=>p.map((x,i)=>x-q[i]);
        for(const [name,map,glow] of [["base",black,0],["bake",warm,0],["emission",black,0.5],["both",warm,0.5]]){
            await e.mountSurfaces({version:1,layers:[],materials:[[.72,.5,.3,-1,1,1,0,glow,0,0,1,1]],
                instances:[{id:1,rect:[.5,.5,0,0],map:0,local:true}],
                lightmaps:["sky","local"]},file=>file==="local"?map:black);
            lamp[17]=0;
            const off=await render("point",true,-.8);
            lamp[17]=4;
            const on=await render("point",true,-.8);
            const moved=await render("point",true,.8);
            lamp[17]=0;
            const end=await render("point",true,.8);
            check(peak(off,end)===0,"Unlit reference changed after moving "+name);
            terms[name]={off,on,moved};
        }
        check(terms.bake.off[0]>terms.base.off[0]+0.01,"Missing baked light");
        check(terms.emission.off[0]>terms.base.off[0]+0.05,"Missing emission");
        let residue=0;
        for(const key of ["off","on","moved"]){
            const sum=peak(subtract(terms.both[key],terms.bake[key]),subtract(terms.emission[key],terms.base[key]));
            residue=Math.max(residue,sum);
            for(const term of Object.values(terms))
                residue=Math.max(residue,peak(subtract(term[key],term.off),subtract(terms.base[key],terms.base.off)));
        }
        check(residue<0.002,JSON.stringify({terms,residue}));
        report.energy={terms,residue};
        return report;
    }finally{e.dispose()}
}
try{
    if(!provided)execFileSync(PYTHON||"python3",["build.py","--modules",
        "levels,webgpu,surfaces,indirect"+(pointOnly?"":",rect_lights")+(tiled?",tiled_lights,local_shadows":""),
        "--compact","--sdk-only","--sdk",sdk],{cwd:fileURLToPath(new URL("../",import.meta.url))});
    const args=["--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-gpu",
        "--enable-features=Vulkan",...(hardware?["--use-vulkan=native","--use-angle=vulkan"]:
        ["--enable-unsafe-swiftshader","--use-angle=swiftshader","--use-vulkan=swiftshader","--use-webgpu-adapter=swiftshader"])];
    const browser=await chromium.launch({executablePath:CHROME_BIN,args});
    try{
        for(const backend of ["webgpu","webgl2"]){
            const page=await browser.newPage();
            await page.route("http://127.0.0.1/**",r=>r.request().url().endsWith("/sdk.mjs")?
                r.fulfill({contentType:"text/javascript",path:sdk}):
                r.fulfill({contentType:"text/html",body:"<html/>"}));
            await page.goto("http://127.0.0.1/");
            console.log(JSON.stringify(await page.evaluate(checkLights,{backend,hardware,pointOnly,tiled})));
            await page.close();
        }
    }finally{await browser.close()}
}finally{rmSync(scratch,{recursive:true,force:true})}
