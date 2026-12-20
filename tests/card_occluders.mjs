// node tests/card_occluders.mjs [--hardware] [Lightwell directory] [SDK.mjs]
// Run with a fresh open capture only. No closed capture is baked or uploaded.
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
const [folder,supplied]=options.filter(s=>!s.startsWith("--"));
const scratch=mkdtempSync(join(tmpdir(),"schwartz-door-"));
const room=folder?resolve(folder):scratch;
const sdk=supplied?resolve(supplied):join(scratch,"sdk.mjs");

async function verify({backend,hardware}){
    const {createEngine}=await import("/sdk.mjs");
    const check=(ok,message)=>{if(!ok)throw new Error(message)};
    const bytes=async path=>new Uint8Array(await (await fetch(path)).arrayBuffer());
    const [level,cards]=await Promise.all([bytes("/open.scw"),bytes("/open.bin")]);
    const width=320,height=180;
    const canvas=Object.assign(document.createElement("canvas"),{width,height});
    const e=await createEngine(canvas,0,{backend});
    const d=e.device,{gpu,gl}=d;
    check(e.backend===backend&&d.hdr,"Expected HDR "+backend);
    check(hardware?!/swiftshader/i.test(d.name):/swiftshader/i.test(d.name),"Unexpected adapter "+d.name);
    const errors=[];
    gpu?.addEventListener("uncapturederror",event=>errors.push(event.error.message));
    const stats=()=>e.lightingStats().surfaceCache;
    function frame(){e.draw(0);return stats();}
    function rejected(ids){
        try{e.setSurfaceOccluders(ids);}catch(err){if(err instanceof RangeError)return;}
        throw Error("Unexpectedly accepted "+ids);
    }

    // Test-only HDR readback. Return the same top-down screen coordinates
    // on both APIs. The card atlas itself follows the original file order.
    async function read(slot,x,y,w,h){
        const byte=slot===54;
        let pixels;
        if(gl){
            const data=byte?new Uint8Array(w*h*4):new Float32Array(w*h*4);
            const prev=gl.getParameter(gl.READ_FRAMEBUFFER_BINDING);
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,d.targets[slot].fbo);
            gl.readPixels(x,byte?y:height-y-h,w,h,gl.RGBA,byte?gl.UNSIGNED_BYTE:gl.FLOAT,data);
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,prev);
            check(gl.getError()===gl.NO_ERROR,"GL readback failed");
            pixels=data;
        }else{
            const stride=Math.ceil(w*(byte?4:8)/256)*256;
            const buffer=gpu.createBuffer({size:stride*h,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
            try{
                const enc=gpu.createCommandEncoder();
                enc.copyTextureToBuffer({texture:d.textures[slot].tex,origin:[x,y]},
                    {buffer,bytesPerRow:stride},[w,h]);
                gpu.queue.submit([enc.finish()]);
                await buffer.mapAsync(GPUMapMode.READ);
                const raw=buffer.getMappedRange();
                pixels=new Float32Array(w*h*4);
                for(let row=0;row<h;row++){
                    const dst=pixels.subarray(row*w*4,(row+1)*w*4);
                    if(byte)dst.set(new Uint8Array(raw,row*stride,w*4));
                    else{
                        const input=new Uint16Array(raw,row*stride,w*4);
                        for(let i=0;i<dst.length;i++){
                            const v=input[i],q=v>>10&31,f=v&1023;
                            dst[i]=q===31?NaN:(v&32768?-1:1)*(q?(1024+f)*2**(q-25):f*2**-24);
                        }
                    }
                }
            }finally{buffer.destroy();}
        }
        check(!d.error&&!errors.length,d.error?.message||errors[0]);
        check(pixels.every(Number.isFinite),"Nonfinite target "+slot);
        function mean(left=0,top=0,rw=w,rh=h){
            const rgb=[0,0,0];
            for(let j=top;j<top+rh;j++)for(let i=left;i<left+rw;i++){
                const k=4*((gl&&!byte?h-1-j:j)*w+i);
                for(let c=0;c<3;c++)rgb[c]+=byte?
                    (pixels[k+c]/255)**2*Math.min(255,2**((pixels[k+3]-160)/8)):pixels[k+c];
            }
            return rgb.map(v=>v/(rw*rh));
        }
        return mean;
    }
    const result={device:d.name};
    const gloss=e.modules.includes("reflections");
    async function roomSample(){
        const first=frame();
        frame();frame();
        const final=frame();
        check(!final.relit&&final.history&&first.updates===final.updates,"Unstable light or history");
        const mean=await read(19,0,0,width,height);
        const rgb=mean();
        const mirror=mean(152,70,16,15);
        const channels=[mean(60,56,24,40)[0],mean(235,56,24,40)[2],
            mean(129,65,10,25)[0],mean(181,65,10,25)[2]];
        return {channels,rgb,mirror,history:first.history};
    }
    async function panel(){
        // Address the white disk behind the shutter using the capture's
        // physical coordinates. It lies beyond the eye's field of view.
        const header=new DataView(cards.buffer,cards.byteOffset,64);
        const nx=header.getUint32(8,true),nz=header.getUint32(16,true);
        const pitch=header.getFloat32(36,true);
        const xyz=[0,1.625,3.34].map((p,k)=>Math.floor((p-header.getFloat32(24+4*k,true))/pitch));
        const index=64+4*(xyz[0]+nx*(xyz[2]+nz*xyz[1]));
        const id=cards[index]+256*cards[index+1]+65536*cards[index+2]-1;
        check(id>=0,"Missing disk surface");
        const mean=await read(54,2*(id%512),2*Math.floor(id/512),2,2);
        return mean()[0];
    }
    try{
        e.loadLevel(level);
        e.setRenderScale?.(100);
        e.setRadiance(false);
        e.quality=2;e.resolution=1;e.taa=false;
        const door=e.createActor(0,[9,1.8,2.46]);
        door[0]=42002;
        door.splice(9,10,8.4,3.8,.18,0,0,0,1,0,0,-1);
        door[27]=.05;
        e.addActor(door);
        e.updateActors();
        const ids=[door[0]];
        rejected(ids);
        e.setSurfaceCache(cards);
        const textures=d.textures.slice(49,54);
        e.setSurfaceOccluders(ids);
        function commit(actor){
            e.buffer().set(actor);
            check(e.api.set_actor(e.actors.indexOf(actor)),"Invalid actor pose");
        }
        async function slide(x){door[3]=x;commit(door);return roomSample();}
        const lit=await roomSample();
        const half=await slide(4.2);
        const blocked=await slide(0);
        const opened=await slide(9);
        result.frames=[lit,half,blocked,opened];
        check(lit.channels[0]>.025&&lit.channels[1]>.025,"No indirect transport");
        check(half.channels[0]>half.channels[1]*2,"Partial slide failed to favor amber");
        if(gloss){
            check(lit.channels[2]>.5&&lit.channels[3]>.5,"Missing reflected emitters");
            check(half.channels[2]>.5&&half.channels[3]<.02,"Wrong emitter blocked in mirror");
        }
        check(!half.history&&!blocked.history&&!opened.history,"Reused stale moving history");
        check(Math.max(...blocked.rgb)<.001,"Light leaked through closed shutter");
        check(lit.rgb.every((v,i)=>Math.abs(v-opened.rgb[i])<.15*v),"Reopening left a shadow");
        // Compare with the identical angular sequence after temporal reset.
        e.api.rewind_effects();
        const repeat=await roomSample();
        check(lit.channels.every((v,i)=>Math.abs(v-repeat.channels[i])<.001),"Recovery changed transport");
        check(Math.max(...(await read(11,0,0,width,height))())<1e-4,"Unexpected direct light");

        // A 90° turn exchanges the local width and depth. Rebuild the same
        // shutter with these axes swapped and verify the resulting silhouette.
        door[7]=90;door[9]=.18;door[11]=8.4;
        for(const invalid of [[42001],[0],[60001],[1.5],[NaN],[42002,42002],Array(9).fill(1)])rejected(invalid);
        check(Math.max(...(await slide(0)).rgb)<.001,"Rotated solid leaked");
        door[7]=0;door[9]=8.4;door[11]=.18;
        // A bright green shutter should appear in both forms of transport.
        door.splice(12,6,.05,1,.05,1,0,1);
        commit(door);
        const green=await roomSample();
        result.green=green;
        check(green.rgb[1]>.025&&green.rgb[1]>10*green.rgb[0],"Lost dynamic material");
        if(gloss)check(green.mirror[1]>.35&&green.mirror[0]<.02,"Wrong reflected material");
        e.configureSurfaceCache({emission:0});
        check(Math.max(...(await roomSample()).rgb)<.001,"Emission control ignored");
        door.splice(12,6,0,0,0,1,0,0);commit(door);

        // Relighting must affect the disk itself, even before a probe is
        // traced. Move a point light in front of the shutter to test casts.
        const lamp=e.actors.find(a=>a[0]===42001);
        lamp.splice(3,3,0,1.62,2.1);lamp[17]=10;lamp[27]=1.55;commit(lamp);
        e.configureSurfaceCache({emission:0,view:4});
        frame();
        const shade=await panel();
        door[2]=4;commit(door);
        check(frame().relit,"Removing a caster did not invalidate its shadow");
        const unshadowed=await panel();
        door[2]=0;commit(door);frame();
        const again=await panel();
        door[3]=9;commit(door);
        check(frame().relit,"Moving a caster did not invalidate its old shadow");
        const restored=await panel();
        result.shadows=[shade,unshadowed,again,restored];
        check(shade<.005&&again<.005&&unshadowed>.1&&restored===unshadowed,"Wrong card shadows");
        door[3]=0;commit(door);frame();
        e.setSurfaceOccluders(null);
        check(frame().relit&&(await panel())===unshadowed,"Clear left a ghost shadow");
        e.setSurfaceOccluders(ids);
        e.quality=0;frame();e.quality=2;frame();
        check((await panel())===shade,"Disabled frame lost a pending edit");
        check(textures.every((t,i)=>d.textures[49+i]===t),"Static atlas was reallocated");
        check(e.lightingStats().radiance.updates===0,"Fallback active");
        e.setSurfaceCache(null);
        rejected(ids);
        e.setSurfaceCache(cards);
        e.configureSurfaceCache({emission:0,view:4});
        frame();
        check((await panel())===unshadowed,"A replacement capture inherited the shutter");
        return result;
    }finally{e.dispose();}
}

try{
    const cwd=fileURLToPath(new URL("../",import.meta.url));
    const run=(cmd,...args)=>execFileSync(cmd,args,{cwd,stdio:"inherit"});
    if(!folder){
        run("cargo","run","--release","--features","levels","--example","card_room","--",room);
        run("cargo","run","--release","--features","radiance,surfaces,levels","--example","surface_cards",
            "--",join(room,"open.scw"),"-",join(room,"open.bin"),"--center","0","1.875",".875",
            "--dims","144","80","104","--pitch",".0625");
    }
    if(!supplied)run(PYTHON||"python3","build.py","--modules","webgpu,levels,card_occluders,reflections",
        "--compact","--sdk-only","--sdk",sdk);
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
                if(name==="/sdk.mjs")return r.fulfill({contentType:"text/javascript",path:sdk});
                if(name==="/open.scw"||name==="/open.bin")return r.fulfill({path:join(room,name.slice(1))});
                return r.fulfill({contentType:"text/html",body:"<html/>"});
            });
            await page.goto("http://127.0.0.1/");
            console.log(JSON.stringify(await page.evaluate(verify,{backend,hardware})));
        }finally{await browser.close();}
    }
}finally{rmSync(scratch,{recursive:true,force:true});}
