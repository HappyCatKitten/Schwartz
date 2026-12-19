// Browser regression for a compact Sundial SDK built with webgpu,shadow_pages.
// Readbacks and the depth inspection pipeline are test-only.
const check=(ok,message)=>{if(!ok)throw new Error(message);};
const sides=[1024,1536,2048,3072], demand=[20,32,44,52];

async function readback(gpu,size,encode){
    const buffer=gpu.createBuffer({size,usage:GPUBufferUsage.MAP_READ|GPUBufferUsage.COPY_DST});
    try{
        const commands=gpu.createCommandEncoder();
        encode(commands,buffer);
        gpu.queue.submit([commands.finish()]);
        await buffer.mapAsync(GPUMapMode.READ);
        return buffer.getMappedRange().slice(0);
    }finally{buffer.destroy();}
}

// Read immediately after draw(), before the browser presents this canvas.
// Both paths return RGBA8 rows starting at the top.
async function image(engine){
    const {width:w,height:h}=engine.canvas;
    const {gl,gpu,context}=engine.device;
    const rgba=new Uint8Array(w*h*4);
    if(gl){
        const raw=new Uint8Array(rgba.length);
        gl.readPixels(0,0,w,h,gl.RGBA,gl.UNSIGNED_BYTE,raw);
        check(!gl.getError(),"WebGL readback failed.");
        for(let y=0;y<h;y++)rgba.set(raw.subarray(y*w*4,(y+1)*w*4),(h-y-1)*w*4);
    }else{
        const texture=context.getCurrentTexture(),pitch=Math.ceil(4*w/256)*256;
        const raw=new Uint8Array(await readback(gpu,pitch*h,(commands,buffer)=>{
            commands.copyTextureToBuffer({texture},{buffer,bytesPerRow:pitch},[w,h]);
        }));
        for(let y=0;y<h;y++)rgba.set(raw.subarray(y*pitch,y*pitch+w*4),4*y*w);
        if(texture.format.startsWith("bgra")){
            for(let i=0;i<rgba.length;i+=4){
                const red=rgba[i];rgba[i]=rgba[i+2];rgba[i+2]=red;
            }
        }
    }
    return rgba;
}

function difference(a,b){
    check(a.length===b.length,"Capture sizes differ.");
    let sum=0,large=0,peak=0;
    for(let i=0;i<a.length;i+=4){
        let max=0;
        for(let c=0;c<3;c++){
            const delta=Math.abs(a[i+c]-b[i+c]);
            sum+=delta;
            max=Math.max(max,delta);
        }
        if(max>32)large++;
        peak=Math.max(peak,max);
    }
    const pixels=a.length/4;
    return {pixels,mean:sum/(pixels*3),large,peak};
}

// Scan the central floor between the planter and the unshaded walkway.
// Count full bright-dark-bright cycles, ignoring weak contrast and tile seams.
function slats(rgba){
    const counts=[];
    for(let y=150;y<185;y++){
        let lit=false,dim=false,count=0;
        for(let x=200;x<380;x++){
            const v=rgba[(y*512+x)*4];
            if(v>=204){
                if(dim)count++;
                lit=true;dim=false;
            }else if(v<=102&&lit)dim=true;
        }
        counts.push(count);
    }
    return counts.sort((a,b)=>a-b)[17];
}

// depth24plus cannot be copied directly to a buffer. Sample the live depth
// attachment before and after the planner reuses its first slot off-scene.
async function verifyClear(engine,draw){
    const {gpu,textures}=engine.device;
    const {tex,view}=textures[27],side=tex.width,size=side*side*4;
    check(side===sides[0]&&tex.height===side,"Unexpected atlas size.");
    const module=gpu.createShaderModule({code:`
        @group(0) @binding(0) var atlas: texture_depth_2d;
        @group(0) @binding(1) var<storage, read_write> values: array<f32>;
        @compute @workgroup_size(8,8) fn inspect(@builtin(global_invocation_id) id: vec3u) {
            let w = textureDimensions(atlas).x;
            values[id.y*w+id.x] = textureLoad(atlas,vec2i(id.xy),0);
        }`});
    const pipeline=await gpu.createComputePipelineAsync({layout:"auto",compute:{module,entryPoint:"inspect"}});
    const buffer=gpu.createBuffer({size,usage:GPUBufferUsage.STORAGE|GPUBufferUsage.COPY_SRC});
    try{
        const group=gpu.createBindGroup({layout:pipeline.getBindGroupLayout(0),entries:[
            {binding:0,resource:view},{binding:1,resource:{buffer}}
        ]});
        const snapshot=async()=>new Float32Array(await readback(gpu,size,(commands,out)=>{
            const pass=commands.beginComputePass();
            pass.setPipeline(pipeline);pass.setBindGroup(0,group);
            pass.dispatchWorkgroups(side/8,side/8);
            pass.end();
            commands.copyBufferToBuffer(buffer,0,out,0,size);
        }));
        const before=await snapshot(),x=engine.camera[0];
        engine.camera[0]+=100;
        engine.setShadowPages(false);engine.setShadowPages(true);
        const first=draw();
        check(!first.hits&&first.drawn===1,"First slot was not recycled.");
        const after=await snapshot();
        engine.camera[0]=x;
        const tile=side/8;
        let cleared=0,preserved=0;
        for(let i=0;i<after.length;i++){
            // Slot 0 is the bottom-left tile in the physical WebGPU texture.
            if(i%side<tile&&i>=side*(side-tile)){
                check(after[i]===1,"Stale depth remained in the empty tile.");
                if(before[i]>0&&before[i]<1)cleared++;
            }else{
                check(before[i]===after[i],"A tile clear changed neighbouring depth.");
                if(before[i]>0&&before[i]<1)preserved++;
            }
        }
        check(cleared>256&&preserved>tile*tile,"Insufficient geometry to test the partial clear.");
        return {side,cleared,preserved,untouched:side*side-tile*tile};
    }finally{buffer.destroy();}
}

async function exercise(createEngine,backend){
    const canvas=document.createElement("canvas");
    canvas.width=512;canvas.height=288;
    const e=await createEngine(canvas,0,{backend}),d=e.device;
    const captures={},report={device:d.name,quality:[]},errors=[];
    d.gpu?.addEventListener("uncapturederror",event=>errors.push(event.error.message));
    const draw=()=>{
        e.draw(0);
        const s=e.lightingStats().shadowPages;
        check(s.drawn<=e.quality+1&&s.requested<=demand[e.quality]&&s.resident<=64,"Page limit exceeded.");
        if(d.gl)check(!d.gl.isEnabled(d.gl.SCISSOR_TEST)&&!d.gl.getError(),"Bad WebGL state.");
        return s;
    };
    const cold=()=>{
        const s=draw();
        check(s.drawn===e.quality+1&&s.hits===0,"Stale tiles survived invalidation.");
        return s;
    };
    const warm=()=>{
        const s=draw();
        check(s.requested>0&&s.hits===s.requested&&!s.drawn,"Static pages should have been reused.");
        return s;
    };
    const fill=()=>{
        // Allow two frames for a newly allocated tile to fade in completely.
        for(let i=0;i<Math.ceil(demand[e.quality]/(e.quality+1))+2;i++)draw();
        return warm();
    };
    async function capture(name){
        captures[name]=await image(e);
        return captures[name];
    }
    const edit=(index,a)=>{
        e.buffer().set(a);
        check(e.api.set_actor(index)===1,"Actor edit failed.");
    };
    try{
        check(e.backend===backend&&e.actors.some(a=>a[0]===48001),"Build the Sundial SDK with webgpu,shadow_pages.");
        e.setRenderScale?.(100);
        e.taa=false;e.debug=6;
        // Match the Pergola camera in the Sundial study.
        const dx=-1.57+1.28,dy=.1-3.8,dz=1.16-4.2;
        e.camera=[-1.28,3.8,4.2,Math.atan2(dx,-dz),Math.atan2(dy,Math.hypot(dx,dz)),42];
        for(e.quality of [0,1,2,3]){
            const first=cold();
            if(e.quality===2)await capture("first");
            const ready=fill();
            check(ready.requested===demand[e.quality],"Unexpected demand at this quality.");
            if(d.gpu)check(d.textures[27].tex.width===sides[e.quality],"Wrong physical atlas size.");
            report.quality.push({cold:first.drawn,hits:ready.hits,drawn:ready.drawn});
            await capture("fine"+e.quality);
            if(e.quality===0&&d.gpu)report.atlas=await verifyClear(e,draw);
            if(e.quality!==2)continue;
            e.debug=8;warm();await capture("coverage");
            e.debug=0;warm();await capture("lit");
            e.debug=6;
            e.setShadowPages(false);
            check(Object.values(draw()).every(n=>n===0),"Disabled atlas still in use.");
            await capture("cascades");
            e.debug=0;draw();await capture("litCascades");
            e.debug=6;
            report.slatChange=difference(captures.fine2,captures.cascades);
            check(report.slatChange.large>5000,"Fine shadows did not resolve the slats.");
            report.slats={fine:slats(captures.fine2),cascades:slats(captures.cascades)};
            check(report.slats.fine>=10&&report.slats.fine>report.slats.cascades+6,
                "No extra slats resolved "+JSON.stringify(report.slats));
            check(difference(captures.lit,captures.litCascades).mean>1,"Lit scene ignored the fine shadow map.");
            e.setShadowPages(true);cold();fill();
            report.refill=difference(captures.fine2,await image(e));
            check(report.refill.peak===0,"Refill changed a stationary view.");
            const x=e.camera[0],sun=e.settings[3];
            e.camera[0]+=3;
            report.pan=draw();
            check(report.pan.hits>0&&report.pan.drawn>0,"Expected a mix of reused and fresh pages.");
            await capture("transition");
            fill();await capture("pan");
            e.settings[3]+=12;e.updateSettings();
            cold();fill();await capture("sun");
            check(difference(captures.pan,captures.sun).large>3000,"Sun edit failed to move shadows.");
            e.camera[0]=x;e.settings[3]=sun;e.updateSettings();
        }

        // Odd dimensions exercise WebGPU row padding and the presentation
        // resize, while the atlas retains its previous resolution.
        canvas.width=411;canvas.height=267;
        cold();fill();await capture("resize");
        const viewport=e.lightingStats();
        check(viewport.width===412&&viewport.height===268,"Expected even internal dimensions after resize.");

        // Analytic ground receiver. Moving blocks use the independent shadow
        // pass, so moving one must not invalidate even a single static page.
        canvas.width=384;canvas.height=256;
        e.quality=2;
        e.camera=[0,8,1.5,0,-Math.atan2(8,1.5),58];
        for(const [key,value] of [[2,90],[3,49],[4,6],[7,0],[11,0],[38,0]])e.settings[key]=value;
        e.updateSettings();
        e.actors=[];
        function box(x,y,z,w,h,depth,moving=false){
            const a=e.createActor(0,[x,y,z]);
            a.splice(9,3,w,h,depth);
            a[19]=a[25]=0;
            a[23]=moving?2:0;
            e.addActor(a);
            return a;
        }
        box(0,-.1,0,22,.2,16);
        const body=box(-1.05,2,0,1.04,.65,.86,true);
        const bar=box(0,1.95,2.4,.15,.25,1.2);
        e.updateActors();
        const from=body[3],to=2.05;
        const patches=rgba=>[from,to].map(x=>{
            const point=x-2/Math.tan(49*Math.PI/180);
            const px=Math.round(192+128*point/(Math.hypot(8,1.5)*Math.tan(29*Math.PI/180)));
            let sum=0;
            for(let y=125;y<=131;y++)for(let i=px-3;i<=px+3;i++)sum+=rgba[(y*384+i)*4];
            return Math.round(sum/49);
        });
        cold();fill();
        report.before=patches(await capture("before"));
        for(let i=1;i<=12;i++){
            body[3]=from+(to-from)*i/12;
            edit(1,body);warm();
        }
        report.after=patches(await capture("after"));
        check(report.before[1]>report.before[0]+100&&report.after[0]>report.after[1]+100,
            "The moving shadow missed its projected ground patch.");
        bar[12]=.42;edit(2,bar);warm();
        bar[3]+=1.6;edit(2,bar);cold();fill();
        await capture("edited");
        check(difference(captures.after,captures.edited).large>70,"Fixed caster shadow unchanged.");
        e.camera[0]=100;
        report.evictions=0;
        for(let i=0;i<18;i++)report.evictions+=draw().evicted;
        warm();
        check(report.evictions>0,"Teleport failed to recycle occupied slots.");
        e.camera[0]=0;fill();
        report.returned=difference(captures.edited,await image(e));
        check(report.returned.peak===0,"Return from a teleport changed the settled image.");
        check(!d.error&&!errors.length,d.error?.message||errors.join("\n"));
        return {report,captures};
    }finally{e.dispose();}
}

export async function verifyShadowPagesGpu({createEngine}){
    const gl=await exercise(createEngine,"webgl2");
    const gpu=await exercise(createEngine,"webgpu");
    const comparisons={};
    for(const [name,reference] of Object.entries(gl.captures)){
        const delta=difference(reference,gpu.captures[name]);
        comparisons[name]=delta;
        // Full lighting adds backend-specific edge filtering. Keep shadow-only
        // comparisons tighter so this tolerance cannot hide a shifted tile.
        const lit=name.startsWith("lit");
        check(delta.mean<=(lit ? 3 : 1.5)&&delta.large<=delta.pixels*(lit ? .025 : .005),
            "Shadow mismatch in "+name+" "+JSON.stringify(delta));
    }
    return {webgl2:gl.report,webgpu:gpu.report,comparisons};
}
