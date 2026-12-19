// Browser regression for tools/texture_fixture.rs. Pass the compact SDK and
// its --stream counterpart, both built with webgpu and --texture panel.sctex.
const PAGE=132*132*4,W=640,H=360;
const check=(ok,message)=>{if(!ok)throw new Error(message);};
const pause=()=>new Promise(resolve=>setTimeout(resolve,2));
const same=(a,b)=>a.length===b.length&&a.every((v,i)=>v===b[i]);

// Copy display pixels in the same task as draw(), before presentation.
// Width 640 gives a 256-byte-aligned WebGPU row pitch.
async function image(e){
    const {gpu,context,gl}=e.device;
    const rgba=new Uint8Array(W*H*4);
    if(gl){
        const src=new Uint8Array(rgba.length);
        gl.readPixels(0,0,W,H,gl.RGBA,gl.UNSIGNED_BYTE,src);
        check(!gl.getError(),"WebGL readback failed.");
        for(let y=0;y<H;y++)rgba.set(src.subarray(y*W*4,(y+1)*W*4),(H-y-1)*W*4);
        return rgba;
    }
    const texture=context.getCurrentTexture();
    const buffer=gpu.createBuffer({size:rgba.length,usage:GPUBufferUsage.MAP_READ|GPUBufferUsage.COPY_DST});
    try{
        const commands=gpu.createCommandEncoder();
        commands.copyTextureToBuffer({texture},{buffer,bytesPerRow:W*4},[W,H]);
        gpu.queue.submit([commands.finish()]);
        await buffer.mapAsync(GPUMapMode.READ);
        rgba.set(new Uint8Array(buffer.getMappedRange()));
        if(texture.format.startsWith("bgra")){
            for(let i=0;i<rgba.length;i+=4){
                const r=rgba[i];rgba[i]=rgba[i+2];rgba[i+2]=r;
            }
        }
        return rgba;
    }finally{buffer.destroy();}
}

function draw(e){
    e.draw(0);
    const s=e.textureStats(),b=s.budget;
    check(s.mounted&&s.resident>=1&&s.resident<=b.slots&&s.bytes===PAGE*s.resident,
        "Invalid residency or missing root.");
    check(s.uploads<=b.uploads&&s.requested<=b.uploads&&s.requested*PAGE<=b.transferBytes&&
        s.pending+s.ready<=b.pending,"Transfer budget exceeded.");
    check(!s.lastError&&!s.totalFaults,s.lastError||"Unexpected tile failure.");
    return s;
}

async function settle(e){
    const deadline=performance.now()+20000;
    for(;;){
        const s=draw(e);
        if(!s.pending&&!s.ready&&!s.fallbacks)return s;
        check(performance.now()<deadline,"Texture detail did not settle.");
        await pause();
    }
}

function delta(a,b){
    let sum=0,large=0,peak=0;
    for(let i=0;i<a.length;i+=4){
        let diff=0;
        for(let j=0;j<3;j++){
            const d=Math.abs(a[i+j]-b[i+j]);
            sum+=d;diff=Math.max(diff,d);
        }
        if(diff>16)large++;
        peak=Math.max(peak,diff);
    }
    return {mean:sum/(W*H*3),large,peak};
}

// The panel faces the camera directly. Evaluate the original finest checker
// independently on both sides of the four-tile junction at UV (0.5, 0.5).
function seamCheck(pixels){
    const scale=1024*(2*.72*Math.tan(27*Math.PI/180))/(4*H);
    const color=(x,y)=>(Math.floor(x/4)+Math.floor(y/4))%2===0 ? 235 : 12;
    const mix=(a,b,t)=>a+(b-a)*t;
    let peak=0;
    for(let y=H/2-8;y<H/2+8;y++)for(let x=W/2-8;x<W/2+8;x++){
        const s=511.5+(x+.5-W/2)*scale,t=511.5-(y+.5-H/2)*scale;
        const u=Math.floor(s),v=Math.floor(t);
        const row=j=>mix(color(u,j),color(u+1,j),s-u);
        const expected=mix(row(v),row(v+1),t-v);
        // The base-color debug view passes through the display transfer.
        // Allow for its sRGB approximation and 8-bit filter quantization.
        peak=Math.max(peak,Math.abs(pixels[4*(y*W+x)]-expected));
    }
    check(peak<10,"Incorrect bilinear result across a four-tile junction: "+peak);
    return peak;
}

async function panel(sdk,backend,packed=false){
    const c=document.createElement("canvas");
    c.width=W;c.height=H;
    const e=await sdk.createEngine(c,0,{backend}),d=e.device,errors=[];
    d.gpu?.addEventListener("uncapturederror",event=>errors.push(event.error.message));
    try{
        check(e.backend===backend,"Wrong rendering backend.");
        e.taa=false;e.setRenderScale?.(100);e.debug=1;
        const first=e.textureStats();
        check(first.reads===2&&first.resident===1&&first.received===70100&&first.image.bytes===5924564,
            "Expected the diagnostic panel's directory and pinned overview only.");
        const frames={},report={device:d.name,start:first.received};
        const capture=async name=>{frames[name]=await image(e);};
        e.setTextureBudget({slots:1});
        const root=draw(e);
        check(root.fallbacks&&root.limited&&!root.pending&&root.received===first.received,
            "Single-slot budget fetched extra detail.");
        await capture("root");
        e.setTextureBudget({slots:96,uploads:2,pending:4,transferBytes:2*PAGE});
        const loading=draw(e);
        check(loading.requested===2&&loading.pending===2&&loading.fallbacks,"Missing demand.");
        check(same(frames.root,await image(e)),"Unresolved pages lost the overview.");
        const ready=await settle(e);
        check(ready.resident===17&&ready.totalRequests===16&&ready.received===first.received+16*PAGE&&
            ready.totalRead===ready.received,"Unexpected settled tile selection.");
        report.opening={reads:ready.reads,bytes:ready.received,resident:ready.resident};
        await capture("detail");
        report.detailChange=delta(frames.root,frames.detail);
        check(report.detailChange.large>50000,"The panel failed to resolve.");
        for(let i=0;i<5;i++)draw(e);
        check(e.textureStats().received===ready.received,"A stationary camera refetched tiles.");
        // Q2 includes the WebGPU spatial edge filter in the lit image.
        // Q0 provides a control with that extra filter switched off.
        e.debug=0;draw(e);await capture("lit");
        e.quality=0;draw(e);await capture("unfiltered");
        e.quality=2;e.debug=1;
        e.setTextureBudget({slots:1});draw(e);
        check(same(frames.root,await image(e)),"Root pixels changed after atlas shrink.");
        check(e.textureStats().totalEvictions===16,"Atlas shrink left stale pages.");

        e.setTextureBudget({slots:10});
        let evictions=0;
        for(const [name,x] of [["left",-1.24],["center",0],["right",1.24],["return",-1.24]]){
            e.camera=[x,2,.77,0,0,54];
            const q=await settle(e);
            check(q.resident<=10&&!q.limited,"Close-up exceeded the ten-slot limit.");
            evictions=q.totalEvictions-16;
            await capture(name);
        }
        check(evictions>0&&same(frames.left,frames.return),"Returning after eviction changed the panel.");
        report.panEvictions=evictions;
        report.seamPeak=seamCheck(frames.center);
        report.totalRead=e.textureStats().totalRead;
        await e.mountTexture(null);
        e.draw(0);
        check(!e.textureStats().mounted,"Unmount left live pages.");
        await capture("empty");
        check(frames.empty[(H/2*W+W/2)*4]>250,"Unloaded material retained texture data.");
        if(packed)report.packing=await verifyPacking(e);
        check(!d.error&&!errors.length,d.error?.message||errors.join("\n"));
        return {frames,report};
    }finally{e.dispose();}
}

export async function verifyTextureStreamGpu(embedded,streamed){
    const gl=await panel(embedded,"webgl2");
    const gpu=await panel(embedded,"webgpu",true);
    const http=await panel(streamed,"webgpu");
    const comparisons={};
    for(const [name,pixels] of Object.entries(gpu.frames)){
        check(same(pixels,http.frames[name]),"Embedded and HTTP pixels differ in "+name);
        const diff=delta(pixels,gl.frames[name]);
        const close=name==="lit" ? diff.mean<8 : diff.mean<1&&diff.large<W*H*.001;
        check(close,"WebGL/WebGPU mismatch in "+name+" "+JSON.stringify(diff));
        comparisons[name]=diff;
    }
    return {webgl2:gl.report,webgpu:gpu.report,streamed:http.report,comparisons};
}

// A small, deterministic range reader for a 4096 x 2048 linear, clamped
// image. Each of the 683 valid pages has a solid diagnostic colour. Reuse
// thirteen payloads so the test never needs a second 47 MB file on disk.
function packedSource(){
    const pages=683,prefix=64+4*pages,size=prefix+PAGE*pages;
    const directory=new Uint8Array(prefix),view=new DataView(directory.buffer);
    const put=(offset,n)=>view.setUint32(offset,n,true);
    function crc(data){
        let s=-1;
        for(const v of data){
            s^=v;
            for(let i=0;i<8;i++)s=(s>>>1)^(-(s&1)&0xedb88320);
        }
        return ~s;
    }
    directory.set([83,67,84,73,76,69,0,1]);
    [prefix,size,4096,2048,5,0,pages,128,2,PAGE].forEach((value,i)=>put(8+4*i,value));
    const palette=Array.from({length:13},(_,i)=>{
        const bytes=new Uint8Array(PAGE);
        const color=[12+i*17,237-i*15,72+i*11,255];
        for(let j=0;j<PAGE;j+=4)bytes.set(color,j);
        const display=color.map(v=>255*Math.pow(v/255,1/2.2));
        return {bytes,display,crc:crc(bytes)};
    });
    const tile=id=>palette[id%palette.length];
    for(let i=0;i<pages;i++)put(64+4*i,tile(i).crc);
    put(48,crc([...directory.subarray(0,48),...directory.subarray(52)]));
    function read(start,n){
        const result=new Uint8Array(n);
        if(start<prefix)result.set(directory.subarray(start,start+n));
        for(let p=Math.max(start,prefix);p<start+n;p+=PAGE){
            check((p-prefix)%PAGE===0&&p+PAGE<=start+n,"Unaligned texture request.");
            result.set(tile((p-prefix)/PAGE).bytes,p-start);
        }
        return result;
    }
    return {read,size,tile};
}

async function verifyPacking(e){
    const source=packedSource();
    const waiting=[];
    const delayed={size:source.size,read(start,n,signal){
        if(start<=64)return source.read(start,n);
        return new Promise(resolve=>waiting.push({signal,release:()=>resolve(source.read(start,n))}));
    }};
    const options={slots:513,uploads:32,pending:32,transferBytes:32*PAGE};
    e.camera=[0,2,.66,0,0,54];
    const old=await e.mountTexture(delayed,options);
    check(draw(e).pending&&waiting.length,"Missing delayed requests.");
    e.setTextureBudget({slots:1});
    check(waiting.every(r=>r.signal.aborted),"Budget shrink left old reads in flight.");
    const fresh=await e.mountTexture(source,options);
    for(const job of waiting)job.release();
    await pause();
    const state=e.textureStats();
    check(fresh.generation!==old.generation&&state.generation===fresh.generation&&
        state.resident===1&&!state.ready&&!state.totalFaults,"A late page modified its replacement.");

    function shape(width,height,layers){
        const t=e.device.textures[29].tex;
        check(t.width===width&&t.height===height&&t.depthOrArrayLayers===layers,"Bad layer packing.");
    }
    // Visit 32 columns and 12 rows of fine tiles without evicting any.
    // Once slot 256 is reached, truncating the table address to one byte
    // produces the wrong colour. Check the centre of every visible tile.
    const pitch=2*.61*Math.tan(27*Math.PI/180)/H;
    let last,peak=0;
    const seen=new Set();
    for(const row of [1,4,7,10])for(const column of [4,12,20,27]){
        e.camera=[(column+.5)*.125-2,(row+.5)*.25,.66,0,0,54];
        await settle(e);
        shape(264,264,129);
        last=await image(e);
        for(let j=-1;j<=1;j++)for(let i=-4;i<=4;i++){
            const id=171+(row+j)*32+column+i;
            const x=Math.floor(W/2+i*.125/pitch),y=Math.floor(H/2-j*.25/pitch);
            const expected=source.tile(id).display;
            for(let k=0;k<3;k++)peak=Math.max(peak,Math.abs(last[(y*W+x)*4+k]-expected[k]));
            seen.add(id);
        }
    }
    const ready=e.textureStats();
    check(seen.size===384&&ready.resident===385&&!ready.totalEvictions,"Missing packed pages.");
    check(peak<4,"Incorrect packed tile index or linear transfer: "+peak);
    for(const slots of [257,64]){
        e.setTextureBudget({slots});
        await settle(e);
        if(slots===257)shape(264,132,129);
        else shape(132,132,64);
        check(same(last,await image(e)),"Atlas repacking changed the resolved image.");
    }
    e.setTextureBudget({slots:1});
    const limited=draw(e);
    shape(132,132,1);
    check(limited.resident===1&&limited.fallbacks&&!limited.pending,"Missing pinned fallback.");
    return {centres:seen.size,resident:ready.resident,peak,canceledGroups:waiting.length};
}
