// Run from the browser console against two builds of the same SCWORLD.
// The second SDK must have been built with --stream and served over HTTP.
export async function compareGeometry(local, remote, width=1280, height=720){
    async function run(sdk){
        const canvas=document.createElement("canvas");
        canvas.width=width;
        canvas.height=height;
        const engine=await sdk.createEngine(canvas);
        try{
            const info=engine.geometryStats();
            if(!info.models)throw Error("Attach a virtual mesh before comparing.");
            engine.setGeometryBudget({uploads:8});
            const clock=performance.now();
            let stable=0;
            while(stable<3){
                if(performance.now()-clock>45000)throw Error("Timed out waiting for geometry.");
                engine.draw(1/60);
                const s=engine.geometryStats();
                if(s.lastError||s.faults)throw Error(s.lastError||"Geometry fault");
                if(s.resident>s.budget.pages||s.gpuBytes>s.budget.bytes)throw Error("Cache exceeded its budget.");
                stable=s.pending||s.requested||s.fallbacks?0:stable+1;
                await new Promise(resolve=>requestAnimationFrame(resolve));
            }
            engine.api.rewind_effects();
            for(let i=0;i<24;i++)engine.draw(1/60);
            const gl=engine.device.gl;
            const pixels=new Uint8Array(width*height*4);
            gl.readPixels(0,0,width,height,gl.RGBA,gl.UNSIGNED_BYTE,pixels);
            if(gl.getError()!==gl.NO_ERROR)throw Error("WebGL error");
            const stats=engine.geometryStats();
            if(!stats.triangles||!stats.instances)throw Error("Expected a visible custom mesh.");
            engine.setGeometryBudget({pages:info.models});
            engine.setGeometryMode(true,false,true);
            engine.draw(1/60);
            const base=engine.geometryStats();
            if(base.resident!==info.models||base.pending||!base.triangles)
                throw Error("Coarse mesh was lost.");
            return {pixels,stats};
        } finally{
            engine.dispose();
        }
    }
    const a=await run(local);
    const b=await run(remote);
    for(const field of ["instances","triangles","calls","pages","sourceTriangles"])
        if(a.stats[field]!==b.stats[field])throw Error("Different visible selection in "+field);
    let differences=0;
    for(let i=0;i<a.pixels.length;i++)differences+=Number(a.pixels[i]!==b.pixels[i]);
    if(differences)throw Error("Mismatching RGBA channels: "+differences);
    return {pixels:width*height,offline:a.stats,streamed:b.stats};
}
