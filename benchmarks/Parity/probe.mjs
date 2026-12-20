// Run only against the trusted local player served by manifest.py.
import {pathToFileURL} from 'node:url';
import {resolve} from 'node:path';
import {execFileSync} from 'node:child_process';
const {CHROME_BIN,SCHWARTZ_PLAYWRIGHT}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:'playwright');
const url=new URL(process.argv[2]);
if(url.hostname!=='127.0.0.1'||url.protocol!=='http:') throw Error('Expected local HTTP player');
const args=['--enable-unsafe-webgpu','--enable-gpu','--use-angle=vulkan',
    '--enable-features=Vulkan','--ignore-gpu-blocklist','--use-vulkan=native',
    '--disable-dev-shm-usage','--disable-gpu-shader-disk-cache'];
const options={executablePath:CHROME_BIN,headless:true,args};
const browser=await chromium.launch(options);
try{
    const version=execFileSync(CHROME_BIN||chromium.executablePath(),['--version'],{encoding:'utf8'}).trim();
    const data={product:version,chromium:browser.version(),headless:true,flags:args,runs:[]};
    for(const backend of ['webgpu','webgl2']){
        const errors=[];
        const p=await browser.newPage({viewport:{width:1920,height:1080},reducedMotion:'reduce'});
        p.setDefaultTimeout(90000);
        p.on('pageerror',()=>errors.push('pageerror'));
        await p.route('**/*',r=>{
            const h=new URL(r.request().url());
            return h.origin===url.origin||['data:','blob:'].includes(h.protocol)?r.continue():r.abort();
        });
        url.search=new URLSearchParams({capture:'',quality:'full',backend}).toString();
        let run;
        try{
            await p.goto(url.href,{waitUntil:'domcontentloaded'});
            await p.waitForFunction(()=>window.film||document.querySelector('#progress')?.hidden);
            run=await p.evaluate(async()=>{
                if(!window.film)throw Error('Showcase did not initialise');
                const f=window.film,e=f.e,d=e.device;
                e.canvas.width=1920;e.canvas.height=1080;
                e.api.rewind_effects?.();e.reset=true;
                f.seek(0);
                for(let i=0;i<8;i++) f.draw(0);
                const lighting=e.lightingStats();
                // One untimed reduced readback to reject a blank swapchain.
                const c=new OffscreenCanvas(48,27).getContext('2d',{willReadFrequently:true});
                c.drawImage(e.canvas,0,0,48,27);
                const raw=c.getImageData(0,0,48,27).data;
                let lo=255,hi=0;
                for(let i=0;i<raw.length;i+=4){
                    const l=(raw[i]+raw[i+1]+raw[i+2])/3;
                    lo=Math.min(lo,l);hi=Math.max(hi,l);
                }
                if(d.gl){
                    d.gl.finish();
                    if(d.gl.getError()||d.gl.isContextLost())throw Error('WebGL frame failed');
                }else{
                    await d.gpu.queue.onSubmittedWorkDone();
                    if(d.error)throw d.error;
                }
                const adapter=d.gpu?.adapterInfo;
                return {actual:e.backend,adapter:d.name,software:/swiftshader|llvmpipe|lavapipe|software raster/i.test(d.name)||
                    !!adapter?.isFallbackAdapter,deviceFeatures:d.gpu?[...d.gpu.features].sort():null,
                    quality:e.quality,taa:e.taa,frame:{timeSec:0,warmDraws:8,nonuniform:hi-lo>4,
                    internal:[lighting.width,lighting.height],output:[lighting.outputWidth,lighting.outputHeight]},
                    active:{cards:lighting.surfaceCache?.cards??null,reflections:lighting.surfaceCache?.reflections??null,
                    shadowPages:lighting.shadowPages?.resident??null,extraBounces:lighting.radiosity?.bounces??null,
                    cachedRayHits:lighting.transportLinks?.ready??null}};
            });
        }catch(e){
            errors.push(e.name==='TimeoutError'?'timeout':'load_or_draw_failed');
            console.error('Local player check failed',backend,String(e).slice(0,210));
            run={actual:null};
        }finally{await p.close()}
        data.runs.push({requested:backend,...run,fallback:!!run.actual&&run.actual!==backend,errors});
    }
    console.log(JSON.stringify(data));
}finally{await browser.close()}
