// Atlas-level regression for cached diffuse transport. See docs/transport_links.md.
import {execFileSync} from "node:child_process";
import {mkdtempSync,rmSync,mkdirSync,writeFileSync} from "node:fs";
import {tmpdir} from "node:os";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";
const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const root=fileURLToPath(new URL("../",import.meta.url));
const args=process.argv.slice(2);
const hardware=args.includes("--hardware"),timings=args.includes("--timings"),room=args.includes("--room");
const guided=!args.includes("--unguided"),precise=args.includes("--precise-emission");
const layered=args.includes("--layered-cards");
if(layered&&!room)throw Error("--layered-cards needs the --room fixture");
const images=args.includes("--images")?resolve(args[args.indexOf("--images")+1]):null;

function build(dir){
    const command=(name,...args)=>execFileSync(name,args,{cwd:root,stdio:"inherit"});
    if(room){
        command("cargo","run","--release","--example","card_room","--features","levels","--",dir);
        command("cargo","run","--release","--example","surface_cards","--features","radiance,surfaces,levels",
            "--",join(dir,"open.scw"),"-",join(dir,"open.bin"),"--center","0","1.875",".875",
            "--dims","144","80","104","--pitch",".0625",...(precise?["--precise-emission"]:[]),
            ...(layered?["--secondary-cards","131072"]:[]));
    }
    const modules="transport_links,card_occluders,profiling,render_graph,reflections"+
        (guided?",card_guides":"")+(layered?",layered_cards":"");
    command(PYTHON||"python3","build.py","--modules",modules,...(room?["--level",join(dir,"open.scw")]:[]),
        "--sdk-only","--compact","--sdk",join(dir,"engine.mjs"));
}

async function verify({hardware,guided,room,timings,capture,precise}){
    const {createEngine}=await import("/engine.mjs");
    const file=async name=>new Uint8Array(await(await fetch(name)).arrayBuffer());
    const check=(ok,message)=>{if(!ok)throw new Error(message)};
    const canvas=Object.assign(document.createElement("canvas"),{width:room?640:128,height:room?360:72});
    const e=await createEngine(canvas,0,{backend:"webgpu"}),d=e.device,{gpu}=d,errors=[];
    gpu.addEventListener("uncapturederror",event=>errors.push(event.error.message));
    const stats=()=>e.lightingStats();
    const links=()=>stats().transportLinks;
    const energy=()=>stats().radiosity;
    const report={device:d.name,guided,room,precise,images:{}};
    function clean(){check(!errors.length&&!d.error,errors[0]||d.error?.message)}
    function draw(){
        e.draw(0);
        const {radiosity:r,transportLinks:l}=stats();
        check(r.written*r.raysPerCard*512<=r.budget,"Exceeded capture ray budget");
        check(l.allocatedBytes<=l.maxBytes&&l.lookups<=l.maxLookups,"Exceeded replay limits");
        check((d.transportLinks?.size??0)===l.allocatedBytes,"Storage accounting");
        if(l.ready)check(l.builtRows===r.rows&&!!l.allocatedBytes,"Published incomplete links");
        if(l.state==="recording")check(!l.lookups,"Exposed a partial solution");
        return r;
    }
    function settle(){
        for(let i=1;i<=128;i++)if(draw().visible===energy().bounces)return i;
        throw Error("No steady state "+JSON.stringify(stats()));
    }
    function edit(row){
        e.buffer().set(row);
        check(e.api.set_actor(e.actors.indexOf(row)),"Actor edit rejected");
    }
    async function read(){
        const {visible,rows}=energy();
        check(visible>0,"Attempted to read an unpublished atlas");
        const buffer=gpu.createBuffer({size:rows*2048,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
        try{
            const enc=gpu.createCommandEncoder();
            enc.copyTextureToBuffer({texture:d.textures[59+visible%2].tex},{buffer,bytesPerRow:2048},[512,rows]);
            gpu.queue.submit([enc.finish()]);
            await buffer.mapAsync(GPUMapMode.READ);
            clean();
            const rgba=new Uint8Array(buffer.getMappedRange()),out=new Float32Array(rows*512*3);
            for(let i=0,j=0;i<rgba.length;i+=4){
                const scale=2**(rgba[i+3]-32)/255;
                for(let k=0;k<3;k++)out[j++]=rgba[i+k]*scale;
            }
            return out;
        }finally{buffer.destroy()}
    }
    // Rewind the screen-probe sequence before each matched frame. Reading
    // scene-linear HDR excludes the grade and checks the published atlas.
    async function screen(name){
        if(capture)report.images[name]=canvas.toDataURL();
        const {width:w,height:h}=d.targets[19];
        const stride=Math.ceil(w/32)*256;
        const buffer=gpu.createBuffer({size:stride*h,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
        try{
            const enc=gpu.createCommandEncoder();
            enc.copyTextureToBuffer({texture:d.textures[19].tex},{buffer,bytesPerRow:stride},[w,h]);
            gpu.queue.submit([enc.finish()]);
            await buffer.mapAsync(GPUMapMode.READ);
            const hdr=new Float16Array(buffer.getMappedRange()),out=new Float32Array(w*h*3);
            for(let y=0;y<h;y++)for(let x=0;x<w;x++){
                const i=y*stride/2+x*4;
                for(let k=0;k<3;k++)out[(y*w+x)*3+k]=hdr[i+k];
            }
            return out;
        }finally{buffer.destroy()}
    }
    const sum=a=>a.reduce((s,v)=>s+v,0);
    const difference=(a,b)=>a.reduce((s,v,i)=>s+Math.abs(v-b[i]),0);
    function compare(image,ref){
        const scale=sum(ref),error=difference(image,ref)/Math.max(scale,1e-8);
        check(scale>0&&error<.0005,"Indirect energy drift "+error+" (reference "+scale+")");
        return error;
    }
    // A small red emitter faces a patchwork of tints. Unequal dimensions
    // force a padded final row. Sparse holes test the miss denominator.
    function fixture(){
        const w=31,h=21,zMax=4,pitch=.125,cards=2*w*h,padded=Math.ceil(cards/512)*512;
        const points=Math.ceil(w*h*(zMax+1)/2048)*2048;
        const data=new Uint8Array(64+4*(points+padded*13));
        data.set(new TextEncoder().encode("SCCARDS1"));
        new Uint32Array(data.buffer,8,4).set([w,h,zMax+1,cards]);
        new Float32Array(data.buffer,24,4).set([-w*pitch/2,100-h*pitch/2,-.5*pitch,pitch]);
        const meta=64+points*4,base=meta+padded*4,layer=padded*16;
        for(let y=0;y<h;y++)for(let z=0;z<=zMax;z++)for(let x=0;x<w;x++){
            const offset=64+4*(x+w*(z+(zMax+1)*y));
            if(z&&z<zMax){data[offset+3]=8*Math.min(z,zMax-z);continue;}
            const i=x+y*w+(z?w*h:0);
            data[offset]=(i+1)&255;data[offset+1]=(i+1)>>8;
            data.set([x,y,z,2],meta+4*i);
            const first=2*(i%512)+2048*Math.floor(i/512);
            for(const q of [0,1,1024,1025]){
                if((q+i)%17===0)continue;
                const p=base+4*(first+q);
                data.set([160+x,150+y,170+q%2*36,128],p);
                data.set([z?255:128,z?255:128,(i%7===0?102:255),0],p+layer);
                if(z&&x<11&&y>5&&y<16)data.set([62,0,0,precise?5:0],p+2*layer);
            }
        }
        return data;
    }
    let lamp,door,cards;
    function move(x,glow=6){
        lamp[3]=x;
        lamp.splice(12,3,.18,.45,1);
        lamp[17]=glow;
        edit(lamp);
    }
    async function setup(){
        e.taa=false;e.setRadiance(false);e.setRenderGraph(true);
        if(room){
            e.loadLevel(await file("/open.scw"));
            e.quality=2;
            cards=await file("/open.bin");
            if(e.modules.includes("layered_cards")){
                report.secondary=new DataView(cards.buffer,cards.byteOffset).getUint32(40,true);
                check(report.secondary>0&&cards[7]===50,"Missing secondary capture");
            }
            lamp=e.actors.find(a=>a[0]===42001);
        }else{
            e.actors=[];e.camera=[0,100,.25,0,0,60];e.quality=3;
            door=e.createActor(0,[6,100,.25]);
            door.splice(9,10,5,5,.02,0,0,0,1,0,0,-1);
            e.addActor(door);
            lamp=e.createActor(15,[0,100,.25]);
            lamp[27]=1.4;
            e.addActor(lamp);
            for(const i of [4,6,7,11,15,17,19,20,21,22,30,31,35,36,37,38,39])e.settings[i]=0;
            e.settings[18]=1;e.updateSettings();e.updateActors();
            cards=fixture();
        }
        if(precise){
            const n=new DataView(cards.buffer,cards.byteOffset).getUint32(20,true);
            const first=cards.length-Math.ceil(n/512)*512*16;
            let found=false;
            for(let i=first+3;i<cards.length;i+=4)if(cards[i]){found=true;break;}
            check(found,"Missing precision test data");
        }
        e.setSurfaceCache(cards);e.configureSurfaceCache({specular:0});
        move(-1);
    }
    async function checkLifecycle(){
        const {rows,raysPerCard}=energy();
        const generation=links().generation;
        const budget=rows*512*raysPerCard;
        e.setTransportLinks(true,{maxLookups:budget});
        move(.23);
        check(draw().visible===1&&links().lookups===budget,"One-iteration budget");
        move(-.31);check(draw().visible===1&&links().generation===generation,"Stale iteration");
        check(draw().visible===2&&draw().visible===3,"Did not catch up on quiet frames");
        e.reset=true;e.camera[0]+=.17;canvas.width+=7;
        check(draw().visible===3&&!links().iterations&&links().generation===generation,"Camera invalidated links");
        e.setTransportLinks(true);
        move(0,0);
        check(draw().visible===3&&sum(await read())>0,"Expected emissive transfer");
        e.configureSurfaceCache({emission:0});
        settle();
        check(sum(await read())===0,"Stale emitter");
        check(links().generation===generation+Number(guided),"Wrong guide invalidation");
        e.configureSurfaceCache({emission:1});settle();
        e.setSurfaceOccluders([door[0]]);
        door[3]=0;edit(door);
        check(!draw().visible,"Exposed stale shutter");
        settle();check(sum(await read())===0,"Opaque shutter leaked");
        door[3]=6;edit(door);
        check(!draw().visible,"Exposed stale opening");
        settle();check(sum(await read())>0,"Shutter failed to reopen");
        door[3]=0;door[12]=.8;door[17]=2;edit(door);draw();
        check(links().state==="dynamic-hit"&&!links().allocatedBytes,"Live emissive box fallback");
        settle();check(sum(await read())>0,"No ordinary emitter contribution");
        e.setSurfaceOccluders([]);settle();
        check(links().ready,"Links did not recover");
        e.quality=2;settle();
        check(energy().raysPerCard===12&&links().allocatedBytes===rows*512*8*14,"Quality refresh");
        e.quality=0;draw();
        check(!links().allocatedBytes&&!energy().active,"Quality zero");
        e.quality=3;settle();
        const preserved=links().generation;
        let failed=false;
        try{e.setSurfaceCache(new Uint8Array(64))}catch{failed=true}
        check(failed&&draw().visible===3&&links().generation===preserved,"Invalid remount damaged state");
        e.setSurfaceCache(cards);
        check(!links().allocatedBytes&&!draw().visible,"Capture replacement did not detach");
        settle();check(links().generation>preserved,"Capture did not regenerate");
        for(const [limit,state] of [[{maxBytes:1},"memory-limit"],[{maxLookups:1},"lookup-limit"]]){
            e.setTransportLinks(true,limit);move(.27);draw();
            check(links().state===state&&!links().allocatedBytes,"Bad fallback "+state);
            settle();check(sum(await read())>0,"Ordinary fallback did not solve");
            e.setTransportLinks(true);settle();
        }
        // Arm a previously solved odd transfer count without overwriting
        // the front atlas during the slice recording phase.
        e.setTransportLinks(false);
        const old=await read();
        e.setTransportLinks(true);
        check(draw().visible===3&&!links().ready,"Lost the settled solution during opt in");
        compare(await read(),old);
        e.setSurfaceCache(null);check(!links().allocatedBytes&&!draw().active,"Detached storage leaked");
    }
    // Optional isolated timing. The profiling host supplies a hook immediately
    // before each render pass. Timestamp writes and readbacks exist only here.
    async function benchmark(){
        const supported=gpu.features.has("timestamp-query");
        const querySet=supported&&gpu.createQuerySet({type:"timestamp",count:16});
        const resolve=supported&&gpu.createBuffer({size:128,usage:GPUBufferUsage.QUERY_RESOLVE|GPUBufferUsage.COPY_SRC});
        const stage=supported&&gpu.createBuffer({size:128,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
        let labels=[];
        if(supported)d.profileTimer={
            stamp(desc){
                if(!["cardLight","recordLinks","cardBounce","replayDirect","replayIndirect"].includes(desc.label))return;
                const i=labels.length*2;
                desc.timestampWrites={querySet,beginningOfPassWriteIndex:i,endOfPassWriteIndex:i+1};
                labels.push(desc.label);
            },
            resolve(encoder){
                if(!labels.length)return;
                encoder.resolveQuerySet(querySet,0,labels.length*2,resolve,0);
                encoder.copyBufferToBuffer(resolve,0,stage,0,labels.length*16);
            }
        };
        const steps=hardware?16:4;
        const median=values=>{
            values.sort((a,b)=>a-b);
            return .5*(values[Math.floor(values.length/2)]+values[Math.floor((values.length-1)/2)]);
        };
        async function sequence(mode){
            const samples=[];
            e.setTransportLinks(mode!=="ordinary");
            e.setRadiosity(room?2:3,4194304);
            for(let i=-2;i<steps;i++){
                if(mode==="recording"){
                    e.setTransportLinks(false);
                    e.setTransportLinks(true);
                }
                move(.61*Math.sin((i+1)*.92));
                const sample={frames:0,wallMs:0,traceMs:0,recordMs:0,replayMs:0,relightMs:0};
                for(let j=0;j<8;j++){
                    labels=[];
                    const start=performance.now();
                    const r=draw();
                    await gpu.queue.onSubmittedWorkDone();
                    sample.wallMs+=performance.now()-start;
                    sample.frames++;
                    if(supported&&labels.length){
                        await stage.mapAsync(GPUMapMode.READ);
                        const data=new BigUint64Array(stage.getMappedRange());
                        for(const [k,name] of labels.entries()){
                            const ms=Number(data[2*k+1]-data[2*k])/1e6;
                            if(name==="cardLight")sample.relightMs+=ms;
                            else if(name==="cardBounce")sample.traceMs+=ms;
                            else if(name==="recordLinks")sample.recordMs+=ms;
                            else sample.replayMs+=ms;
                        }
                        stage.unmap();
                    }
                    if(r.visible===r.bounces)break;
                }
                if(i>=0)samples.push(sample);
            }
            return Object.fromEntries(Object.keys(samples[0]).filter(k=>supported||k==="frames"||k==="wallMs")
                .map(k=>[k,median(samples.map(s=>s[k]))]));
        }
        try{
            await gpu.queue.onSubmittedWorkDone();
            const timing={steps,timestamps:supported};
            for(const mode of ["ordinary","recording","replay"])timing[mode]=await sequence(mode);
            return timing;
        }finally{
            d.profileTimer=null;
            if(supported){querySet.destroy();resolve.destroy();stage.destroy()}
            e.setRadiosity(room?2:3,room?196608:16384);
        }
    }

    try{
        check(hardware?!/swiftshader|llvmpipe/i.test(d.name):/swiftshader/i.test(d.name),"Wrong GPU "+d.name);
        check(guided===e.modules.includes("card_guides"),"Unexpected guiding");
        await setup();
        const n=room?2:3;
        e.setRadiosity(n,4194304);
        const positions=[-.86,-.42,.09,.58,.92],reference=[];
        let moving,settled;
        for(const [i,x] of positions.entries()){
            move(x);
            if(room&&i===2)e.api.rewind_effects();
            const first=draw();
            if(room&&i===2)moving=await screen("ordinary-motion");
            if(reference.length)check(!first.written&&!first.visible,"Ordinary moving solver changed");
            settle();reference.push(await read());
            if(room&&i===2){e.api.rewind_effects();draw();settled=await screen("ordinary-settled")}
            check(!links().enabled&&!d.transportLinks&&!d.pipelines.recordLinks,"Allocated before opt in");
        }
        report.motion=difference(reference[0],reference.at(-1))/sum(reference[0]);
        check(report.motion>.001,"Lamp did not affect indirect light");
        check(e.setTransportLinks(true),"Opt in failed");
        e.setRadiosity(n,room?196608:16384);
        const {rows,raysPerCard}=energy(),slice=Math.floor(energy().budget/(512*raysPerCard));
        report.recordFrames=Math.ceil(rows/slice);
        for(let i=1;i<=report.recordFrames;i++){
            move(-.8+.05*i);
            const r=draw();
            check(links().builtRows===Math.min(rows,i*slice),"Moving lamp restarted recording");
            check(r.visible===(i===report.recordFrames?n:0),"Unexpected publication "+JSON.stringify(stats()));
        }
        report.errors=[];
        for(const [i,x] of positions.entries()){
            move(x);
            if(room&&i===2)e.api.rewind_effects();
            const r=draw();
            if(room&&i===2){
                const current=await screen("linked-motion");
                report.movingHdrError=difference(moving,settled)/sum(settled);
                report.linkedHdrError=compare(current,settled);
                check(report.movingHdrError>.001,"Missing screen contribution");
            }
            check(r.visible===n&&!r.written&&links().generation===1&&links().iterations===n,
                "Moving lamp invalidated links "+JSON.stringify(stats()));
            report.errors.push(compare(await read(),reference[i]));
        }
        report.active=links();
        check(!draw().written&&!links().lookups,"Repeated static work");
        if(timings)report.timings=await benchmark();
        if(!room)await checkLifecycle();
        e.setTransportLinks(false);
        check(!d.transportLinks&&!d.pipelines.recordLinks&&!links().enabled,"Disable leaked storage");
        e.setSurfaceCache(cards);e.setTransportLinks(true);
        settle();
        e.setRadiosity(0);
        check(!d.transportLinks&&!links().allocatedBytes&&!energy().active,"Zero bounces retained links");
        await gpu.queue.onSubmittedWorkDone();
        clean();
        return report;
    }finally{e.dispose()}
}

async function main(dir){
    build(dir);
    const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
        args:["--enable-gpu","--enable-unsafe-webgpu","--ignore-gpu-blocklist","--enable-features=Vulkan",
            ...(hardware?["--use-angle=vulkan","--use-vulkan=native"]:
                ["--use-angle=swiftshader","--use-vulkan=swiftshader","--enable-unsafe-swiftshader"])]});
    try{
        const page=await browser.newPage();
        await page.route("http://127.0.0.1/**",route=>{
            const path=new URL(route.request().url()).pathname;
            if(path==="/")return route.fulfill({contentType:"text/html",body:"<html/>"});
            if(path==="/engine.mjs")return route.fulfill({contentType:"text/javascript",path:join(dir,path)});
            if(/^\/open\.(bin|scw)$/.test(path))
                return route.fulfill({contentType:"application/octet-stream",path:join(dir,path)});
            return route.abort();
        });
        await page.goto("http://127.0.0.1/");
        const {images:captures,...report}=await page.evaluate(verify,{hardware,guided,room,timings,precise,capture:!!images});
        if(images){
            mkdirSync(images,{recursive:true});
            for(const [name,url] of Object.entries(captures))
                writeFileSync(join(images,name+".png"),Buffer.from(url.split(",")[1],"base64"));
        }
        console.log(JSON.stringify(report));
    }finally{await browser.close()}
}
const dir=mkdtempSync(join(tmpdir(),"schwartz-links-"));
try{await main(dir)}finally{rmSync(dir,{recursive:true,force:true})}
