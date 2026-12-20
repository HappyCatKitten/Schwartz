// node tests/card_guides.mjs [--hardware] [baseline.mjs guided.mjs]
// Compares the same six-ray probe pass with and without emitter sampling.
import {execFileSync} from "node:child_process";
import {mkdtempSync,rmSync} from "node:fs";
import {tmpdir} from "node:os";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";

const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const options=process.argv.slice(2);
const hardware=options.includes("--hardware");
const supplied=options.filter(s=>!s.startsWith("--"));
if(supplied.length!==0&&supplied.length!==2)throw Error("Supply both SDKs or neither");
const scratch=mkdtempSync(join(tmpdir(),"schwartz-guides-"));
const files=["base","guided"].map((name,i)=>supplied.length?resolve(supplied[i]):join(scratch,name+".mjs"));

async function measure({backend,hardware,edge,guide}) {
    const [width,height,frames]=hardware?[640,360,96]:[320,180,48];
    const {createEngine}=await import(guide?"/guided.mjs":"/base.mjs");
    const check=(ok,message)=>{if(!ok)throw new Error(message)};
    const nx=64,ny=48,nz=66,pitch=1/16;
    const k=2,side=.25,source=2**(8*51/255)-1;
    const distance=4,eye=1.5;
    const canvas=Object.assign(document.createElement("canvas"),{width,height});
    const e=await createEngine(canvas,0,{backend});
    const d=e.device,{gpu,gl}=d;
    check(e.backend===backend&&d.hdr,"Expected HDR "+backend);
    check(e.modules.includes("card_guides")===guide,"Wrong guide selection");
    check(hardware?!/swiftshader/i.test(d.name):/swiftshader/i.test(d.name),"Unexpected adapter "+d.name);
    const errors=[];
    gpu?.addEventListener("uncapturederror",event=>errors.push(event.error.message));
    // This synthetic SCCARDS1 field contains a 25 cm white square
    // behind the eye, facing a planar diffuse target 4m from the emitter.
    function fixture() {
        const cards=nx*ny+16+(edge?nx*ny/2:0),rows=Math.ceil(cards/512);
        const points=Math.ceil(nx*ny*nz/2048)*2048;
        const data=new Uint8Array(64+4*(points+rows*512*13));
        data.set(new TextEncoder().encode("SCCARDS1"));
        new Uint32Array(data.buffer,8,4).set([nx,ny,nz,cards]);
        new Float32Array(data.buffer,24,4).set([-2,98.5,-.5*pitch,pitch]);
        const meta=64+points*4,base=meta+rows*512*4,layer=rows*1024*2*4;
        let count=0;
        for(let y=0;y<ny;y++)for(let z=0;z<nz;z++)for(let x=0;x<nx;x++){
            const offset=64+4*(x+nx*(z+nz*y));
            const dx=Math.max(0,30-x,x-33),dy=Math.max(0,22-y,y-25);
            const d=Math.min(z,Math.hypot(dx,dy,64-z),edge?Math.hypot(Math.max(0,32-x),32-z):Infinity);
            if(d>0){data[offset+3]=Math.min(255,Math.floor(d*8));continue;}
            const i=count++;
            data[offset]=count&255;data[offset+1]=count>>8;
            data.set([x,y,z,k],meta+4*i);
            const group=2*(i%512)+2048*Math.floor(i/512);
            for(const q of [0,1,1024,1025]){
                const p=base+4*(group+q);
                if(z!==32)data.fill(255,p,p+3);
                data[p+3]=128;
                data.set([z?255:128,z?255:128,255,0],p+layer);
                if(z===64)data.fill(51,p+2*layer,p+2*layer+3);
            }
        }
        check(count===cards,"Wrong fixture");
        return data;
    }
    const tw=width/10,th=height/10,count=tw*th;
    // Use the source intensity and bias applied by the gather. Symmetric
    // Gauss-Legendre integration accounts for both foreshortening factors.
    function reference(){
        const fov=Math.tan(Math.PI/6),span=2*eye*fov/height;
        // Flat +Z packed as an octahedral RG8 normal and decoded again.
        const [nx,ny,nz]=[1,1,253].map(v=>v/Math.sqrt(253*253+2));
        const values=new Float64Array(count);
        const samples=[-.8611363116,-.3399810436,.3399810436,.8611363116];
        const weights=[.3478548451,.6521451549,.6521451549,.3478548451];
        const bias=.19*pitch,d=distance-bias*nz;
        const half=side*.5;
        for(let y=0;y<th;y++)for(let x=0;x<tw;x++){
            const X=(x*10+5.5-width*.5)*span+bias*nx;
            const Y=(y*10+5.5-height*.5)*span+bias*ny;
            const end=edge?Math.max(-half,Math.min(half,X-X*d/(2-bias*nz))):half;
            const du=(end+half)*.5;
            let sum=0;
            for(let u=0;u<4;u++)for(let v=0;v<4;v++){
                const dx=(end-half)*.5+du*samples[u]-X,dy=half*samples[v]-Y;
                const d2=dx*dx+dy*dy+d*d;
                sum+=weights[u]*weights[v]*d*(dx*nx+dy*ny+d*nz)/(d2*d2);
            }
            values[y*tw+x]=source*sum*du*half/Math.PI;
        }
        return values;
    }
    const target=reference();
    function stats(){
        const sum=new Float64Array(count);
        let squares=0,power=0,error=0,streak=0,peak=0,lit=0,hit=0,n=0;
        const prev=new Float64Array(count);
        return {
            add(samples){
                for(let i=0;i<count;i++){
                    const x=2**(4*samples[4*i])-1;
                    check(Number.isFinite(x),"Invalid sample");
                    if(x>0)hit++;
                    sum[i]+=x;
                    squares+=x*x;
                    power+=target[i]*target[i];
                    error+=(x-target[i])**2;
                    lit+=target[i];
                    if(n>0)streak+=(x-prev[i])**2;
                    prev[i]=x;
                    peak=Math.max(peak,x);
                }
                n++;
            },
            report(){
                const average=sum.reduce((t,x)=>t+x,0)/lit;
                const total=n*count;
                const spatial=sum.reduce((t,x,i)=>t+(x/n-target[i])**2,0)*n;
                // Rescale the measured field by one global multiplier before
                // computing the energy-matched error. Uniform dimming cannot
                // masquerade as an improvement in noise or edge placement.
                const matched=squares/(average*average)-(squares+power-error)/average+power;
                const oscillation=Math.max(0,squares-sum.reduce((t,x)=>t+x*x/n,0));
                const db=s=>+(10*Math.log10(power/Math.max(1e-16,s))).toFixed(2);
                return {ratio:+average.toFixed(5),snr:db(error),matched:db(matched),static:db(spatial),temporal:db(oscillation),
                    rmsDelta:+Math.sqrt(streak/(total-count)).toFixed(8),peak:+peak.toFixed(7),hit:+(hit/total).toFixed(5)};
            }
        };
    }
    // Replay only the probe gather. Timed repetitions do not include data
    // transfers, filtering, or presentation. Never used by the game engine.
    async function timing(){
        if(!gpu?.features.has("timestamp-query"))return null;
        const N=32,total=2*N;
        const set=gpu.createQuerySet({type:"timestamp",count:total});
        const query=gpu.createBuffer({size:total*8,usage:GPUBufferUsage.QUERY_RESOLVE|GPUBufferUsage.COPY_SRC});
        const out=gpu.createBuffer({size:total*8,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
        try{
            const enc=gpu.createCommandEncoder();
            for(let i=0;i<N;i++){
                const pass=enc.beginRenderPass({colorAttachments:[{view:d.textures[55].view,loadOp:"clear",storeOp:"store"}],
                    timestampWrites:{querySet:set,beginningOfPassWriteIndex:i*2,endOfPassWriteIndex:i*2+1}});
                pass.setPipeline(d.pipelines.screenProbe);
                pass.setBindGroup(0,d.group("screenProbe",0,0));pass.draw(3);pass.end();
            }
            enc.resolveQuerySet(set,0,total,query,0);enc.copyBufferToBuffer(query,0,out,0,total*8);
            gpu.queue.submit([enc.finish()]);await out.mapAsync(GPUMapMode.READ);
            const t=new BigUint64Array(out.getMappedRange());
            const ms=Array.from({length:N},(_,i)=>Number(t[i*2+1]-t[i*2])*1e-6).sort((a,b)=>a-b);
            return [ms[8],ms[16],ms[24]].map(t=>+t.toFixed(4));
        } finally {query.destroy();out.destroy();set.destroy();}
    }
    try{
        e.actors=[];e.camera=[0,100,eye,0,0,60];
        const box=(position,size,white,glow)=>{
            const a=e.createActor(0,position);
            a.splice(9,10,...size,white,white,white,1,0,glow,-1);
            a[27]=.05;e.addActor(a);
        };
        box([0,100,-.05],[4,3,.1],1,0);
        box([0,100,4.005],[side,side,.01],1,source);
        if(edge)box([1,100,2],[2,3,.005],0,0);
        for(const i of [4,6,7,11,15,17,19,20,21,22,30,31,35,36,37,38,39])e.settings[i]=0;
        e.settings[18]=1;e.quality=2;e.taa=false;e.resolution=1;
        e.updateSettings();e.updateActors();e.setRadiance(false);
        e.setSurfaceCache(fixture());
        const raw=stats(),filtered=stats();
        const stride=Math.ceil(tw*8/256)*256;
        const size=stride*th;
        const jobs=gpu?.createBuffer({size:size*2,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
        const rows=new Float32Array(count*4);
        for(let frame=0;frame<frames+16;frame++){
            e.draw(0);
            if(frame<16)continue;
            const slots=[55,56+frame%2];
            if(gpu){
                const enc=gpu.createCommandEncoder();
                for(let i=0;i<2;i++)enc.copyTextureToBuffer({texture:d.textures[slots[i]].tex},
                    {buffer:jobs,offset:i*size,bytesPerRow:stride},[tw,th]);
                gpu.queue.submit([enc.finish()]);await jobs.mapAsync(GPUMapMode.READ);
                const bytes=jobs.getMappedRange();
                for(let i=0;i<2;i++){
                    for(let y=0;y<th;y++){
                        const pixel=new Uint16Array(bytes,i*size+y*stride,tw*4);
                        for(let j=0;j<pixel.length;j+=4){
                            const v=pixel[j],q=v>>10&31,f=v&1023;
                            rows[y*tw*4+j]=q===31?NaN:(q?(1024+f)*2**(q-25):f*2**-24);
                        }
                    }
                    [raw,filtered][i].add(rows);
                }
                jobs.unmap();
            }else{
                for(let i=0;i<2;i++){
                    gl.bindFramebuffer(gl.READ_FRAMEBUFFER,d.targets[slots[i]].fbo);
                    gl.readPixels(0,0,tw,th,gl.RGBA,gl.FLOAT,rows);
                    check(gl.getError()===gl.NO_ERROR,"GL readback");
                    [raw,filtered][i].add(rows);
                }
                gl.bindFramebuffer(gl.READ_FRAMEBUFFER,null);
            }
        }
        jobs?.destroy();
        const ms=hardware?await timing():null;
        check(!d.error&&!errors.length,d.error?.message||errors[0]);
        return {device:d.name,guide:e.modules.includes('card_guides'),edge,width,height,frames,raw:raw.report(),filtered:filtered.report(),ms};
    }finally{e.dispose();}
}

try{
    if(!supplied.length)for(const [i,path] of files.entries()){
        const modules="webgpu,surface_cache,profiling"+(i?",card_guides":"");
        execFileSync(PYTHON||"python3",["build.py","--modules",modules,"--compact","--sdk-only","--sdk",path],
            {cwd:fileURLToPath(new URL("../",import.meta.url)),stdio:"inherit"});
    }
    for(const backend of ["webgpu","webgl2"]){
        const args=["--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-gpu"];
        if(hardware||backend==="webgpu")args.push("--use-angle=vulkan","--enable-features=Vulkan");
        else args.push("--use-angle=swiftshader");
        if(!hardware)args.push("--enable-unsafe-swiftshader","--use-vulkan=swiftshader","--use-webgpu-adapter=swiftshader");
        const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,args});
        try{
            const page=await browser.newPage();
            await page.route("http://127.0.0.1/**",r=>{
                const name=new URL(r.request().url()).pathname;
                if(name==="/base.mjs"||name==="/guided.mjs")
                    return r.fulfill({contentType:"text/javascript",path:files[Number(name==="/guided.mjs")]});
                return r.fulfill({contentType:"text/html",body:"<html/>"});
            });
            await page.goto("http://127.0.0.1/");
            for(const edge of [false,true]){
                const run=guide=>page.evaluate(measure,{backend,hardware,edge,guide});
                const a=await run(false),b=await run(true);
                console.log(JSON.stringify({baseline:a,guided:b}));
                if(Math.abs(b.filtered.ratio-1)>.05||Math.abs(b.raw.ratio-1)>.05)
                    throw Error("Lost or inflated emitted energy");
                if(b.filtered.matched<a.filtered.matched+12||b.filtered.rmsDelta>a.filtered.rmsDelta*.25)
                    throw Error("No significant improvement in probe sampling");
                if(b.raw.peak>.01||b.raw.hit<(edge ? .4 : .9))
                    throw Error("Targeted rays missed the compact emitter or produced an outlier");
            }
        }finally{await browser.close();}
    }
}finally{rmSync(scratch,{recursive:true,force:true});}
