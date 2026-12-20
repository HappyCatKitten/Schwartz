// node tests/layered_cards.mjs [--hardware] [path/to/sdk.mjs]
// Compare opposed emitters to a closed-form diffuse transfer reference.
import {execFileSync} from "node:child_process";
import {mkdtempSync,rmSync} from "node:fs";
import {tmpdir} from "node:os";
import {resolve,join} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";
const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const hardware=process.argv.includes("--hardware");
const supplied=process.argv.slice(2).find(a=>!a.startsWith("--"));
const scratch=mkdtempSync(join(tmpdir(),"schwartz-layered-"));
const file=supplied?resolve(supplied):join(scratch,"test.mjs");

async function verify({backend,hardware}){
    const check=(ok,message)=>{if(!ok)throw new Error(message)};
    const {createEngine}=await import("/test.mjs");
    const canvas=Object.assign(document.createElement("canvas"),{width:160,height:90});
    const e=await createEngine(canvas,0,{backend}),d=e.device,{gpu,gl}=d,errors=[];
    gpu?.addEventListener("uncapturederror",event=>errors.push(event.error.message));
    // A 6 metre square source with separately coloured opposite sides.
    // Red faces the front matte wall, blue the back. The two surfaces share
    // cells, and the atlas crosses every byte boundary in a 2,304-pair run.
    const side=48,half=15,area=side*side;
    function fixture(dual,coincident=false,swap=false,corner=false){
        const layers=dual?4:3,count=layers*area;
        const field=Math.ceil(area*(2*half+1)/2048)*2048;
        const padded=Math.ceil(count/512)*512;
        const meta=64+field*4,base=meta+padded*4,tile=padded*16;
        const data=new Uint8Array(base+tile*3);
        data.set(new TextEncoder().encode(dual?"SCCARDS2":"SCCARDS1"));
        new Uint32Array(data.buffer,8,4).set([side,side,2*half+1,count]);
        new Float32Array(data.buffer,24,4).set([-3,97,-.0625,.125]);
        if(dual)new Uint32Array(data.buffer,40,1)[0]=area;
        for(let y=0;y<side;y++)for(let x=0;x<side;x++){
            const start=x+side*y,rank=area-1-start;
            for(let z=0;z<=2*half;z++){
                const offset=64+4*(x+side*(z+(2*half+1)*y));
                const gap=Math.min(z,2*half-z,Math.abs(z-half));
                if(gap){data[offset+3]=gap*8;continue;}
                const id=1+start+area*(z/half);
                data.set([id,id>>8,id>>16,0],offset);
                if(dual&&z===half){
                    data[offset+2]|=128|((rank>>8)&7)<<4;
                    data[offset+3]=rank;
                }
            }
            for(let l=0;l<layers;l++){
                const i=start+area*l,z=(l===3?1:l)*half;
                const src=l===1||l===3;
                const red=src&&((l===1)!==swap);
                const cross=corner&&red;
                const axis=(cross?0:2)|(dual&&l===1?(rank>>11)<<2:0);
                data.set([x,y,z,axis],meta+4*i);
                // The sun must enter through an open back during the shadow test.
                if(corner&&l===2)continue;
                const first=2*(i%512)+2048*Math.floor(i/512);
                for(const q of [0,1,1024,1025]){
                    const p=base+4*(first+q);
                    const depth=src&&!coincident?(red?65:192):128;
                    data.set(src?[0,0,0,depth]:[255,255,255,depth],p);
                    const back=src?red:l===2;
                    data.set(cross?[255,128,255,0]:back?[255,255,255,0]:[128,128,255,0],p+tile);
                    if(src)data[p+2*tile+(red?0:2)]=51;
                }
            }
        }
        return data;
    }
    async function read(id){
        const {width:w,height:h}=d.targets[id],pixels=new Uint8Array(w*h*4);
        if(gl){
            const old=gl.getParameter(gl.READ_FRAMEBUFFER_BINDING);
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,d.targets[id].fbo);
            gl.readPixels(0,0,w,h,gl.RGBA,gl.UNSIGNED_BYTE,pixels);
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,old);
            check(!gl.getError(),"WebGL readback");
        }else{
            const b=gpu.createBuffer({size:pixels.length,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
            try{
                const enc=gpu.createCommandEncoder();
                enc.copyTextureToBuffer({texture:d.textures[id].tex},{buffer:b,bytesPerRow:4*w},[w,h]);
                gpu.queue.submit([enc.finish()]);
                await b.mapAsync(GPUMapMode.READ);pixels.set(new Uint8Array(b.getMappedRange()));
            }finally{b.destroy()}
        }
        check(!d.error&&!errors.length,d.error?.message||errors[0]);
        return pixels;
    }
    // Integral h² / (pi*(x²+y²+h²)²) over the parallel source rectangle.
    // Split around the receiver into four quadrants of this antiderivative.
    function exact(x,y,coincident){
        const h=half-.19-(coincident?0:63.5/254);
        const edge=(a,b)=>a/Math.hypot(a,h)*Math.atan(b/Math.hypot(a,h));
        let integral=0;
        for(const a of [x+.5,side-x-.5])for(const b of [y+.5,side-y-.5])
            integral+=edge(a,b)+edge(b,a);
        return (2**(8*51/255)-1)*.98*integral/(2*Math.PI);
    }
    function measure(data,coincident){
        const response=[0,0];
        let energy=0,absolute=0,leak=0;
        for(let y=0;y<side;y++)for(let x=0;x<side;x++){
            const target=exact(x,y,coincident);
            for(const l of [0,2]){
                const p=4*(x+side*y+l*area);
                const m=2**(data[p+3]-32)/255;
                const value=data[p+l]*m;
                response[l/2]+=value;
                energy+=target;
                absolute+=Math.abs(target-value);
                leak=Math.max(leak,m*data[p+1],m*data[p+2-l]);
            }
        }
        check(leak===0,"Energy crossed opposing faces "+leak);
        return {relativeL1:absolute/energy,front:2*response[0]/energy,back:2*response[1]/energy};
    }
    try{
        check(e.backend===backend&&d.hdr&&e.modules.includes("layered_cards"),"Expected layered "+backend);
        check(hardware?!/swiftshader/i.test(d.name):/swiftshader/i.test(d.name),"Unexpected adapter "+d.name);
        e.actors=[];e.camera=[0,100,.25,0,0,60];
        for(const i of [4,6,7,11,15,17,19,20,21,22,30,31,35,36,37,38,39])e.settings[i]=0;
        e.settings[18]=1;e.quality=3;e.taa=false;e.resolution=1;
        e.updateSettings();e.updateActors();e.setRadiance(false);
        e.configureSurfaceCache({specular:0,emission:1});
        e.setRadiosity(1);
        async function settle(cached){
            for(let i=0;i<32;i++){
                e.draw(0);
                const s=e.lightingStats();
                if(s.radiosity.visible===1&&(!cached||s.transportLinks.ready))return read(60);
            }
            throw Error("No complete transfer");
        }
        const report={backend,device:d.name};
        for(const [name,dual,tie,swap] of [["legacy",false],["pair",true],["swapped",true,false,true],["coplanar",true,true]]){
            if(gpu)e.setTransportLinks(false);
            e.setSurfaceCache(fixture(dual,tie,swap));
            const ordinary=await settle(false);
            const result=report[name]=measure(ordinary,tie);
            if(dual)check(result.relativeL1<.15&&Math.abs(result.front-1)<.05&&Math.abs(result.back-1)<.05,
                "Incorrect transfer "+JSON.stringify(report));
            else check(result.back===0&&result.relativeL1>.49,"Expected missing back face");
            if(gpu&&name==="pair"){
                e.setTransportLinks(true);
                const cached=await settle(true);
                let changed=0;
                for(let j=0;j<cached.length;j++)changed+=Number(cached[j]!==ordinary[j]);
                check(changed===0,"Cached transfer differed in "+changed+" bytes");
                report.linkedBytes=cached.length;
            }
        }
        check(Math.abs(report.pair.relativeL1-report.swapped.relativeL1)<.00001,"Card order dependence");
        // At each corner the blades at constant X are parallel to the
        // sunlight. Only the perpendicular Z sheets can block this beam.
        if(gpu)e.setTransportLinks(false);
        e.setRadiosity(0);
        e.settings[2]=180;e.settings[3]=12;e.settings[4]=Math.PI;
        e.updateSettings();e.configureSurfaceCache({specular:0,emission:0});
        report.corner=[];
        for(const [dual,swap] of [[false,false],[true,false],[true,true]]){
            e.setSurfaceCache(fixture(dual,true,swap,true));
            e.draw(0);
            const bytes=await read(54);
            let sum=0;
            for(let y=8;y<40;y++)for(let x=8;x<40;x++){
                const i=y*side+x;
                const p=4*(2*(i%512)+2048*Math.floor(i/512));
                sum+=(bytes[p]/255)**2*Math.min(255,2**((bytes[p+3]-160)/8));
            }
            report.corner.push(sum/1024);
        }
        check(report.corner[0]>.9&&report.corner[1]===0&&report.corner[2]===0,
            "Incorrect cross-axis shadow "+JSON.stringify(report.corner));
        return report;
    }finally{e.dispose()}
}

try{
    if(!supplied)execFileSync(PYTHON||"python3",["build.py","--modules","layered_cards,transport_links",
        "--compact","--sdk-only","--sdk",file],{cwd:fileURLToPath(new URL("../",import.meta.url)),stdio:"inherit"});
    const results=[];
    for(const backend of ["webgpu","webgl2"]){
        const args=["--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-gpu"];
        if(hardware||backend==="webgpu")args.push("--use-angle=vulkan","--enable-features=Vulkan");
        else args.push("--use-angle=swiftshader");
        if(!hardware)args.push("--enable-unsafe-swiftshader","--use-vulkan=swiftshader","--use-webgpu-adapter=swiftshader");
        const browser=await chromium.launch({executablePath:CHROME_BIN,args});
        try{
            const p=await browser.newPage();
            await p.route("http://127.0.0.1/**",r=>new URL(r.request().url()).pathname==="/test.mjs"?
                r.fulfill({contentType:"text/javascript",path:file}):r.fulfill({contentType:"text/html",body:"<html/>"}));
            await p.goto("http://127.0.0.1/");
            const result=await p.evaluate(verify,{backend,hardware});
            console.log(JSON.stringify(result));results.push(result.pair);
        }finally{await browser.close();}
    }
    if(Math.abs(results[0].relativeL1-results[1].relativeL1)>.003)throw Error("Backend disagreement");
}finally{rmSync(scratch,{recursive:true,force:true});}
