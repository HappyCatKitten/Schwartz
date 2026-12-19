// Browser checks for a real graphics device, not a WebGPU mock. Build Highline
// with gameplay,webgpu,shadows,checkpoint,bloom,occlusion and pass that SDK.
function check(ok,message){if(!ok)throw new Error(message);}
const equal=(a,b)=>a.length===b.length&&a.every((v,i)=>v===b[i]);
function canvas(width=640,height=360) {
    const c=document.createElement("canvas");
    c.width=width;c.height=height;
    return c;
}
async function draw(e,mode=0){
    e.debug=mode;
    e.draw(0);
    return readFrame(e);
}
// Call synchronously after draw() so the swapchain is still current.
export async function readFrame(e){
    const mode=e.debug;
    const {width,height}=e.canvas;
    const bytes=new Uint8Array(width*height*4);
    if(e.backend==="webgpu"){
        // Read the submitted surface directly, before presentation. Padding
        // is intentional here so we can exercise non-aligned resize widths.
        const {gpu,context}=e.device;
        const texture=context.getCurrentTexture();
        const stride=Math.ceil(width*4/256)*256;
        const buffer=gpu.createBuffer({size:stride*height,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
        try{
            const encoder=gpu.createCommandEncoder();
            encoder.copyTextureToBuffer({texture},{buffer,bytesPerRow:stride},[width,height]);
            gpu.queue.submit([encoder.finish()]);
            await buffer.mapAsync(GPUMapMode.READ);
            const view=new Uint8Array(buffer.getMappedRange());
            for(let y=0;y<height;y++)bytes.set(view.subarray(y*stride,y*stride+width*4),y*width*4);
            if(texture.format.startsWith("bgra")){
                for(let i=0;i<bytes.length;i+=4){
                    const b=bytes[i];bytes[i]=bytes[i+2];bytes[i+2]=b;
                }
            }
        }finally{buffer.destroy();}
    }else{
        const gl=e.device.gl;
        const raw=new Uint8Array(bytes.length);
        gl.readPixels(0,0,width,height,gl.RGBA,gl.UNSIGNED_BYTE,raw);
        for(let y=0;y<height;y++)
            bytes.set(raw.subarray(y*width*4,(y+1)*width*4),(height-y-1)*width*4);
    }
    let lo=255,hi=0;
    for(let i=0;i<bytes.length;i+=4){
        hi=Math.max(hi,bytes[i],bytes[i+1],bytes[i+2]);
        lo=Math.min(lo,bytes[i],bytes[i+1],bytes[i+2]);
    }
    check(hi-lo>10,"Empty "+e.backend+" image for view "+mode);
    return bytes;
}
function compare(a,b){
    check(a.length===b.length,"Different image sizes.");
    let sum=0,large=0,maximum=0;
    for(let i=0;i<a.length;i+=4){
        let diff=0;
        for(let j=0;j<3;j++){
            const d=Math.abs(a[i+j]-b[i+j]);
            diff=Math.max(diff,d);sum+=d;
        }
        maximum=Math.max(maximum,diff);
        if(diff>16)large++;
    }
    return {mean:sum*4/(a.length*3),large:large*4/a.length,maximum};
}
export async function testRendering(sdk){
    const gpu=await sdk.createEngine(canvas(),0,{backend:"webgpu"});
    let gl;
    const d=gpu.device;
    try{
        gl=await sdk.createEngine(canvas(),0,{backend:"webgl2"});
        check(gpu.backend==="webgpu"&&gl.backend==="webgl2","Backend selection");
        check(gpu.fallbackReason===null&&gl.fallbackReason===null,"Unexpected fallback");
        check(!gpu.canvas.getContext("webgl2")&&!gl.canvas.getContext("webgpu"),"Wrong canvas type.");
        check(d.gpu&&d.programs.length>0,"No GPU pipelines");
        const scenes={};
        for(const e of [gpu,gl])e.quality=2;
        for(const view of [0,1,2,5,6,7]){
            const a=await draw(gpu,view),b=await draw(gl,view);
            const result=compare(a,b);
            check(d.calls===gpu.stats[0]&&d.triangles===gpu.stats[1],"Draw count mismatch");
            check(result.mean<(view===0?5:1.75)&&result.large<(view===0?0.12:0.03),
                "View "+view+" diverged "+JSON.stringify(result));
            scenes[view]=result;
        }
        for(const e of [gl,gpu]){
            e.debug=0;e.play(1);
            e.canvas.width=517;e.canvas.height=301;
        }
        let frames=0;
        for(let i=0;i<72;i++){
            for(const e of [gl,gpu]){
                if(i%18===0)e.quality=(i/18)%4;
                e.resolution=i<24?0.8:1;
                e.input[1]=0.6;
                e.input[0]=i<36?-0.2:0.2;
                e.draw(1/60);
            }
            if(i%12===11){
                check(equal(gl.saveCheckpoint(),gpu.saveCheckpoint()),"Gameplay diverged in frame "+i);
                check(d.calls===gpu.stats[0]&&d.triangles===gpu.stats[1],"Frame counters diverged");
                await d.gpu.queue.onSubmittedWorkDone();
            }
            frames++;
        }
        const moved=compare(await draw(gpu),await draw(gl));
        check(moved.mean<5,"View after resize or movement diverged.");
        const save=gl.saveCheckpoint();
        gpu.draw(1/30);
        gpu.loadCheckpoint(save);
        check(equal(gpu.saveCheckpoint(),save),"Cross-backend checkpoint failed");
        await draw(gpu);
        await d.gpu.queue.onSubmittedWorkDone();
        await new Promise(resolve=>setTimeout(resolve,30));
        check(!d.error,String(d.error));
        check(gl.device.gl.getError()===gl.device.gl.NO_ERROR,"WebGL error");
        return {device:d.name,reference:gl.device.name,views:scenes,moved,frames,
            checkpointBytes:save.length,draws:d.calls,triangles:d.triangles};
    }finally{
        gl?.dispose();gpu.dispose();gpu.dispose();
        check(!gpu.resources().meshes&&!gpu.resources().targets&&!gpu.resources().programs,
            "GPU objects survived disposal");
    }
}

// Call on a system where automatic selection should take the WebGL 2 path,
// or provide a build with a module that requires WebGL 2.
export async function testFallback(sdk){
    const e=await sdk.createEngine(canvas());
    try {
        check(e.backend==="webgl2"&&e.fallbackReason,"Missing fallback diagnostic.");
        await draw(e);
        check(e.device.gl.getError()===e.device.gl.NO_ERROR,"Failed fallback draw");
        return {backend:e.backend,reason:e.fallbackReason,draws:e.stats[0]};
    } finally {e.dispose();}
}
// Compare selection, instance submission and final RGBA pixels on an
// embedded and HTTP version of the same static virtual-geometry scene.
export async function testPages(offline,streamed,width=640,height=360){
    async function run(sdk){
        const e=await sdk.createEngine(canvas(width,height),0,{backend:"webgpu"});
        try{
            const start=performance.now(),d=e.device;
            let stable=0;
            e.setGeometryBudget({uploads:8});
            while(stable<3){
                check(performance.now()-start<45000,"Geometry did not settle");
                e.draw(0);
                const info=e.geometryStats();
                check(!info.faults&&!info.lastError,"Geometry upload failed");
                check(info.resident<=info.budget.pages&&info.gpuBytes<=info.budget.bytes,"Cache limit");
                stable=info.pending||info.requested||info.fallbacks?0:stable+1;
                await new Promise(resolve=>requestAnimationFrame(resolve));
            }
            e.api.rewind_effects();
            const rgba=await draw(e),info=e.geometryStats();
            check(info.instances>0&&info.resident>info.models&&info.triangles>0,"No detail visible");
            const jobs=e.jobStats();
            check(jobs.workerReads+jobs.fallbackReads>0&&!jobs.failed,"Page workers did not load data");
            e.setGeometryBudget({pages:info.models});
            e.setGeometryMode(true,false,true);
            const coarse=await draw(e);
            check(e.geometryStats().resident===info.models&&!equal(rgba,coarse),"Root fallback failed");
            check(!d.error,String(d.error));
            return {rgba,info,jobs};
        } finally {e.dispose();}
    }
    const a=await run(offline),b=await run(streamed);
    for(const field of ["instances","triangles","calls","pages","sourceTriangles"])
        check(a.info[field]===b.info[field],"Different "+field);
    check(equal(a.rgba,b.rgba),"Different streamed RGBA output");
    return {pixels:width*height,offline:a.info,streamed:b.info,workers:b.jobs};
}
