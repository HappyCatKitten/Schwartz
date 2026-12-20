// Called by card_precision.py. All test substitutions are local to one new page.
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";
const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const [site,work,...options]=process.argv.slice(2);
const software=options.includes("--software"),layers=options.includes("--layers");
const viewport={width:768,height:432};
const html=readFileSync(join(site,"index.html"),"utf8");
assert(html.includes("fn encodeCardLight")&&html.includes("fn unpackCardEmission"),
    "Rebuild the local stage with the current WebGPU SDK");
if(layers)assert(html.includes("fn pairedCard"),"Include layered_cards in the stage SDK");
const manifest=html.match(/id="stage" type="application\/json">(.*?)<\/script>/);
const {sourceSunIlluminance,emissionGain}=JSON.parse(manifest[1]).meta;
const emission=Math.min(64,16.5/(sourceSunIlluminance*emissionGain));

// Keep the live lighting equation and coverage logic. Isolate the older
// logarithmic quantizer and two FP16 references at the WebGPU boundary.
function formats(mode){
    const api=GPUDevice.prototype;
    const intercept=(name,edit)=>{
        const fn=api[name];
        api[name]=function(desc){return fn.call(this,edit(desc))};
    };
    intercept("createShaderModule",desc=>{
        if(desc.label!=="lighting")return desc;
        let {code}=desc;
        const replace=(from,to)=>{
            if(code.split(from).length!==2)throw Error("Check card precision hook for "+from);
            code=code.replace(from,to);
        };
        const legacy=mode==="log8";
        if(legacy||mode.startsWith("fp16")){
            replace("return vec4f(sqrt(light*scale),(e+160.0)/255.0);",
                legacy?"return vec4f(log2(1.0+light)/8.0,1.0);":"return vec4f(light,1.0);");
            replace("return v.rgb*v.rgb*min(255.0,exp2((floor(255.0*v.a+0.5)-160.0)*0.125));",
                legacy?"return exp2(8.0*v.rgb)-1.0;":"return v.rgb;");
        }
        if(mode==="fp16Both")replace("unpackCardEmission(textureLoad(cardEmission, at, 0))",
            "textureLoad(cardEmission, at, 0).rgb");
        return {...desc,code};
    });
    if(!mode.startsWith("fp16"))return;
    intercept("createTexture",desc=>desc.label==="target 54"?{...desc,format:"rgba16float"}:desc);
    intercept("createRenderPipelineAsync",desc=>desc.fragment?.entryPoint==="cardLight"?
        {...desc,fragment:{...desc.fragment,targets:[{format:"rgba16float"}]}}:desc);
}

async function measure({mode,width,height,software,layers,emission}){
    const {film}=window,{e}=film,d=e.device,{gpu}=d;
    const check=(ok,message)=>{if(!ok)throw Error(message)};
    check(e.backend==="webgpu"&&e.quality===2&&!!gpu,"Expected WebGPU at quality 2");
    check(software===/llvmpipe|swiftshader/i.test(d.name),"Unexpected device "+d.name);
    e.canvas.width=width;e.canvas.height=height;
    film.seek(0);
    e.setRenderGraph?.(false);e.setAdaptiveProbes?.(false);e.setTransportLinks?.(false);
    const file=async name=>new Uint8Array(await(await fetch("/test/"+name)).arrayBuffer());
    const read=async id=>{
        const {tex}=d.textures[id],{width:w,height:h}=tex;
        const half=tex.format==="rgba16float",stride=w*(half?8:4);
        check((half||tex.format==="rgba8unorm")&&stride%256===0,"Unexpected target format");
        const b=gpu.createBuffer({size:stride*h,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
        try{
            const enc=gpu.createCommandEncoder();
            enc.copyTextureToBuffer({texture:tex},{buffer:b,bytesPerRow:stride},[w,h]);
            gpu.queue.submit([enc.finish()]);
            await b.mapAsync(GPUMapMode.READ);
            const array=half?Float16Array:Uint8Array;
            return new array(b.getMappedRange().slice(0));
        }finally{b.destroy()}
    };
    const stats=()=>e.lightingStats();
    if(layers)return window.compareLayers({e,d,gpu,film,check,file,read,stats,emission});
    e.setSurfaceCache(await file(mode==="precise"?"precise.bin":"original.bin"));
    if(mode==="fp16Both"){
        const raw=await file("raw.f16"),{width:w,height:h}=d.textures[53].tex;
        check(raw.byteLength===w*h*8,"Reference byte count mismatch");
        const tex=gpu.createTexture({size:[w,h],format:"rgba16float",
            usage:GPUTextureUsage.COPY_DST|GPUTextureUsage.TEXTURE_BINDING});
        gpu.queue.writeTexture({texture:tex},raw,{bytesPerRow:w*8},[w,h]);
        d.textures[53].tex.destroy();
        d.textures[53]={tex,view:tex.createView()};
        d.bindings=Object.create(null);
    }
    const copy=Object.assign(document.createElement("canvas"),{width,height});
    const ctx=copy.getContext("2d",{willReadFrequently:true});
    const render=n=>{
        e.setRadiosity(n,4194304);
        for(let i=0;i<12&&stats().radiosity.visible!==n;i++)film.draw(0);
        e.api.rewind_effects();e.reset=true;
        for(let i=0;i<16;i++)film.draw(0);
        check(stats().radiosity.visible===n,"Transfer did not settle");
        ctx.drawImage(e.canvas,0,0);
        return ctx.getImageData(0,0,width,height).data;
    };
    const before=render(0),after=render(4);
    let change=0,light=0;
    for(let i=0;i<after.length;i++)if(i%4!==3){
        change+=Math.abs(before[i]-after[i]);light+=after[i];
    }
    check(light>after.length,"Empty display");
    for(const id of [54,59,10,19]){
        const data=await read(id),rgb=new Float32Array(data.length*3/4);
        if(id===54)check((data instanceof Float16Array)===mode.startsWith("fp16"),"Direct atlas mismatch");
        for(let i=0,j=0;i<data.length;i+=4){
            const a=data[i+3];
            for(let c=0;c<3;c++){
                const v=data[i+c];
                rgb[j++]=id===59?v/255*2**(a-32):data instanceof Float16Array?v:
                    mode==="log8"?2**(8*v/255)-1:(v/255)**2*Math.min(255,2**((a-160)/8));
            }
        }
        await window.sendPixels(id,new Uint8Array(rgb.buffer).toBase64());
    }
    check(!d.error,String(d.error));
    return {adapter:d.name,displayMAE:change/(width*height*3)};
}

function compare(rows){
    const summary={};
    for(const target of [54,59,10,19]){
        const values={};
        for(const [name,row] of Object.entries(rows)){
            const x=row[target],a=rows.fp16Direct[target],b=rows.fp16Both[target];
            assert.equal(x.length,a.length);
            assert.equal(x.length,b.length);
            let active=0,light=0,directError=0,fullError=0,direct=0,full=0;
            for(let i=0;i<x.length;i++){
                if(i%3===0&&Math.max(x[i],x[i+1],x[i+2])>0)active++;
                light+=x[i];direct+=a[i];full+=b[i];
                directError+=Math.abs(x[i]-a[i]);fullError+=Math.abs(x[i]-b[i]);
            }
            assert(Number.isFinite(light)&&light>0&&direct>0&&full>0);
            values[name]={active,mean:light/x.length,directL1:directError/direct,fullL1:fullError/full};
        }
        summary[target]=values;
        if(target===54||target===59){
            assert(values.shared.directL1<values.log8.directL1,"Direct error at "+target);
            assert(values.precise.fullL1<values.shared.fullL1,"Emission error at "+target);
        }
    }
    return summary;
}

const args=["--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-gpu","--use-angle=vulkan",
    "--enable-features=Vulkan","--disable-dev-shm-usage",...(software?
        ["--enable-unsafe-swiftshader","--use-vulkan=swiftshader","--use-webgpu-adapter=swiftshader"]:
        ["--use-vulkan=native"])];
const browser=await chromium.launch({executablePath:CHROME_BIN,args});
const result={browser:browser.version(),viewport};
try{
    for(const [shot,camera] of [["street","1"],["bridge","2"]]){
        const rows={},modes=layers?["layers"]:["fp16Direct","fp16Both","log8","shared","precise"];
        const view=result[shot]={};
        for(const mode of modes){
            const page=await browser.newPage({viewport,reducedMotion:"reduce"}),errors=[];
            page.setDefaultTimeout(180000);
            page.on("pageerror",err=>errors.push(String(err)));
            page.on("console",m=>{if(m.type()==="error")errors.push(m.text())});
            await page.route("**/*",route=>{
                const url=new URL(route.request().url()),path=url.pathname;
                if(url.origin!=="http://127.0.0.1")return route.abort();
                if(path==="/")return route.fulfill({path:join(site,"index.html"),contentType:"text/html"});
                const chunk=/^\/chunks\/([a-f0-9]{64}\.bin)$/.exec(path);
                const test=/^\/test\/((?:original|precise|capped|full)\.bin|raw\.f16)$/.exec(path);
                if(!chunk&&!test)return route.fulfill({status:204});
                return route.fulfill({contentType:"application/octet-stream",
                    path:chunk?join(site,"chunks",chunk[1]):join(work,test[1])});
            });
            rows[mode]={};
            await page.exposeFunction("sendPixels",(id,b64)=>{
                const bytes=Buffer.from(b64,"base64");
                rows[mode][id]=new Float32Array(bytes.buffer,bytes.byteOffset,bytes.byteLength/4);
            });
            await page.addInitScript(formats,mode);
            if(layers)await page.addInitScript({path:fileURLToPath(new URL("card_layers.mjs",import.meta.url))});
            const query=new URLSearchParams({capture:"",backend:"webgpu",quality:"compact",camera,light:"day"});
            await page.goto("http://127.0.0.1/?"+query,{waitUntil:"domcontentloaded"});
            await page.waitForFunction(()=>window.film||document.querySelector("#progress")?.hidden);
            assert.deepEqual(errors,[]);
            view[mode]=await page.evaluate(measure,{mode,...viewport,software,layers,emission});
            assert.deepEqual(errors,[]);
            await page.close();
            console.error(shot,mode,view[mode].adapter);
        }
        if(!layers)view.targets=compare(rows);
    }
    console.log(JSON.stringify(result));
}finally{await browser.close()}
