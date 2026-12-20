// The overlay reuses the frame and opaque depth of the immediately preceding
// presentation. Both renderers consume the same fixed-step axle history.
function createSpray(engine){
    const d=engine.device,gl=d?.gl,present=d?.programs?.[9];
    const unit=present?.samplers?.indexOf(9)??-1;
    const skip={draw(){},advance(){},reset(){},dispose(){}};
    if(engine.actors[5]?.[0]!==49006||engine.actors[6]?.[0]!==49007)return skip;
    const renderer=d?.gpu?gpuSpray(d):gl&&unit>=0?glSpray(gl,present,unit):null;
    if(!renderer)return skip;
    const track=new Float32Array(18*4),now=new Float32Array(4),last=new Float32Array(4);
    let elapsed=0,carry=0,active=0,primed=false,disposed=false;
    // Seeking a still can replay the axle history without any GPU commands.
    function advance(dt,kmh,wet01){
        if(disposed||engine.disposed)return;
        if(!(kmh>5&&wet01>0)||engine.debug){primed=false;return;}
        const left=engine.actors[5],right=engine.actors[6];
        now[0]=(left[3]+right[3])*.5;now[1]=(left[5]+right[5])*.5;
        now[2]=(right[3]-left[3])*.5;now[3]=(right[5]-left[5])*.5;
        dt=Number.isFinite(dt)?Math.max(0,dt):0;
        if(!primed||dt>.2||Math.hypot(now[0]-last[0],now[1]-last[1])>1.5+kmh*dt*.5){
            for(let i=0;i<track.length;i+=4)track.set(now,i);
            last.set(now);carry=active=0;primed=true;return;
        }
        // Fixed 20 ms samples keep lane changes coherent at any frame rate.
        carry+=dt;
        while(carry>=.02){
            carry-=.02;
            track.copyWithin(4,0,track.length-4);
            for(let i=0;i<4;i++)track[i]=now[i]+(last[i]-now[i])*carry/dt;
        }
        last.set(now);
        elapsed+=dt;active=Math.min(.35,active+dt);
        return active>0;
    }
    function draw(dt,kmh,wet01){
        if(!advance(dt,kmh,wet01))return;
        const left=engine.actors[5],right=engine.actors[6];
        const speed=Math.min(1,(kmh-5)/100);
        const wet=Math.min(1,wet01)*Math.sqrt(speed);
        renderer.draw(track,now,(left[4]+right[4])*.5-.344,wet,elapsed,carry,speed,active,
            Math.min(1,engine.actors[2][17]*.32));
    }
    function reset(){primed=false;elapsed=active=carry=0;}
    return {draw,advance,reset,dispose(){if(!disposed)renderer.dispose();disposed=true;}};
}

// Its vertexless VAO, frame matrices and sampled scene depth are still bound.
function glSpray(gl,present,unit){
    const program=gl.createProgram();
    function shader(type,source){
        const object=gl.createShader(type);
        gl.shaderSource(object,"#version 300 es\nprecision highp float;\n"+
            "layout(std140) uniform Pose {mat4 clip;mat4 world;};\n"+
            "uniform vec4 image;\n"+source);
        gl.compileShader(object);
        gl.attachShader(program,object);
        gl.deleteShader(object);
    }
    shader(gl.VERTEX_SHADER,`
        uniform vec4 trail[18];
        uniform vec4 axle,clock;
        uniform float lamp;
        out vec2 local;
        flat out vec4 light;
        flat out float feather;
        vec4 hash(float id){
            vec4 r=fract((id+1.23)*vec4(.1031,.11369,.13787,.1099));
            r+=dot(r,r.wzxy+33.33);
            return fract((r.xxyz+r.yzzw)*r.zywx);
        }
        void main(){
            int id=gl_InstanceID;
            bool mist=id<112;
            float side=(id&1)==0?-1.:1.;
            vec4 r=hash(float(id));
            vec4 j=hash(float(id)+843.);
            float life=mix(.16,.33,r.z);
            float t=fract(clock.x/life+j.z);
            float age=t*life;
            // Advect each emission along the recent tyre track, retaining
            // some forward momentum as the droplets leave the contact patch.
            float lag=age*(.39+.48*j.x);
            float tick=max(0.,lag-clock.y)*50.;
            int a=int(tick);
            vec4 pose=mix(trail[a],trail[a+1],fract(tick));
            if(lag<clock.y)pose=mix(axle,trail[0],lag/clock.y);
            vec2 right=normalize(pose.zw),back=vec2(-right.y,right.x);
            float speed=clock.z;
            float spread=.17*(r.x-.5)+age*(2.5*r.x-.46)*speed;
            vec2 xz=pose.xy+(pose.zw+right*spread)*side+back*(.16+age*.63);
            float lift=mix(.74,3.55,r.y)*(.58+.42*speed);
            float h=.025+age*(lift-(mist?2.8:4.905)*age);
            vec3 p=vec3(xz.x,image.z+h,xz.y);
            vec4 q=clip*vec4(p,1.);
            local=vec2(gl_VertexID&1,gl_VertexID>>1)*2.-1.;
            if(q.w<.35||age>clock.w||h<0.){gl_Position=vec4(3.,3.,1.,1.);return;}
            float fade=smoothstep(.04,.18,t)*(1.-smoothstep(.42,1.,t))
                *smoothstep(.35,1.15,q.w)*smoothstep(0.,.09,h)*image.w;
            float pixels=length(vec3(clip[0].y,clip[1].y,clip[2].y))*.5*image.y/q.w;
            float tail=(1.-smoothstep(.05,.24,lag))*lamp;
            vec3 tint=mix(vec3(.48,.66,.82),vec3(1.,.22,.14),tail*.74);
            vec2 delta;
            if(mist){
                float size=clamp((.054+age*(.69+.66*j.w))*pixels,1.,image.y*.13);
                delta=local*size*vec2(1.3,1.);
                light=vec4(tint,fade*(.045+.038*r.w));
                feather=5.;
            }else{
                vec4 v=clip*vec4(back.x*speed*12.,lift-9.81*age,back.y*speed*12.,0.);
                vec2 flow=(v.xy-q.xy*v.w/q.w)*image.xy*.5/q.w;
                float lengthPx=length(flow);
                vec2 axis=lengthPx>.001?flow/lengthPx:vec2(0.,1.);
                float size=clamp(pixels*(.002+.003*r.w),.63,1.65);
                delta=axis*local.x*(size+min(5.,lengthPx*.0024))
                      +vec2(-axis.y,axis.x)*local.y*size;
                light=vec4(mix(tint,vec3(.91,.97,1.),j.y*.56),fade*(.11+.38*j.w*j.w));
                feather=23.;
            }
            q.xy+=delta*(2./image.xy)*q.w;
            gl_Position=q;
        }`);
    shader(gl.FRAGMENT_SHADER,`
        in vec2 local;
        flat in vec4 light;
        flat in float feather;
        uniform highp sampler2D depth;
        out vec4 color;
        void main(){
            float radial=max(0.,1.-dot(local,local));
            if(radial==0.)discard;
            vec2 uv=gl_FragCoord.xy/image.xy;
            float z=texture(depth,uv).r;
            vec4 point=world*vec4(vec3(uv,z)*2.-1.,1.);
            float gap=1./max(1.e-6,point.w)-1./gl_FragCoord.w;
            float a=light.a*radial*radial*clamp(gap*feather,0.,1.);
            color=vec4(light.rgb*a,a);
        }`);
    gl.linkProgram(program);
    if(!gl.getProgramParameter(program,gl.LINK_STATUS)){
        console.warn("Tyre spray unavailable",gl.getProgramInfoLog(program));
        gl.deleteProgram(program);return null;
    }
    gl.uniformBlockBinding(program,gl.getUniformBlockIndex(program,"Pose"),0);
    const loc=name=>gl.getUniformLocation(program,name);
    const u={trail:loc("trail[0]"),axle:loc("axle"),image:loc("image"),
        clock:loc("clock"),depth:loc("depth"),lamp:loc("lamp")};
    function draw(track,now,ground,wet,elapsed,carry,speed,active,lamp){
        const src=gl.getParameter(gl.BLEND_SRC_RGB),dst=gl.getParameter(gl.BLEND_DST_RGB);
        const sa=gl.getParameter(gl.BLEND_SRC_ALPHA),da=gl.getParameter(gl.BLEND_DST_ALPHA);
        gl.useProgram(program);
        gl.uniform4fv(u.trail,track);gl.uniform4fv(u.axle,now);
        gl.uniform4f(u.image,gl.drawingBufferWidth,gl.drawingBufferHeight,ground,wet);
        gl.uniform4f(u.clock,elapsed,carry,speed,active);
        gl.uniform1i(u.depth,unit);gl.uniform1f(u.lamp,lamp);
        gl.enable(gl.BLEND);
        gl.blendFuncSeparate(gl.ONE,gl.ONE_MINUS_SRC_ALPHA,gl.ZERO,gl.ONE);
        gl.drawArraysInstanced(gl.TRIANGLE_STRIP,0,4,512);
        gl.disable(gl.BLEND);
        gl.blendFuncSeparate(src,dst,sa,da);
        gl.useProgram(present.handle);
    }
    return {draw,dispose(){gl.deleteProgram(program);}};
}

function gpuSpray(d){
    const gpu=d.gpu;
    const module=gpu.createShaderModule({label:"Tyre spray",code:`
        struct Pose {clip:mat4x4f,world:mat4x4f}
        struct Spray {
            trail:array<vec4f,18>,
            axle:vec4f,
            image:vec4f,
            timing:vec4f,
            lamp:vec4f,
        }
        @group(0) @binding(0) var<uniform> pose:Pose;
        @group(0) @binding(1) var<uniform> spray:Spray;
        @group(0) @binding(2) var depth:texture_depth_2d;
        struct Ray {
            @builtin(position) pos:vec4f,
            @location(0) local:vec2f,
            @location(1) @interpolate(flat) light:vec4f,
            @location(2) @interpolate(flat) feather:f32,
        }
        fn hash(id:f32)->vec4f{
            var r=fract((id+1.23)*vec4f(.1031,.11369,.13787,.1099));
            r+=vec4f(dot(r,r.wzxy+33.33));
            return fract((r.xxyz+r.yzzw)*r.zywx);
        }
        @vertex fn droplet(@builtin(vertex_index) vertex:u32,@builtin(instance_index) id:u32)->Ray{
            var out:Ray;
            let mist=id<112u;
            let side=select(-1.,1.,(id&1u)!=0u);
            let r=hash(f32(id));
            let j=hash(f32(id)+843.);
            let clock=spray.timing;
            let image=spray.image;
            let life=mix(.16,.33,r.z);
            let t=fract(clock.x/life+j.z);
            let age=t*life;
            let lag=age*(.39+.48*j.x);
            let tick=max(0.,lag-clock.y)*50.;
            let a=u32(tick);
            var axle=mix(spray.trail[a],spray.trail[a+1u],fract(tick));
            if(lag<clock.y){axle=mix(spray.axle,spray.trail[0],lag/clock.y);}
            let right=normalize(axle.zw);
            let back=vec2f(-right.y,right.x);
            let speed=clock.z;
            let spread=.17*(r.x-.5)+age*(2.5*r.x-.46)*speed;
            let xz=axle.xy+(axle.zw+right*spread)*side+back*(.16+age*.63);
            let lift=mix(.74,3.55,r.y)*(.58+.42*speed);
            let h=.025+age*(lift-select(4.905,2.8,mist)*age);
            let q=pose.clip*vec4f(xz.x,image.z+h,xz.y,1.);
            let local=vec2f(f32(vertex&1u),f32(vertex>>1u))*2.-1.;
            out.local=local;
            if(q.w<.35||age>clock.w||h<0.){out.pos=vec4f(3.,3.,1.,1.);return out;}
            let fade=smoothstep(.04,.18,t)*(1.-smoothstep(.42,1.,t))
                *smoothstep(.35,1.15,q.w)*smoothstep(0.,.09,h)*image.w;
            let pixels=length(vec3f(pose.clip[0].y,pose.clip[1].y,pose.clip[2].y))*.5*image.y/q.w;
            let tail=(1.-smoothstep(.05,.24,lag))*spray.lamp.x;
            let tint=mix(vec3f(.48,.66,.82),vec3f(1.,.22,.14),tail*.74);
            var delta:vec2f;
            if(mist){
                let size=clamp((.054+age*(.69+.66*j.w))*pixels,1.,image.y*.13);
                delta=local*size*vec2f(1.3,1.);
                out.light=vec4f(tint,fade*(.045+.038*r.w));
                out.feather=5.;
            }else{
                let v=pose.clip*vec4f(back.x*speed*12.,lift-9.81*age,back.y*speed*12.,0.);
                let flow=(v.xy-q.xy*v.w/q.w)*image.xy*.5/q.w;
                let lengthPx=length(flow);
                let axis=select(vec2f(0.,1.),flow/max(.001,lengthPx),lengthPx>.001);
                let size=clamp(pixels*(.002+.003*r.w),.63,1.65);
                delta=axis*local.x*(size+min(5.,lengthPx*.0024))
                      +vec2f(-axis.y,axis.x)*local.y*size;
                out.light=vec4f(mix(tint,vec3f(.91,.97,1.),j.y*.56),fade*(.11+.38*j.w*j.w));
                out.feather=23.;
            }
            out.pos=vec4f(q.xy+delta*(2./image.xy)*q.w,(q.z+q.w)*.5,q.w);
            return out;
        }
        @fragment fn shade(ray:Ray)->@location(0) vec4f{
            let radial=max(0.,1.-dot(ray.local,ray.local));
            if(radial==0.){discard;}
            let uv=ray.pos.xy/spray.image.xy;
            let z=textureLoad(depth,vec2i(uv*vec2f(textureDimensions(depth))),0);
            let point=pose.world*vec4f(uv*vec2f(2.,-2.)+vec2f(-1.,1.),z*2.-1.,1.);
            let gap=1./max(1.e-6,point.w)-1./ray.pos.w;
            let a=ray.light.a*radial*radial*clamp(gap*ray.feather,0.,1.);
            return vec4f(ray.light.rgb*a,a);
        }`});
    const pipeline=gpu.createRenderPipeline({label:"Tyre spray",layout:"auto",
        vertex:{module,entryPoint:"droplet"},primitive:{topology:"triangle-strip"},
        fragment:{module,entryPoint:"shade",targets:[{format:d.format,blend:{
            color:{srcFactor:"one",dstFactor:"one-minus-src-alpha"},
            alpha:{srcFactor:"zero",dstFactor:"one"}}}]}});
    const values=new Float32Array(22*4);
    const buffer=gpu.createBuffer({label:"Tyre track",size:values.byteLength,
        usage:GPUBufferUsage.UNIFORM|GPUBufferUsage.COPY_DST});
    let group,frame,depth;
    function draw(track,now,ground,wet,elapsed,carry,speed,active,lamp){
        const target=d.context.getCurrentTexture();
        // Recreate bindings after changing render scale, resolution or device buffers.
        if(frame!==d.globals||depth!==d.textures[9].view){
            frame=d.globals;depth=d.textures[9].view;
            group=gpu.createBindGroup({layout:pipeline.getBindGroupLayout(0),entries:[
                {binding:0,resource:{buffer:frame,size:128}},
                {binding:1,resource:{buffer}},{binding:2,resource:depth}]});
        }
        values.set(track);values.set(now,72);
        values[76]=target.width;values[77]=target.height;values[78]=ground;values[79]=wet;
        values[80]=elapsed;values[81]=carry;values[82]=speed;values[83]=active;values[84]=lamp;
        gpu.queue.writeBuffer(buffer,0,values);
        const encoder=gpu.createCommandEncoder();
        const pass=encoder.beginRenderPass({label:"Tyre spray",colorAttachments:[
            {view:target.createView(),loadOp:"load",storeOp:"store"}]});
        pass.setPipeline(pipeline);pass.setBindGroup(0,group);
        pass.draw(4,512);pass.end();
        gpu.queue.submit([encoder.finish()]);
    }
    return {draw,dispose(){group=frame=depth=null;buffer.destroy();}};
}
