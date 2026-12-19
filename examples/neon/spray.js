// Call once immediately after the final WebGL 2 presentation pass. Its
// vertexless VAO, frame matrices and sampled scene depth are still bound.
function createSpray(engine){
    const d=engine.device,gl=d?.gl,present=d?.programs?.[9];
    const unit=present?.samplers?.indexOf(9)??-1;
    const skip={draw(){},dispose(){}};
    if(!gl||unit<0||engine.actors[5]?.[0]!==49006||engine.actors[6]?.[0]!==49007)return skip;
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
        gl.deleteProgram(program);return skip;
    }
    gl.uniformBlockBinding(program,gl.getUniformBlockIndex(program,"Pose"),0);
    const loc=name=>gl.getUniformLocation(program,name);
    const u={trail:loc("trail[0]"),axle:loc("axle"),image:loc("image"),
        clock:loc("clock"),depth:loc("depth"),lamp:loc("lamp")};
    const track=new Float32Array(18*4),now=new Float32Array(4),last=new Float32Array(4);
    let elapsed=0,carry=0,active=0,primed=false,disposed=false;
    function draw(dt,kmh,wet01){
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
        if(!active)return;
        const speed=Math.min(1,(kmh-5)/100);
        const wet=Math.min(1,wet01)*Math.sqrt(speed);
        const src=gl.getParameter(gl.BLEND_SRC_RGB),dst=gl.getParameter(gl.BLEND_DST_RGB);
        const sa=gl.getParameter(gl.BLEND_SRC_ALPHA),da=gl.getParameter(gl.BLEND_DST_ALPHA);
        gl.useProgram(program);
        gl.uniform4fv(u.trail,track);gl.uniform4fv(u.axle,now);
        gl.uniform4f(u.image,gl.drawingBufferWidth,gl.drawingBufferHeight,(left[4]+right[4])*.5-.344,wet);
        gl.uniform4f(u.clock,elapsed,carry,speed,active);
        gl.uniform1i(u.depth,unit);gl.uniform1f(u.lamp,Math.min(1,engine.actors[2][17]*.32));
        gl.enable(gl.BLEND);
        gl.blendFuncSeparate(gl.ONE,gl.ONE_MINUS_SRC_ALPHA,gl.ZERO,gl.ONE);
        gl.drawArraysInstanced(gl.TRIANGLE_STRIP,0,4,512);
        gl.disable(gl.BLEND);
        gl.blendFuncSeparate(src,dst,sa,da);
        gl.useProgram(present.handle);
    }
    return {draw,dispose(){if(!disposed)gl.deleteProgram(program);disposed=true;}};
}
