// Browser-side capture helpers. Each function is self-contained for page.evaluate.
// The showcase's ?capture path owns no animation timer. The caller advances it.
export function compareShot(options) {
    const {name, width, height, time, warm, batches, checkpoint, method, png} = options;
    const f = window.film, e = f.e, {gl} = e.device;
    const check = (v, msg) => {if (!v) throw Error(name + ": " + msg)};
    const sync = new Uint8Array(4);
    const barrier = () => {
        gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, sync);
        check(!gl.isContextLost() && gl.getError() === gl.NO_ERROR, "GPU readback failed.");
    };
    function quantile(bin, n) {
        let v = 0;
        for (const k of bin) {
            if ((n -= k) <= 0) return v;
            ++v;
        }
        return 255;
    }
    const n = width * height;
    function stats(a) {
        const bins = new Uint32Array(256), rgb = [0,0,0];
        let clipped = 0;
        for (let i=0; i<a.length; i+=4) {
            const r = a[i], g = a[i+1], b = a[i+2];
            rgb[0] += r; rgb[1] += g; rgb[2] += b;
            ++bins[(54*r + 183*g + 19*b) >> 8];
            if (Math.max(r,g,b) >= 254) ++clipped;
        }
        const out = {mean:rgb.map(v => v/n), clipped:clipped/n,
            luma:[.01,.5,.99].map(q => quantile(bins, n*q))};
        check(out.luma[2]-out.luma[0]>8, "Unexpectedly flat image.");
        return out;
    }
    function diff(a, b) {
        const bins = new Uint32Array(256);
        let mae = 0, rms = 0, peak = 0, changed = 0;
        for (let i=0; i<a.length; i+=4) {
            const r = Math.abs(b[i]-a[i]), g = Math.abs(b[i+1]-a[i+1]), d = Math.abs(b[i+2]-a[i+2]);
            const hi = Math.max(r,g,d);
            mae += r+g+d; rms += r*r+g*g+d*d;
            peak = Math.max(peak,hi);
            if (hi>=3) ++changed;
            ++bins[hi];
        }
        return {meanAbs:mae/(3*n), rms:Math.sqrt(rms/(3*n)), max:peak, changed3:changed/n,
            p95Peak:quantile(bins,n*.95), p99Peak:quantile(bins,n*.99)};
    }
    const q = (a,v) => [...a].sort((a,b)=>a-b)[Math.floor(v*a.length)];
    if (method) check(typeof e[method] === "function", "Missing SDK toggle " + method);
    if (name==="bridge") f.change(1);
    e.canvas.width=width; e.canvas.height=height;
    f.seek(time);
    const at = f.time, pose = e.camera.slice();
    check(f.mode === (name==="tour" ? 0 : 1), "Unexpected camera mode.");
    const captures={}, images={}, raw={}, linear={};
    function hdr() {
        const d=e.device, target=d.targets[11];
        check(d.hdr && target, "Missing HDR lighting target.");
        const data=new Float32Array(4*target.width*target.height);
        const previous=gl.getParameter(gl.READ_FRAMEBUFFER_BINDING);
        try {
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER, target.fbo);
            gl.readPixels(0,0,target.width,target.height,gl.RGBA,gl.FLOAT,data);
            check(gl.getError()===gl.NO_ERROR, "Lighting target read failed.");
        } finally {gl.bindFramebuffer(gl.READ_FRAMEBUFFER,previous)}
        return data;
    }
    function hdrDiff(a,b) {
        let abs=0, peak=0, above=0;
        check(a.length===b.length,"Lighting target changed dimensions.");
        for(let i=0; i<a.length; i+=4) {
            let d=0;
            for(let c=0; c<3; c++){
                const v=Math.abs(a[i+c]-b[i+c]);
                abs+=v;
                d=Math.max(d,v);
            }
            if(d>.001)above++;
            peak=Math.max(peak,d);
        }
        check(Number.isFinite(abs), "Invalid linear light output.");
        return {meanAbs:abs*4/(3*a.length),peak,fractionOver001:4*above/a.length};
    }
    function measure(label, enabled) {
        if (method) e[method](enabled);
        e.reset=true;
        const pre=performance.now();
        for (let i=0; i<warm; i++) f.draw(0);
        const initial=e.lightingStats?.().radiance;
        barrier();
        const warmMs=performance.now()-pre;
        const timings=[], cpu=[];
        for (let j=0; j<batches; j++) {
            const t=performance.now();
            for (let i=0; i<checkpoint; ++i) {
                f.draw(0);
                cpu.push(e.cpuMs);
            }
            barrier();
            timings.push((performance.now()-t)/checkpoint);
        }
        const still = new Uint8Array(4*n);
        gl.readPixels(0,0,width,height,gl.RGBA,gl.UNSIGNED_BYTE,still);
        check(gl.getError() === gl.NO_ERROR, "Canvas readback failed.");
        check(f.time === at && e.camera.every((x,i) => x===pose[i]), "Camera or time changed.");
        const metrics=e.lightingStats?.();
        if (method==="setRadiance") {
            const field = metrics?.radiance;
            check(field && field.updates===initial.updates, "Field failed to settle on a static scene.");
            check(!field.pending && !field.rays && !field.updated, "Unexpected residual probe work.");
            check(enabled ? field.bytes>0 && field.active>0 && field.occupied>0 && field.updates>0 :
                !field.bytes && !field.active && !field.occupied && !field.updates, "Unexpected lighting stats.");
        }
        captures[label] = {stats:stats(still), telemetry:Array.from(e.stats.slice(0,6)), metrics,
            warmMs, drainedMs:timings, medianDrainedMs:q(timings,.5), medianSubmitMs:q(cpu,.5), p95SubmitMs:q(cpu,.95)};
        raw[label]=still;
        if(method==="setRadiance")linear[label]=hdr();
        if (png && label!=="repeat") images[label]=e.canvas.toDataURL("image/png").split(",")[1];
    }
    if (method) {
        measure("off",false); measure("on",true); measure("repeat",false);
        e[method](true);
    } else {
        measure("original",true); measure("repeat",true);
    }
    const noise=diff(raw.off||raw.original,raw.repeat);
    const delta=method ? diff(raw.off,raw.on) : undefined;
    const hdrDelta=linear.on && hdrDiff(linear.off,linear.on);
    const hdrNoise=linear.on && hdrDiff(linear.off,linear.repeat);
    return {name,width,height,time:at,pose,quality:e.quality,device:e.device.name,
        activeActors:e.actors.length,modules:e.modules,captures,noise,delta,hdrDelta,hdrNoise,images};
}

// Isolate a moving light in the actual Lower Sector geometry, never a proxy test room.
// Draws into the lighting FBO, before AO, screen-space bounces, fog, bloom or grading.
// A zero-range setting is clamped by the SDK, so instead the sphere is wholly behind
// the camera. The two disabled cases are negative controls for any direct spill.
export function hiddenLight({baseline, png}) {
    const e=window.film.e, {gl,targets}=e.device;
    const check=(v,msg)=>{if(!v) throw Error("Hidden light: "+msg)};
    const width=640,height=360;
    const eye=[-7,1.55,8.5], pitch=-.11;
    const samples={}, images={};
    e.canvas.width=width; e.canvas.height=height;
    e.camera=[...eye,0,pitch,65];
    e.quality=0; // world reflection trace is gated off below quality 1
    e.taa=false; e.setRenderScale?.(100);
    // src/scene.rs world and actor records.
    const sun=4, ambient=6, fog=7, bloom=15, ao=17, bounce=18, shafts=19, focus=35, aperture=36, mist=37;
    const point=15, flags=2, noShadow=4, color=12, intensity=17, range=27;
    for (const index of [sun,ambient,fog,bloom,ao,shafts,focus,aperture,mist]) e.settings[index]=0;
    e.settings[bounce]=1.55;
    e.updateSettings();
    // Drop all local lamps, retain the building and street receivers. No change
    // to the imported texture or lightmap tables. Append one invisible point.
    e.actors=e.actors.filter(a=>a[1]!==point);
    const source=e.createActor(point,[-7,1.65,12.5]);
    source[flags]=noShadow;
    source[range]=3.65;
    e.addActor(source);
    const step = (slot,x,rgb,power,enabled,visible=false)=>{
        source[3]=x;
        source[5]=visible ? 5 : 12.5;
        source.splice(color,3,...rgb);
        source[intensity]=power;
        const maxDepth=Math.sin(pitch)*(source[4]-eye[1])-Math.cos(pitch)*(source[5]-eye[2])+source[range];
        if(!visible)check(maxDepth<0,"Source radius reaches the front half-space.");
        e.updateActors(); e.reset=true;
        e.setRadiance?.(enabled);
        for(let i=0;i<10;++i)e.draw(0);
        const settled=e.lightingStats().radiance;
        e.draw(0);
        const field=e.lightingStats().radiance;
        check(field.updates===settled.updates && !field.rays && !field.pending && !field.updated,"Transport kept updating at rest.");
        check(enabled?field.active>0&&field.occupied>0:field.bytes===0,"Transport toggle did not apply.");
        const target=targets[11];
        check(e.device.hdr && target && target.width===width && target.height===height,"Expected full-sized HDR lighting.");
        const image=new Float32Array(4*width*height);
        const previous=gl.getParameter(gl.READ_FRAMEBUFFER_BINDING);
        try {
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,target.fbo);
            gl.readPixels(0,0,width,height,gl.RGBA,gl.FLOAT,image);
            check(!gl.isContextLost() && gl.getError()===gl.NO_ERROR,"HDR readback failed.");
        } finally {gl.bindFramebuffer(gl.READ_FRAMEBUFFER,previous)}
        samples[slot]={x,rgb,power,maxDepth,field,image};
        if(png && ["hot","cold","dark"].includes(slot)) images[slot]=e.canvas.toDataURL("image/png").split(",")[1];
    };
    const heat=(a,b)=>{
        const lift=[0,0,0], max=[0,0,0];
        let peak=0, above=0, abs=0, sum=0, centroid=0;
        for(let i=0;i<a.length;i+=4) {
            let d=0;
            for(let c=0;c<3;c++){
                const v=b[i+c]-a[i+c];
                check(Number.isFinite(v),"Non-finite radiance.");
                lift[c]+=v;
                max[c]=Math.max(v,max[c]);
                d=Math.max(d,Math.abs(v));
                abs+=Math.abs(v);
            }
            if(d>.001)above++;
            peak=Math.max(peak,d);
            sum+=d;centroid+=d*((i>>2)%width);
        }
        return {mean:lift.map(v=>v/(width*height)),max,peak,meanAbs:abs/(3*width*height),
            fractionOver001:above/(width*height),x:sum?centroid/sum/width:null};
    };
    const warm=[1,.045,.02], cool=[.015,.16,1];
    step("controlDark",-8.7,warm,0,false);
    step("controlHot",-8.7,warm,240,false);
    step("controlMoved",-5.3,warm,240,false);
    step("controlCold",-5.3,cool,240,false);
    step("controlFront",-7,warm,240,false,true);
    if(!baseline) {
        step("dark",-8.7,warm,0,true);
        step("hot",-8.7,warm,240,true);
        step("moved",-5.3,warm,240,true);
        step("cold",-5.3,cool,240,true);
        step("off",-5.3,cool,0,true);
    }
    const pair=(a,b)=>heat(samples[a].image,samples[b].image);
    const deltas={
        directHot:pair("controlDark","controlHot"), directMoved:pair("controlDark","controlMoved"),
        directCold:pair("controlDark","controlCold"), front:pair("controlDark","controlFront")
    };
    if(!baseline) Object.assign(deltas,{
        hot:pair("dark","hot"), moved:pair("dark","moved"), movement:pair("hot","moved"),
        cold:pair("dark","cold"), restored:pair("dark","off")
    });
    for(const entry of Object.values(samples))delete entry.image;
    return {samples,deltas,images};
}
