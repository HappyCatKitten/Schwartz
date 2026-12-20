// Offline WebGPU capture. Each output frame integrates a fresh set of
// projections. Use --temporal to integrate full Ultra frames with the engine’s
// temporal history. The default uses independent jitter at native resolution.
//
// node examples/dyson/master.mjs film.html reel.mp4 --width 1920 --fps 60 --temporal --samples 2 --shutter 180
// Add --start-shot 4 --shots 1 for a four-second reel, or --frames 8 for a timing test.
// Shots are zero-based. The shutter angle spans 0–360 degrees of one frame.
// --filter sets a 3-tap smoothing weight in percent per neighbor per axis
// (0 for temporal, 13 for independent jitter). --crf sets x264 quality (13).
// Use Node 22+, Chromium (CHROME_BIN), ffmpeg with libx264 and ffprobe.
import {parseArgs} from "node:util";
import {record} from "../showcase/record.mjs";
import {execFileSync} from "node:child_process";
import {readFileSync,writeFileSync,mkdtempSync,linkSync,rmSync} from "node:fs";
import {resolve,dirname,join} from "node:path";

const {values,positionals}=parseArgs({allowPositionals:true,options:{join:{type:"boolean"},temporal:{type:"boolean"},...Object.fromEntries(
    ["width","fps","samples","shutter","start-shot","shots","frames","crf","filter"].map(k=>[k,{type:"string"}]))}});
function integer(name,fallback,min,max){
    const value=Number(values[name]??fallback);
    if(!Number.isInteger(value)||value<min||value>max)throw Error("--"+name+" must be an integer in "+min+"…"+max);
    return value;
}
if(values.join){
    if(Object.keys(values).length!==1)throw Error("--join takes only the destination and an ordered list of segments.");
    await assemble(...positionals);
}else{
    const [source,output]=positionals;
    if(positionals.length!==2)throw Error("Supply a packed Dyson Sphere HTML file and a new MP4 destination.");
    const width=integer("width",1920,480,4096),fps=integer("fps",60,15,60);
    const first=integer("start-shot",0,0,7),shots=integer("shots",8-first,1,8-first);
    const frames=integer("frames",shots*4*fps,1,shots*4*fps);
    const temporal=!!values.temporal;
    const samples=integer("samples",temporal?2:8,temporal?1:2,64),shutter=integer("shutter",180,0,360);
    const filter=integer("filter",temporal?0:13,0,24),crf=integer("crf",13,0,35);
    const start=performance.now();
    console.log(JSON.stringify({first,frames,width,fps,samples,shutter,filter,temporal,crf}));
    await record([source,output,width,fps],{prepareFilm:master,options:{first,frames,samples,shutter,filter,temporal},
        webgpu:true,crf,timeout:24*3600000});
    console.log("Recorded",frames,"frames in",((performance.now()-start)/1000).toFixed(2),"s");
}

async function master(f,width,fps,{first,frames,samples,shutter,filter,temporal}){
    if(f?.duration!==32||f.step!==4||!f.seek||!f.e?.device?.gpu)
        throw Error("The Dyson master requires the 32-second tour and a WebGPU adapter.");
    const {e,step}=f,device=e.device,{gpu,context,format}=device;
    const height=2*Math.round(width/(2*f.aspect)),count=width*height;
    const start=first*step,duration=frames/fps;
    async function renderAudio(){
        const {left,right,rate}=await f.renderAudio(),a=start*rate,b=a+Math.round(duration*rate);
        return {left:left.subarray(a,b),right:right.subarray(a,b),rate};
    }

    let sample=0,writes=0;
    if(!temporal){
        // A rotated grid for four samples, otherwise a centred Hammersley
        // set. A fixed subpixel pattern avoids resampling noise between frames.
        const offsets=Array.from({length:samples},(_,i)=>{
            if(samples===4)return [[-1,-3],[3,-1],[-3,1],[1,3]][i].map(v=>v/8);
            // Alternate left and right instead of tracking horizontal
            // motion from one end of the shutter interval to the other.
            const x=i%2?samples-1-(i>>1):i>>1;
            let y=0;
            for(let n=x,b=0.5;n;n>>=1,b*=0.5)y+=b*(n&1);
            return [(x+0.5)/samples-0.5,y];
        });
        if(samples!==4){
            // Center each stratum even when samples is not a power of two.
            [...offsets].sort((a,b)=>a[1]-b[1]).forEach((p,i)=>p[1]=(i+0.5)/samples-0.5);
        }

        // Apply an off-axis projection to the two matrices at the head of
        // Schwartz's shared Frame layout. This is equivalent to the Rust
        // projection jitter, independent of history and camera motion. Leave
        // Wasm memory, shadows and the rest of the camera rig unchanged.
        e.taa=false;
        e.setRenderScale(100);
        // Float32 offsets in the stable prefix of src/gpu.rs Frame (see
        // tests/frame_layout.rs). The lens.z channel holds history weight.
        const mat4=16,vec4=4,world=mat4,lens=5*mat4+8*vec4,size=lens+2*vec4;
        const write=device.write.bind(device);
        device.write=(old,usage,ptr,n,label)=>{
            const buffer=write(old,usage,ptr,n,label);
            if(label==="frame"){
                const frame=new Float32Array(e.api.memory.buffer,ptr,n/4);
                if(frame[size]!==width||frame[size+1]!==height||frame[lens+2]!==0)
                    throw Error("Expected native resolution, no history and the Schwartz Frame layout.");
                const matrices=frame.slice(0,2*mat4);
                const [sx,sy]=offsets[sample],x=2*sx/width,y=2*sy/height;
                for(let j=0;j<4;j++){
                    matrices[4*j]-=x*matrices[4*j+3];
                    matrices[4*j+1]-=y*matrices[4*j+3];
                    matrices[world+3*vec4+j]+=x*matrices[world+j]+y*matrices[world+vec4+j];
                }
                gpu.queue.writeBuffer(buffer,0,matrices);
                writes++;
            }
            return buffer;
        };
    }

    // Undo present.wgsl's display transfer, accumulate post-lens light
    // in FP32, then quantise once. Only one RGBA buffer crosses to the CPU.
    const input=gpu.createTexture({size:[width,height],format,
        usage:GPUTextureUsage.COPY_DST|GPUTextureUsage.TEXTURE_BINDING});
    const sum=gpu.createBuffer({size:count*16,usage:GPUBufferUsage.STORAGE|GPUBufferUsage.COPY_DST});
    const final=gpu.createBuffer({size:count*4,usage:GPUBufferUsage.STORAGE|GPUBufferUsage.COPY_SRC});
    const staging=gpu.createBuffer({size:count*4,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
    const shader=gpu.createShaderModule({code:`
        @group(0) @binding(0) var frame: texture_2d<f32>;
        @group(0) @binding(1) var<storage, read_write> light: array<vec4f>;
        @group(0) @binding(2) var<storage, read_write> rgba: array<u32>;
        @compute @workgroup_size(8,8)
        fn integrate(@builtin(global_invocation_id) p: vec3u) {
            let size=textureDimensions(frame);
            if any(p.xy>=size) {return;}
            let i=p.y*size.x+p.x;
            let c=textureLoad(frame,p.xy,0).rgb;
            light[i]+=vec4f(pow(c,vec3f(2.2)),1.0);
        }
        // A separable tent on the integrated image attenuates residual
        // aliasing on thin highlights. filter is the outer-tap weight in %.
        @compute @workgroup_size(8,8)
        fn resolveFrame(@builtin(global_invocation_id) p: vec3u) {
            let size=textureDimensions(frame);
            if any(p.xy>=size) {return;}
            let edge=${filter}.0/100.0;
            let tent=array<f32,3>(edge,1.0-2.0*edge,edge);
            var total=vec3f(0.0);
            for (var y=-1;y<=1;y++) {
                for (var x=-1;x<=1;x++) {
                    let pos=clamp(vec2i(p.xy)+vec2i(x,y),vec2i(0),vec2i(size)-1);
                    total+=light[u32(pos.y)*size.x+u32(pos.x)].rgb*tent[x+1]*tent[y+1];
                }
            }
            let rgb=pow(total/${samples}.0,vec3f(1.0/2.2));
            rgba[(size.y-1u-p.y)*size.x+p.x]=pack4x8unorm(vec4f(rgb,1.0));
        }`});
    const layout=gpu.createBindGroupLayout({entries:[
        {binding:0,visibility:GPUShaderStage.COMPUTE,texture:{}},
        {binding:1,visibility:GPUShaderStage.COMPUTE,buffer:{type:"storage"}},
        {binding:2,visibility:GPUShaderStage.COMPUTE,buffer:{type:"storage"}}
    ]});
    const pipelineLayout=gpu.createPipelineLayout({bindGroupLayouts:[layout]});
    const [integrate,resolveFrame]=await Promise.all(["integrate","resolveFrame"].map(entryPoint=>
        gpu.createComputePipelineAsync({layout:pipelineLayout,compute:{module:shader,entryPoint}})));
    const bindings=gpu.createBindGroup({layout,entries:[
        {binding:0,resource:input.createView()},{binding:1,resource:{buffer:sum}},{binding:2,resource:{buffer:final}}
    ]});
    async function captureFrame(i){
        writes=0;
        for(sample=0;sample<samples;sample++){
            const t=start+(i+shutter/360*(sample+0.5)/samples)/fps;
            if(sample===0&&i%(fps*step)===0){
                e.api.rewind_effects();
                f.seek(t);
                // Rebuild temporal history from this cut only. Warm-up draws
                // hold simulation time fixed and never enter the exposure.
                if(temporal)for(let k=0;k<15;k++)f.draw(0);
            }else f.draw(t-f.time);
            if(device.error)throw device.error;
            if(!temporal&&writes!==sample+1)throw Error("The capture did not receive a camera projection.");
            const commands=gpu.createCommandEncoder();
            if(sample===0)commands.clearBuffer(sum);
            commands.copyTextureToTexture({texture:context.getCurrentTexture()},{texture:input},[width,height]);
            const pass=commands.beginComputePass();
            pass.setPipeline(integrate);
            pass.setBindGroup(0,bindings);
            pass.dispatchWorkgroups(Math.ceil(width/8),Math.ceil(height/8));
            if(sample+1===samples){
                pass.setPipeline(resolveFrame);
                pass.dispatchWorkgroups(Math.ceil(width/8),Math.ceil(height/8));
            }
            pass.end();
            if(sample+1===samples)commands.copyBufferToBuffer(final,0,staging,0,count*4);
            gpu.queue.submit([commands.finish()]);
        }
        await staging.mapAsync(GPUMapMode.READ);
        const pixels=new Uint8Array(staging.getMappedRange()).slice();
        staging.unmap();
        if(device.error)throw device.error;
        return pixels;
    }
    return {e,draw:f.draw,step,duration,aspect:f.aspect,get time(){return f.time},renderAudio,captureFrame};
}

// node examples/dyson/master.mjs --join film.mp4 shot-{0..7}.mp4
// Discard each clip's AAC priming. Mux one continuous 32-second score from
// this checkout and copy the original video packets without another encode.
async function assemble(output,...clips){
    if(!output||clips.length<2||clips.length>8)throw Error("Supply an output MP4 followed by 2–8 segments in order.");
    function video(file){
        return JSON.parse(execFileSync("ffprobe",["-v","error","-select_streams","v:0","-show_entries",
            "stream=codec_name,width,height,pix_fmt,avg_frame_rate,time_base,nb_frames,duration,start_time",
            "-of","json",resolve(file)])).streams[0];
    }
    let duration=0,format,frames=0;
    for(const clip of clips){
        if(/[\n\r]/.test(clip))throw Error("Invalid segment filename");
        const {duration:seconds,nb_frames,start_time,...props}=video(clip);
        const key=JSON.stringify(props);
        if(props.codec_name!=="h264"||!Number.isInteger(seconds/4)||seconds<=0||!Number(nb_frames)||
           +start_time!==0||(format&&format!==key))throw Error("Incompatible or incomplete segment "+clip);
        duration+=Number(seconds);
        frames+=Number(nb_frames);
        format=key;
    }
    if(duration!==32)throw Error("Segments must span the 32-second film.");
    const source=readFileSync(new URL("./sound.js",import.meta.url),"utf8");
    const score=Function(source+"\nreturn createDysonSound();")();
    const {rate,left,right}=await score.renderAudio();
    score.dispose();
    if(left.length!==rate*duration||left.length!==right.length)throw Error("Unexpected score duration.");
    const audio=new Float32Array(2*left.length);
    for(let i=0;i<left.length;i++){audio[i*2]=left[i];audio[i*2+1]=right[i];}
    const dir=mkdtempSync(join(dirname(resolve(output)),".dyson-"));
    try{
        const list=join(dir,"list.txt"),movie=join(dir,"film.mp4");
        writeFileSync(list,clips.map(c=>"file '"+resolve(c).replaceAll("'","'\\''")+"'\n").join(""));
        execFileSync("ffmpeg",["-v","error","-nostdin","-f","concat","-safe","0","-i",list,
            "-f","f32le","-ar",String(rate),"-ac","2","-i","pipe:0","-map","0:v","-map","1:a",
            "-c:v","copy","-bsf:v","setts=pts=PTS-STARTPTS:dts=DTS-STARTPTS",
            "-c:a","aac","-b:a","256k","-movflags","+faststart",movie],{input:audio});
        const final=video(movie);
        if(+final.duration!==32||+final.nb_frames!==frames||+final.start_time!==0)throw Error("Incorrect output timestamps.");
        linkSync(movie,resolve(output));
        console.log(output,frames,"frames",duration,"seconds");
    }finally{rmSync(dir,{recursive:true,force:true});}
}
