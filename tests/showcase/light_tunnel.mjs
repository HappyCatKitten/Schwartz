// A 40 m inspection tunnel. Every amber or violet sconce is an ordinary
// emissive mesh, so its body remains visible even if ranking cuts its light.
// The small blue point at the service plinth is the measured emitter.
export function lightTunnel(e,movie=false){
    e.quality=2;
    e.taa=false;
    e.setRenderScale(100);
    e.setRenderGraph(true,[11]);
    Object.assign(e.settings,{3:-8,4:0,6:.35,7:.013,11:0,12:.12,13:1.04,14:1.03,
        15:.19,16:.26,17:0,18:0,19:0,37:0,38:0,39:0});
    e.updateSettings();
    e.actors=[];
    const steel=[.44,.48,.56],dark=[.12,.15,.19],aluminium=[.78,.81,.76],copper=[.87,.52,.24];
    function object(pos,size,color,rough=.34,metal=.46,kind=0){
        const row=e.createActor(kind,[pos[0],pos[1]+10,pos[2]]);
        row.splice(9,10,...size,...color,rough,metal,0,-1);
        e.addActor(row);
        return row;
    }
    const rail=(x,y,w,h,tint,rough=.28)=>object([x,y,-13.5],[w,h,46],tint,rough);
    rail(0,-.17,8.4,.2,dark);
    rail(0,4.9,8.4,.2,dark);
    for(const s of [-1,1]){
        rail(s*4.05,2.4,.15,4.9,dark);
        rail(s*3.79,.16,.28,.32,steel);
        rail(s*3.22,.01,.05,.024,copper);
        rail(s*3.16,.01,.015,.024,aluminium);
        rail(s*3.42,3.54,.35,.21,steel);
        rail(s*2.85,4.03,.22,.21,copper);
        rail(s*1.22,4.62,.24,.14,steel);
        rail(s*.77,4.65,.24,.14,steel);
    }
    const strips=[],markers=[];
    const glow=(row,power=2,range=.11)=>{
        row[17]=power;
        row[27]=range;
        markers.push(row);
        return row;
    };
    rail(0,-.013,.42,.04,dark);
    for(const s of [-1,1]){
        rail(s*.22,.012,.02,.025,copper);
        rail(s*1.14,.005,.024,.016,dark);
        rail(s*2.9,.005,.025,.02,steel);
        rail(s*3.35,.54,.06,.053,aluminium);
        rail(s*3.46,.42,.11,.08,copper);
        rail(s*2.68,4.23,.33,.18,dark);
    }
    for(let i=0;i<34;i++){
        const z=6-i*1.2;
        for(const s of [-1,1]){
            object([s*2,-.04,z],[3.986,.08,1.187],[.62,.65,.71],.17,.69);
            object([s*3.91,1.95,z],[.16,3.4,.99],steel);
            object([s*3.80,1.75,z],[.16,2.35,.17],dark);
            const hue=s<0?[1,.49,.19]:[.48,.46,1];
            object([s*3.4,.31,z],[.067,.53,.096],steel);
            object([s*3.46,.71,z],[.1,.14,.53],dark);
            glow(object([s*3.4,.71,z],[.037,.028,.34],hue),1.25);
            object([s*2.68,4.1,z],[.28,.092,1.14],steel);
            if(i%3!==2)glow(object([s*2.68,4.048,z],[.1,.024,1.03],hue),1.3);
            object([s*3.59,2.73,z],[.28,.12,.21],aluminium,.23,.7);
            object([s*3.59,.77,z],[.28,.13,.21],steel,.24,.68);
            // Diagonal expansion joints and fasteners break up the reflection.
            object([s*.25,.014,z],[.11,.02,.28],steel,.2,.77);
            object([s*.25,.026,z],[.047,.015,.047],aluminium,.19,.81,2);
            object([s*2.5,.008,z],[.017,.014,.56],dark)[7]=s*34;
            const lamp=object([s*3.7,1.75,z],[.07,1.84,.086],hue);
            lamp[17]=4.2;
            lamp[27]=3.35;
            strips.push(lamp);
            object([s*3.56,3.93,z],[.18,2.0,.21],steel)[8]=s*43;
            object([s*3.85,1.88,z-.59],[.28,3.52,.083],dark);
            object([s*3.71,2.58,z-.59],[.036,1.25,.04],copper);
            object([s*3.53,.39,z-.59],[.14,.86,.074],steel)[8]=s*-38;
            object([s*2.98,.006,z],[.14,.012,.37],copper,.4,.14);
        }
        object([0,.021,z],[.22,.026,1.11],steel,.24,.8);
        if(i%4===0)glow(object([0,.036,z],[.06,.006,.42],[.78,.85,1]),1.35);
        if(i%4===1)glow(object([0,4.49,z],[1.04,.04,.074],[.89,.8,.67]),.85);
        object([0,4.68,z],[6.25,.18,.39],steel);
        object([0,4.54,z],[1.12,.04,.16],aluminium);
    }
    object([0,2.4,-35.15],[8.4,4.8,.22],steel);
    for(const s of [-1,1]){
        object([s*2.47,2.4,-34.54],[.36,4.6,.38],aluminium);
        glow(object([s*2.36,2.38,-34.32],[.052,3.8,.12],[1,.3,.11]),4);
    }
    for(const [w,z,color] of [[4.8,-34.66,steel],[4.4,-34.48,dark],[3.62,-34.28,copper],[3.48,-34.12,dark]]){
        object([0,2.38,z],[w,.13,w],color,.24,.63,2)[6]=90;
    }
    for(let i=0;i<42;i++){
        const a=i*Math.PI/21;
        glow(object([1.98*Math.sin(a),2.38+1.98*Math.cos(a),-34.19],
                [.184,.045,.086],[.15,.88,1]),2.4)[8]=-i*180/21;
    }
    glow(object([0,2.38,-33.95],[.062,2.44,.075],[.13,.91,1]),2);
    // Stacked ceramic insulators with polished retaining rings and a glass shield.
    const hardware=[[-1.6,.15,1],[-1.88,-1.34,.73],[2.12,-4,.79]];
    if(movie)hardware.push([1.33,1.85,.88]);
    for(const [x,z,r] of hardware){
        const disc=(y,w,h,color,rough=.22,metal=.85)=>object([x,y*r,z],
            [w*r,h*r,w*r],color,rough,metal,2);
        disc(.018,1.88,.045,steel);
        disc(.049,1.74,.026,aluminium);
        disc(.076,1.68,.037,dark);
        disc(.090,1.53,.014,copper);
        disc(.123,1.35,.108,dark);
        disc(.18,1.18,.08,copper);
        disc(.68,.86,.98,steel);
        for(let i=0;i<9;i++)disc(.27+i*.09,1,.054,aluminium,.29,.62);
        disc(1.11,1.08,.12,dark);
        disc(1.19,.97,.06,copper);
        disc(1.23,.87,.026,aluminium);
        disc(1.26,.79,.048,dark);
        glow(disc(1.13,1.10,.011,z>1?[1,.21,.08]:[.1,.88,1]),2.4);
        object([x,1.46*r,z],[.64*r,.64*r,.64*r],aluminium,.16,.89,1);
        for(let i=0;i<12;i++){
            const angle=Math.PI*i/6;
            object([x+.797*r*Math.sin(angle),.10*r,z+.797*r*Math.cos(angle)],
                [.062*r,.023*r,.062*r],aluminium,.32,.82,2);
            object([x+.62*r*Math.sin(angle),.182*r,z+.62*r*Math.cos(angle)],
                [.078*r,.072*r,.078*r],copper,.28,.7,2);
            object([x+.53*r*Math.sin(angle),.65*r,z+.53*r*Math.cos(angle)],
                [.036*r,.92*r,.053*r],i%3?steel:copper,.31,.8,2);
        }
        const pane=object([x-.61*r,1.12*r,z],[.02*r,1.92*r,1.14*r],[.72,.87,.96],.12,.24);
        pane[2]=1024;pane[17]=1.48;pane[27]=12;
    }
    const accent=object([-1.05,1.08,.82],[1,1,1],[.20,1.61,1.96],.5,0,15);
    accent[6]=-90;
    accent[17]=1.86;
    accent[27]=2.35;
    let shuttle;
    if(movie){
        // Keep 31 bright sconces. As a travelling maintenance strip enters
        // the tunnel, the old ranking loses the cyan lamp for part of the
        // drive. The second probe at the near end should light up red.
        for(let i=30;i<strips.length;i++)if(i!==31)strips[i][17]=.65;
        const service=object([1.05,1.05,2.60],[1,1,1],[2,.29,.1],.5,0,15);
        service[17]=.42;service[27]=1.20;
        object([0,2.84,2.24],[8.25,.126,.112],steel,.29,.72);
        shuttle=object([-6.1,2.52,2.24],[.94,.087,.19],[1.53,1.38,.8]);
        shuttle[17]=.465;shuttle[27]=3.4;
        object([-6.1,2.691,2.24],[.142,.268,.124],copper);
        object([-6.1,2.59,2.24],[1.075,.07,.29],dark);
    }
    e.updateActors();
    return {strips,accent,markers,shuttle};
}

export async function inspect({hardware,save,width,height}){
    const {createEngine}=await import("/sdk.mjs");
    const {readFrame}=await import("/frames.mjs");
    const check=(ok,message)=>{if(!ok)throw Error(message)};
    const round=x=>+x.toPrecision(6);
    const canvas=Object.assign(document.createElement("canvas"),{width,height});
    const e=await createEngine(canvas,0,{backend:"webgpu"});
    try{
        const {gpu,name}=e.device;
        check(gpu&&(!hardware||!gpu.adapterInfo?.isFallbackAdapter&&!/swiftshader|llvmpipe/i.test(name)),
            "Requested WebGPU hardware, got "+name);
        const errors=[];
        gpu.addEventListener("uncapturederror",event=>errors.push(event.error.message));
        const {strips,accent,markers}=lightTunnel(e);
        const route=[],color=accent.slice(12,15);
        const report={device:name,width,height,actors:e.actors.length,quality:2,taa:false,route};
        const pixelCount=width*height;
        const buffer=gpu.createBuffer({size:pixelCount*8,usage:GPUBufferUsage.MAP_READ|GPUBufferUsage.COPY_DST});
        const pose=z=>{e.camera=[.85,11.4,z,-.135,-.051,48]};
        async function draw(file=null){
            e.draw(0);
            const shot=file&&save?readFrame(e):null;
            const source=e.device.textures[11].tex;
            check(source.width===width&&source.height===height,"Expected full resolution lighting");
            const encoder=gpu.createCommandEncoder();
            encoder.copyTextureToBuffer({texture:source},{buffer,bytesPerRow:width*8},[width,height]);
            gpu.queue.submit([encoder.finish()]);
            await buffer.mapAsync(GPUMapMode.READ);
            const data=new Float16Array(buffer.getMappedRange()).slice();
            buffer.unmap();
            check(!e.device.error&&!errors.length,e.device.error?.message||errors[0]);
            check(e.renderGraphStats().active,"Frame graph disabled");
            if(shot){
                const rgba=await shot,blocks=[];
                for(let i=0;i<rgba.length;i+=8192)
                    blocks.push(String.fromCharCode(...rgba.subarray(i,i+8192)));
                await window.dumpFrame(file,btoa(blocks.join("")));
            }
            return data;
        }
        async function contribution(){
            // Preserve gain and reach when blacking out this one point.
            // Removing the actor instead would promote the 33rd source.
            const lit=await draw();
            accent.splice(12,3,0,0,0);e.updateActors();
            const dark=await draw();
            accent.splice(12,3,...color);e.updateActors();
            let blue=0,changed=0;
            for(let i=2;i<lit.length;i+=4){
                const delta=lit[i]-dark[i];
                blue+=delta;
                changed+=delta>.01;
            }
            check(Number.isFinite(blue),"Invalid HDR");
            return {blue:round(blue/pixelCount),changed};
        }
        check(!e.tiledLightStats().active,"Expected ranked defaults");
        for(const enabled of [false,true]){
            check(e.setTiledLights(enabled)===enabled,"Missing WebGPU light grid");
            for(const z of [8,7.5,7,6.5,6,5.5,5,4.5,4]){
                pose(z);
                const suffix=enabled?"after":"before";
                const sample=await contribution();
                let row=route.find(row=>row.z===z);
                if(!row){row={z};route.push(row)}
                row[suffix]=sample;
                const stats=e.tiledLightStats();
                check(stats.active===enabled,"Unexpected light path");
                if(enabled){
                    row.peak=stats.peak;row.overflowTiles=stats.overflowTiles;
                    check(stats.peak>32&&stats.overflowTiles&&stats.sources===strips.length+markers.length+1,
                        "Grid stress setup failed "+JSON.stringify(stats));
                    if(z===7)report.grid=stats;
                }
            }
        }
        report.rankedMissing=route.filter(r=>!r.before.changed).length;
        report.tiledMissing=route.filter(r=>!r.after.changed).length;
        check(report.rankedMissing>0&&report.rankedMissing<route.length&&report.tiledMissing===0,
            "Expected ranking crossover and persistent direct light "+JSON.stringify(report));
        for(const row of route)if(row.before.changed)
            check(Math.abs(row.before.blue-row.after.blue)<.00001,"Existing lamp changed radiance");
        pose(5);
        const base=route.find(row=>row.z===5).after;
        e.setLightProfile(accent[0],{candela:[20,20,20]});
        const flat=await contribution();
        e.setLightProfile(accent[0],{candela:[20,10,0,0,0,0,0,0,0]});
        const axial=await contribution();
        const profile=e.tiledLightStats();
        e.setLightProfile(accent[0],{falloff:8});
        const edge=await contribution();
        e.setLightProfile(accent[0],null);
        const reset=await contribution();
        report.profiles={base,flat,axial,edge,reset};
        check(base.blue===flat.blue&&base.blue===reset.blue&&profile.profiles===1&&profile.profileSamples===9
            &&axial.blue>0&&axial.blue<base.blue*.8&&edge.blue<base.blue*.99&&edge.blue>axial.blue,
            "Unexpected profile response "+JSON.stringify(report.profiles));
        if(save){
            // Gallery exposures are separate from the linear, unjittered
            // readbacks above. Start each half with identical TAA history.
            report.gallery={taa:true,settledFrames:12,views:{}};
            e.taa=true;
            for(const [id,camera] of [
                ["tunnel",[.85,11.4,7,-.135,-.051,48]],
                ["close",[.85,11.4,7,-.275,-.056,32]],
                ["beam",[.85,11.4,5,-.232,-.093,43]],
            ]){
                report.gallery.views[id]=camera;
                for(const after of [false,true]){
                    e.camera=camera;
                    e.setTiledLights(id==="beam"||after);
                    e.setLightProfile(accent[0],id==="beam"&&after?{candela:[20,10,0,0,0,0,0,0,0]}:null);
                    e.api.rewind_effects();
                    e.reset=true;
                    for(let i=1;i<12;i++)e.draw(0);
                    await draw(id+(after?"-after":"-before"));
                }
            }
            e.setLightProfile(accent[0],null);
            e.api.rewind_effects();
            e.taa=false;
            e.reset=true;
        }
        // Reverse and cut between both ends of the tunnel. Replayed views
        // must agree after a grid rebuild, including after a backward camera.
        report.cuts=[];
        for(const z of [4,5,7,8,null,7]){
            if(z===null){
                e.camera=[.85,11.4,-22,Math.PI,-.05,48];
                e.reset=true;
                await draw();
                continue;
            }
            pose(z);
            const sample=await contribution();
            const expected=route.find(row=>row.z===z).after;
            check(sample.blue===expected.blue&&sample.changed===expected.changed,"Unstable light on cut");
            report.cuts.push({z,...sample});
        }

        // Keep the eye still. Move just the 32nd stronger sconce from
        // outside the camera into view. The probe never moves or changes.
        for(const a of markers)a[17]=0;
        const score=a=>a[17]*2*a[27]**2/(.1+a[27]**2+
            a.slice(3,6).reduce((sum,x,i)=>sum+(x-e.camera[i])**2,0));
        const sorted=[...strips].sort((a,b)=>score(b)-score(a));
        const entrant=sorted[31],initial=entrant[5];
        for(const a of sorted.slice(32))a[17]=0;
        report.entrant={};
        for(const enabled of [false,true]){
            e.setTiledLights(enabled);
            entrant[5]=500;e.updateActors();
            const outside=await contribution();
            entrant[5]=initial;e.updateActors();
            const inside=await contribution();
            check(outside.changed>0&&(enabled?inside.blue===outside.blue:!inside.changed),
                "A neighbouring source displaced the probe "+JSON.stringify({enabled,outside,inside}));
            report.entrant[enabled?"tiled":"ranked"]={outside,inside};
        }

        // Independently reconstruct the linear response by summing
        // four ranked partial renders with at most 18 lamps apiece.
        // Leave the non-emissive geometry in place in all four batches.
        for(const a of strips)a[17]=4.2;
        e.updateActors();
        const all=await draw();
        const rows=[...strips,accent],power=rows.map(a=>a[17]);
        e.setTiledLights(false);
        for(const a of rows)a[17]=0;
        e.updateActors();
        const baseline=await draw();
        const oracle=new Float32Array(all.length);
        for(let i=0;i<rows.length;i+=18){
            rows.forEach((a,j)=>{a[17]=j>=i&&j<i+18?power[j]:0});
            e.updateActors();
            const batch=await draw();
            for(let j=0;j<all.length;j++)oracle[j]+=batch[j]-baseline[j];
        }
        let error=0,signal=0,clipped=0;
        for(let i=0;i<all.length;i++)if(i%4!==3){
            if(all[i]>=119.9||oracle[i]+baseline[i]>=119.9){clipped++;continue}
            error+=Math.abs(all[i]-baseline[i]-oracle[i]);
            signal+=Math.abs(oracle[i]);
        }
        report.oracle={sources:rows.length,batches:4,clipped,relativeL1:round(error/signal)};
        check(signal>0&&clipped<pixelCount*.01&&error/signal<.002,
            "Tiled light sum diverged "+JSON.stringify(report.oracle));
        rows.forEach((a,i)=>{a[17]=power[i]});
        e.setTiledLights(true);
        // Shrink from multiword masks to a sparse frame, then invalidate
        // the cached binding by toggling the entire feature off and on.
        for(const strip of strips.slice(10))strip[17]=0;
        e.updateActors();
        const sparse=await draw();
        report.sparse=e.tiledLightStats();
        check(!report.sparse.overflowTiles&&report.sparse.sources===11,"Stale dense tile");
        e.setTiledLights(false);
        const ranked=await draw();
        e.setTiledLights(true);
        const restored=await draw();
        let mae=0;
        for(let i=0;i<sparse.length;i++){
            mae+=Math.abs(sparse[i]-ranked[i]);
            check(sparse[i]===restored[i],"Stale shader binding");
        }
        report.sparseMean=round(mae/sparse.length);
        check(report.sparseMean<.00001,"Sparse path differs "+report.sparseMean);
        buffer.destroy();
        return report;
    }finally{e.dispose()}
}
