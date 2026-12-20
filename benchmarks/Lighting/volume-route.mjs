// The same camera path drives the CPU preflight and both graphics backends.
import {actors} from "../../web/actors.mjs";

const check=(condition,message)=>{if(!condition)throw Error(message);};
const placement=(z=0,yaw=0)=>[0,1.78,z,yaw,Math.atan2(.37,7),55];
const outside=placement(-72), start=placement(), remote=[1024,33.78,128,...start.slice(3)];
const options={spacing:.5,surfacesPerFrame:2048};
const quiet=r=>!r.queued&&!r.slices;
const time=()=>performance.now();

export async function lightwalk(sdk,backend,readFrame,{quick=false,gallery=false,walk=false}={}){
    const hardware=!!readFrame;
    const width=gallery?1920:quick?576:960, height=width*9/16;
    const canvas=hardware?document.createElement("canvas"):{};
    Object.assign(canvas,{width,height});
    const e=await sdk.createEngine(canvas,0,{backend});
    const d=e.device,errors=[],images={},events=[];
    d.gpu?.addEventListener("uncapturederror",event=>errors.push(event.error.message));
    const sample=new Uint8Array(4);
    // Browser implementations may return from gl.finish() before a command
    // has reached the video driver. Force one synchronous read on WebGL.
    const fence=()=>{
        if(d.gpu)return d.gpu.queue.onSubmittedWorkDone();
        const gl=d.gl;
        gl.readPixels(width/2,height/2,1,1,gl.RGBA,gl.UNSIGNED_BYTE,sample);
    };
    let index=0;
    const draw=()=>{e.draw(0);index++;};
    const logs={width,height,backend:e.backend,adapter:d.name,options,events,images};
    const shot=async label=>{
        if(!hardware)return;
        // Steady-state captures are outside the timed interval. The atlas
        // must stay settled while we generate the matched final-lit frame.
        // Screen-reflection taps repeat every eight frames. Match phase and
        // restart temporal sampling without rewinding the lighting cache.
        if(gallery)while(index%8!==0)draw();
        e.reset=true;
        const count=gallery?32:1;
        for(let i=0;i<count;i++)draw();
        const frame=await readFrame(e);
        images[label]=frame.toBase64();
        check(!e.lightingStats().radiance.updated,"Lighting changed while capturing "+label);
    };
    const station=async (name,pose,hold=true,capture=false)=>{
        e.camera=pose.slice();
        const frames=[];
        for(let i=0;i<96;i++){
            const start=time();
            draw();
            const submit=time()-start;
            if(hardware)await fence();
            const serial=time()-start;
            const r=e.radianceStreamStats();
            check(r,"Missing regions");
            const levels=[r.near,r.far];
            for(const l of levels){
                check(l.limit>0&&l.relit<=l.limit,"Over budget");
                check(l.queuedVisible<=l.queued&&l.relit>=l.fresh&&l.relit>=l.visible,"Inconsistent queue");
                check(l.origin.every(Number.isFinite)&&l.spacing>0,"Invalid level transform");
            }
            check(r.far.spacing===4*r.near.spacing,"Missing coarse level");
            const stats=e.lightingStats().radiance;
            const stale=levels.filter(l=>!quiet(l)).length;
            check((stale===0)===(stats.pending===0),"Inconsistent stale flag");
            frames.push({...(hardware?{submitUs:Math.round(submit*1000),serialUs:Math.round(serial*1000)}:{}),
                stale,near:r.near,far:r.far});
            if(!hold||!stale)break;
        }
        check(!hold||!frames.at(-1).stale,"No convergence at "+name);
        const settled=frames.findIndex(f=>!f.stale);
        const recovered=settled===-1?null:settled+1;
        events.push({name,pose,frames,recovered});
        if(capture)await shot(name);
        return frames;
    };
    try{
        if(hardware){
            check(e.backend===backend&&!e.fallbackReason,"Unexpected backend");
            if(backend==="webgpu")check(!/swiftshader|llvmpipe|lavapipe|software/i.test(d.name),
                "Pick a hardware WebGPU device for this measurement");
        }
        e.quality=2;e.taa=gallery;e.grid=false;e.debug=0;
        if(walk){
            // 1.5 metres per second at 24 samples/s of simulated camera
            // motion. A 16 m segment straddles the original -30 m boundary.
            e.configureRadianceStream(options);
            const first=placement(-22);
            await station("approach",first,true,true);
            for(let i=1;i<=256;i++)await station("walk",placement(-22-i/16),false);
            await station("outside",placement(-38),true,true);
            await station("turn",placement(-38,Math.PI));
            for(let i=1;i<=256;i++)await station("return",placement(-38+i/16,Math.PI),false);
            await station("revisit",first,true,true);
            check(!d.error&&errors.length===0,String(d.error||errors));
            if(d.gl)check(d.gl.getError()===d.gl.NO_ERROR,"WebGL error");
            return logs;
        }
        // The control camera lies beyond the original 60 x 30 x 60 m field.
        e.camera=outside.slice();
        e.configureRadiance({center:[0,2,0],spacing:1.25});
        check(!e.radianceStreamStats(),"Unexpected stream in anchored control");
        draw();
        await shot("anchored");
        e.configureRadiance({spacing:options.spacing});
        draw();
        await shot("fine");
        e.configureRadianceStream(options);
        if(gallery){
            await station("beyond",outside,true,true);
            return logs;
        }
        await station("start",start,true,true);
        const stride=quick?4:1;
        for(let m=stride;m<72;m+=stride)await station("walk",placement(-m),false);
        await station("beyond",outside,true,true);
        await station("turn",placement(-72,Math.PI));
        for(let m=72-stride;m>=0;m-=stride)await station("return",placement(-m,Math.PI),false);
        await station("home",start,true,true);
        const cut=await station("teleport",remote,true,true);
        check(cut[0].near.cold&&cut[0].far.cold,"Teleport inherited a stale region");
        await station("back",start,true,true);
        // Change just one area of self-emission. Its 5 cm direct light cannot
        // reach the orb. The test checks relighting, not camera movement.
        const scene=actors(e);
        const lamp=scene.ids().map(id=>scene.get(id)).find(a=>
            Math.abs(a.position[0]+4.8)<.01&&a.position[2]===-6&&a.material.glow>1);
        check(lamp,"Missing side lamp");
        scene.set(lamp.id,{material:{color:[.13,1,.28],glow:3.3}});
        const edit=await station("edit",start,true,true);
        check(edit[0].near.relit>0&&edit[0].near.relit<edit[0].near.occupied,"Non-local surface edit");
        check(edit.every(r=>!r.near.rays&&!r.far.rays),"Recoloured surface retraced visibility");
        scene.set(lamp.id,{material:{color:lamp.material.color,glow:lamp.material.glow}});
        await station("restore",start,true,true);
        check(events.some(e=>e.frames.some(f=>f.near.scrolled&&f.near.retained>0)),"No near reuse");
        check(events.some(e=>e.frames.some(f=>f.far.scrolled&&f.far.retained>0)),"No far reuse");
        check(!d.error&&errors.length===0,String(d.error||errors));
        if(d.gl)check(d.gl.getError()===d.gl.NO_ERROR,"WebGL error");
        return logs;
    }finally{e.dispose();}
}
