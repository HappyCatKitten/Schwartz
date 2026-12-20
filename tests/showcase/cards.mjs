// Inside a live Lower Sector browser frame. Keep the CPU probe solver,
// materials, camera and weather unchanged while toggling the GPU path.
export function checkSurfaceCache({name,width,height,time,cycles,checkpoint,png}) {
    const f=window.film,e=f.e,{gl}=e.device;
    const expect=(ok,why)=>{if(!ok)throw Error(name+" cards: "+why)};
    const stats=()=>e.lightingStats().surfaceCache;
    const toggle=(id,value)=>{
        const input=f.inputs.get(id);
        expect(input,"Missing "+id);
        if(input.type==="checkbox")input.checked=value;else input.value=value;
        input.dispatchEvent(new Event("change"));
    };
    const flag=(on)=>{toggle("gather",on);toggle("gloss",on)};
    const sync=()=>{
        gl.readPixels(0,0,1,1,gl.RGBA,gl.UNSIGNED_BYTE,new Uint8Array(4));
        expect(!gl.getError()&&!gl.isContextLost(),"GPU failed to complete");
    };
    const snapshot=()=>{
        const bytes=new Uint8Array(width*height*4);
        gl.readPixels(0,0,width,height,gl.RGBA,gl.UNSIGNED_BYTE,bytes);
        expect(!gl.getError(),"Readback failed");
        return bytes;
    };
    const compare=(a,b)=>{
        let total=0,above=0,sum=0;
        for(let i=0;i<a.length;i+=4){
            const r=Math.abs(a[i]-b[i]),g=Math.abs(a[i+1]-b[i+1]),v=Math.abs(a[i+2]-b[i+2]);
            total+=r+g+v;
            if(Math.max(r,g,v)>=3)above++;
            sum+=r*r+g*g+v*v;
        }
        const n=width*height;
        return {meanAbs:total/(3*n),rms:Math.sqrt(sum/(3*n)),changed3:above/n};
    };
    const draw=n=>{for(let i=0;i<n;++i)f.draw(0)};
    const results={images:{},before:[],after:[],ms:{},width,height};
    const shots={};
    const capture=id=>{
        shots[id]=snapshot();
        if(png)results.images[id]=e.canvas.toDataURL("image/png").split(",")[1];
    };
    e.canvas.width=width;e.canvas.height=height;
    if(name==="bridge")f.change(1);
    f.seek(time);draw(16);sync();
    const cache=stats(),scene=Array.from(e.camera);
    expect(cache.cards>0 && cache.staticBytes>0,"No card data");
    expect(cache.reflections && cache.history && !cache.relit,"Expected settled diffuse and specular");
    expect(cache.probeWidth===Math.ceil(width/(e.quality===3?8:10)),"Wrong probe grid");
    for(let i=0;i<cycles;i++) {
        for(const on of (i%2?[true,false]:[false,true])) {
            flag(on);draw(16);sync();
            const k=on?"after":"before",before=stats(),start=performance.now();
            draw(checkpoint);sync();
            results[k].push((performance.now()-start)/checkpoint);
            const end=stats();
            expect(end.updates===before.updates && !end.relit,"Static cache refreshed");
            expect(end.reflections===on && !!end.probeWidth===on,"Mix did not toggle");
            expect(scene.every((x,j)=>x===e.camera[j]),"Camera changed");
            if(!i)capture(k);
            else if(i===1)shots[k+"Again"]=snapshot();
        }
    }
    flag(true);
    results.cache=stats();
    results.delta=compare(shots.before,shots.after);
    for(const k of ["before","after"]) {
        const timings=results[k].slice().sort((x,y)=>x-y);
        const mid=Math.floor(timings.length/2);
        results.ms[k]=.5*(timings[mid]+timings[timings.length-mid-1]);
        results[k+"Noise"]=compare(shots[k],shots[k+"Again"]);
    }
    expect(results.delta.meanAbs>Math.max(results.beforeNoise.meanAbs,results.afterNoise.meanAbs),
           "Static image change smaller than repeated capture noise");
    for(const mode of ["coverage","cards","probes","gloss"]){
        toggle("cache-view",mode);draw(16);
        capture(mode);
        expect(shots[mode].some((x,i)=>i%4!==3 && x>40),mode+" has no signal");
    }
    toggle("cache-view","lit");
    const count=stats().updates;
    toggle("lamp","cyan");draw(2);
    expect(stats().updates===count+1,"One light edit must invalidate once");
    toggle("lamp","off");draw(2);
    expect(stats().updates===count+2,"Light removal must invalidate once");
    if(name==="bridge")f.change(-1);
    return results;
}
