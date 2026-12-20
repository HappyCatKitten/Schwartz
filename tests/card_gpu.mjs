// Real WebGPU checks for the Lightwell fixture. See docs/card_gpu.md.
// The SDK needs surface_cache and webgpu. Reflections are tested if present.
import {actors} from "../web/actors.mjs";

function check(ok, message) {
    if (!ok) throw new Error(message);
}

// Browsers without Float16Array still expose RGBA16F render targets.
function half(bits) {
    const sign = bits & 32768 ? -1 : 1;
    const power = bits >> 10 & 31, fraction = bits & 1023;
    if (power === 31) return NaN;
    return sign * (power ? (1024 + fraction) * 2 ** (power - 25) : fraction * 2 ** -24);
}

// Keep the test independent of the canvas swapchain and film grade. All
// transfers and mapAsync calls in this file are confined to explicit tests.
async function surfacePixels(device, slot, x=0, y=0, w, h) {
    const {gpu} = device, texture = device.textures[slot].tex;
    const byte = slot === 54;
    check(texture.format === (byte ? "rgba8unorm" : "rgba16float"), "Wrong target format at " + slot);
    w ??= texture.width;
    h ??= texture.height;
    const stride = Math.ceil(w * (byte ? 4 : 8) / 256) * 256;
    const buffer = gpu.createBuffer({size:stride * h, usage:GPUBufferUsage.COPY_DST | GPUBufferUsage.MAP_READ});
    try {
        const encoder = gpu.createCommandEncoder();
        encoder.copyTextureToBuffer({texture,origin:[x,y]}, {buffer,bytesPerRow:stride}, [w,h]);
        gpu.queue.submit([encoder.finish()]);
        await buffer.mapAsync(GPUMapMode.READ);
        check(!device.error, String(device.error));
        const raw = buffer.getMappedRange(), pixels = new Float32Array(w*h*4);
        const fp16 = typeof Float16Array !== "undefined";
        for (let row=0; row<h; row++) {
            const out = pixels.subarray(row*w*4,(row+1)*w*4);
            if (byte) {
                const input = new Uint8Array(raw,row*stride,w*4);
                for (let i=0; i<input.length; i+=4) {
                    const scale = Math.min(255, 2 ** ((input[i+3]-160)/8));
                    for(let k=0;k<3;k++) out[i+k] = (input[i+k]/255)**2*scale;
                    out[i+3] = input[i+3]/255;
                }
            } else if (fp16) out.set(new Float16Array(raw,row*stride,w*4));
            else {
                const input = new Uint16Array(raw,row*stride,w*4);
                for (let i=0; i<input.length; i++) out[i] = half(input[i]);
            }
        }
        let max = 0;
        for (let i=0; i<pixels.length; i+=4) {
            max = Math.max(max, Math.abs(pixels[i]), Math.abs(pixels[i+1]), Math.abs(pixels[i+2]));
            check(Number.isFinite(pixels[i+3]), "Nonfinite target alpha.");
        }
        check(Number.isFinite(max), "Nonfinite light in target " + slot);
        function mean(left=0,top=0,width=w,height=h) {
            check(left+width <= w && top+height <= h,"Pixel region outside target " + slot);
            const rgb = [0,0,0];
            for (let j=top; j<top+height; j++) for (let i=left; i<left+width; i++)
                for (let c=0; c<3; c++) rgb[c] += pixels[(j*w+i)*4+c];
            return rgb.map(v => v/(width*height));
        }
        return {max, mean, pixels};
    } finally {
        buffer.destroy();
    }
}

// Read the centre of a known plane in the physical capture, independent
// of the renderer's card addressing and the current eye position.
async function cardSample(device, bytes, point) {
    const header = new DataView(bytes.buffer,bytes.byteOffset,64);
    const [nx,,nz] = [8,12,16].map(k=>header.getUint32(k,true));
    const pitch = header.getFloat32(36,true);
    const [x,y,z] = point.map((p,k)=>Math.floor((p-header.getFloat32(24+4*k,true))/pitch));
    const i = 64 + 4*(x+nx*(z+nz*y));
    const index = bytes[i] + 256*bytes[i+1] + 65536*bytes[i+2] - 1;
    check(index >= 0 && bytes[i+3] === 0, "Missing test surface at " + point);
    const cell = await surfacePixels(device,54,2*(index%512),2*Math.floor(index/512),2,2);
    return cell.mean();
}

export async function verifyCardGpu(sdk, {open,closed}, {signal,progress,geometry}={}) {
    const width = 640, height = 360;
    const canvas = Object.assign(document.createElement("canvas"),{width,height});
    const engine = await sdk.createEngine(canvas,0,{backend:"webgpu"});
    const device = engine.device, scene = actors(engine);
    const frames = {}, diagnostics = {};
    const reflections = engine.modules.includes("reflections");
    const stats = () => engine.lightingStats().surfaceCache;
    function draw(count=1) {
        signal?.throwIfAborted();
        for (let i=0; i<count; i++) engine.draw(0);
        return stats();
    }
    function install(room) {
        engine.loadLevel(room.level);
        engine.setRadiance(false);
        engine.setRenderScale?.(100);
        engine.setSurfaceCache(room.cards);
        room.setup?.(engine);
        const meta = stats();
        check(meta.cells.join(",")==="144,80,104" && meta.pitch===0.0625 &&
              meta.staticBytes===room.cards.length-64 && meta.cards > 100000 && meta.updates===0,
              "Incorrect capture metadata.");
    }
    async function sample(name, settings={}, count=5) {
        progress?.(name);
        engine.configureSurfaceCache(settings);
        const first = draw(), stable = draw(count-1);
        check(engine.lightingStats().radiance.updates===0, "CPU radiance fallback active.");
        check(stable.updates===first.updates && !stable.relit, "A stationary frame relit the cards.");
        const direct = (await surfacePixels(device,11)).max;
        check(direct < 1e-4, name + " received direct light.");
        const {max,mean} = await surfacePixels(device,19);
        return frames[name] = {
            direct,max,relit:first.relit,stats:stable,
            left:mean(121,113,48,80),right:mean(471,113,48,80),
            mirror:mean(305,139,30,30),amber:mean(258,129,20,50),cyan:mean(362,129,20,50)
        };
    }

    // Pollute both ping-pong targets in the dark room. An invalid previous
    // depth must contribute zero. A matching depth should survive clipping.
    async function seededHistory(depth) {
        const encoder = device.gpu.createCommandEncoder();
        for (const id of [56,57]) {
            const view = device.textures[id].view;
            const clearValue = [1,0,0,Math.log2(1+depth)/12];
            encoder.beginRenderPass({colorAttachments:[{view,clearValue,loadOp:"clear",storeOp:"store"}]}).end();
        }
        device.gpu.queue.submit([encoder.finish()]);
        check(draw().history,"The test camera unexpectedly discarded all history.");
        return (await surfacePixels(device,19)).max;
    }

    async function shutterShadow(room) {
        install(room);
        engine.configureSurfaceCache({emission:0,view:4});
        // The lamp lies between the camera and shutter. Look directly at
        // the cached exitance of the white disk on the far side.
        scene.set(42001,{position:[0,1.62,2.1],range:1.55,material:{glow:10}});
        draw();
        return cardSample(device,room.cards,[0,1.625,3.34]);
    }

    try {
        check(engine.backend==="webgpu" && !engine.fallbackReason,"Expected the WebGPU backend.");
        engine.quality = 2;
        engine.taa = false;
        engine.loadLevel(open.level);
        engine.setRenderScale?.(100);
        engine.setRadiance(false);
        await sample("disabled",{},2);
        install(open);
        const lit = await sample("open");
        check(lit.relit && lit.stats.history && lit.stats.probeWidth===64 && lit.stats.probeHeight===36 &&
              lit.stats.reflections===reflections,"Missing initial relight, history or gloss.");
        check(lit.left[0]>.04 && lit.left[0]>1.25*lit.left[2] &&
              lit.right[2]>.04 && lit.right[2]>1.25*lit.right[0],"Missing off-camera diffuse lighting.");
        if (reflections) check(lit.amber[0]>.7 && lit.cyan[2]>.7,"Missing off-camera emitter reflections.");

        // Every filtered sample carries this frame's linear eye depth.
        // On the fifth frame slot 56 contains the new filtered samples.
        const raw = await surfacePixels(device,55), filtered = await surfacePixels(device,56);
        check(raw.max > 0 && filtered.max > 0, "Empty screen probes.");
        for (let i=3; i<raw.pixels.length; i+=4)
            check(raw.pixels[i]===filtered.pixels[i],"History changed the primary depth.");
        const depthAt = row=>2**(12*raw.pixels[(row*64+32)*4+3])-1;
        diagnostics.depth = [depthAt(0),depthAt(18),depthAt(34)];
        check(depthAt(0)<3 && Math.abs(depthAt(18)-3.58)<.05 && depthAt(34)>3.7,
              "Incorrect probe orientation or clip depth.");

        // Inspect the cached panel far outside the lamp's affected bounds.
        // Clearing the attachment on a partial update erases this light.
        const panel = [-2.125,1.625,3.295];
        const untouched = await cardSample(device,open.cards,panel);
        scene.set(42001,{material:{glow:0}});
        check(draw().updates===2,"Lamp edit failed to relight the cache.");
        const retained = await cardSample(device,open.cards,panel);
        check(untouched[0]>1 && retained.every((v,i)=>v===untouched[i]),"Unrelated cards were cleared.");
        scene.set(42001,{material:{glow:4.4}});
        draw();

        const diffuse = await sample("diffuse",{specular:0});
        const glossy = await sample("glossy",{diffuse:0},2);
        await sample("zeroMix",{diffuse:0,specular:0},2);
        check(!diffuse.relit && !glossy.relit && diffuse.left[0]>.04 && diffuse.right[2]>.04 &&
              Math.max(...diffuse.mirror)<1e-4,"Diffuse isolation failed.");
        if (reflections) {
            check(glossy.amber[0]>.7 && glossy.cyan[2]>.7 &&
                  Math.max(...glossy.left,...glossy.right)<1e-4,"Specular isolation failed.");
        } else check(glossy.max<1e-4,"Unexpected reflection without the module.");

        scene.batch(draft=>{
            for (const id of draft.ids()) {
                if (id!==42001 && draft.get(id).material.glow>0) draft.set(id,{material:{glow:0}});
            }
            draft.set(42001,{material:{color:[1,.08,.03],glow:7}});
        });
        const red = await sample("red",{emission:0});
        scene.set(42001,{material:{color:[.03,.22,1],glow:7}});
        const blue = await sample("blue",{emission:0});
        check(red.relit && blue.relit && blue.stats.updates===red.stats.updates+1,
              "Expected exactly one relight per lamp edit.");
        for (const region of reflections ? ["left","right","mirror"] : ["left","right"]) {
            const a = red[region], b = blue[region], threshold = region==="mirror" ? .5 : .004;
            check(a[0]>threshold && b[2]>threshold && a[0]>5*a[2] && b[2]>5*b[0],
                  "Missing red-to-blue lamp change on " + region);
        }
        scene.set(42001,{material:{glow:0}});
        await sample("dark",{emission:0},4);
        diagnostics.rejected = await seededHistory(50);
        diagnostics.accepted = await seededHistory(3.9);
        check(diagnostics.rejected<1e-4 && diagnostics.accepted>.002,
              "Probe depth rejection or history contribution failed.");
        engine.reset = true;
        check(!draw().history && (await surfacePixels(device,19)).max<1e-4,"Stale history after reset.");

        install(closed);
        await sample("blocked",{},2);
        install(open);
        const reopened = await sample("reopened");
        check(reopened.left[0]>.04 && (!reflections || reopened.mirror[0]>.5),"Shutter failed to reopen.");

        if (geometry) {
            // Optional .scmesh pages of the same captured hardware. Force
            // GPU selection and material resolve, keeping the capture live.
            for (const [slot,bytes] of geometry) await engine.mountGeometry(slot,bytes);
            engine.setGpuGeometry(true,true);
            engine.setVisibilityBuffer(true);
            engine.setGeometryMode(true,false);
            draw(3);
            const jobs = engine.gpuGeometryStats(), visibility = engine.visibilityBufferStats();
            check(jobs.active && jobs.depthActive && visibility.active && !engine.geometryStats().faults,
                  "GPU geometry, hierarchical Z or visibility resolve was skipped.");
            const image = await surfacePixels(device,19);
            check(image.mean(121,113,48,80)[0]>.04 && (!reflections || image.mean(305,139,30,30)[0]>.5),
                  "Missing diffuse or glossy transport after GPU material resolve.");
            diagnostics.geometry = {calls:jobs.indirectCalls,triangles:jobs.triangleLimit};
        }

        // Invalid reverse metadata must leave the previous capture live.
        const corrupt = open.cards.slice();
        const fieldBytes = Math.ceil(144*80*104/2048) * 2048 * 4;
        corrupt[64+fieldBytes+3] = 3;
        let rejected = false;
        try { engine.setSurfaceCache(corrupt); } catch { rejected = true; }
        check(rejected && stats().cards===lit.stats.cards && draw().updates===1,"Failed cache replacement was destructive.");

        engine.quality = 0;
        const zero = draw();
        check(!zero.history && !zero.probeWidth && !zero.reflections && (await surfacePixels(device,19)).max<1e-4,
              "Quality zero kept using the cache.");
        for (const [quality,step] of [[1,12],[3,8]]) {
            engine.quality = quality;
            const resized = draw();
            check(!resized.history && !resized.relit && resized.probeWidth===Math.ceil(width/step) &&
                  resized.probeHeight===Math.ceil(height/step) && resized.reflections===(quality===3 && reflections),
                  "Incorrect probe grid after a quality change.");
        }
        canvas.width = 626;
        canvas.height = 354;
        check(!draw().history && draw().history && stats().updates===1,"Resize failed to restart history.");
        canvas.width = width;
        canvas.height = height;
        engine.quality = 2;
        for (const view of reflections ? [1,2,3,4] : [1,3,4]) {
            if (view===4) scene.camera({position:[0,1.64,-.67],target:[0,1.62,3.3]});
            engine.configureSurfaceCache({view});
            draw();
            const image = await surfacePixels(device,19);
            diagnostics["view"+view] = image.max;
            check(image.max>.08,"Empty cache diagnostic " + view);
        }
        diagnostics.litDisk = await shutterShadow(open);
        diagnostics.shadowedDisk = await shutterShadow(closed);
        check(diagnostics.litDisk[0]>.08 && diagnostics.shadowedDisk[0]<.001,
              "The shutter failed to shadow the off-camera card.");

        engine.setSurfaceCache(null);
        await sample("removed",{},2);
        for (const key of ["disabled","zeroMix","dark","blocked","removed"])
            check(frames[key].max<1e-4,key+" leaked stale or direct light.");
        check(stats().cards===0 && stats().staticBytes===0,"Capture counters were not cleared.");
        for (let id=49; id<=(reflections ? 58 : 57); id++) {
            const image = device.textures[id].tex;
            check(image.width===1 && image.height===1,"Capture texture retained at slot "+id);
        }
        check(!device.error,String(device.error));
        return {device:device.name,width,height,frames,diagnostics};
    } finally {
        engine.dispose();
        check(device.disposed && !device.textures.length && !device.targets.length && !device.bindings,
              "WebGPU cache resources survived disposal.");
    }
}
