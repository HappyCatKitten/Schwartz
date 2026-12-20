// Cosine-weighted visibility on paired half-circles through the view vector.
@group(0) @binding(62) var horizons: texture_2d<f32>;

// The receiver tangent defines the unobstructed horizon. An isolated sample
// can only close part of the arc unless adjacent samples support its depth.
fn traceArc(pixel: vec2i, dir: vec2f, p: vec3f, n: vec3f, v: vec3f, edge: f32,
            footprint: f32, seed: f32, taps: i32) -> f32 {
    let radius=g.horizon.x;
    let span=clamp(radius/footprint,1.0,144.0);
    var peak=0.0;
    var run=0.0;
    var first=0.0;
    var lastDepth=0.0;
    var lastSize=0.0;
    var previous=pixel;
    for(var j=0;j<taps;j++){
        let t=(f32(j)+seed)/f32(taps);
        let offset=1.0+(span-1.0)*t*t*(0.45+0.55*t);
        let q=pixel+vec2i(round(dir*offset));
        if any(q<vec2i(0))||any(q>=vec2i(g.size.xy)) {break;}
        if all(q==previous) {continue;}
        previous=q;
        let z=textureLoad(depthTex,q,0);
        let delta=reconstruct((vec2f(q)+0.5)*g.size.zw,z)-p;
        // Locate an abrupt rise halfway between taps in the projected plane.
        let depth=dot(v,delta);
        let tEdge=select(1.0,0.5+0.5*lastSize/offset,depth>lastDepth+g.horizon.z*0.5);
        let d2=max(mix(depth*depth,dot(delta,delta),tEdge*tEdge),1.e-9);
        let inv=inverseSqrt(d2);
        let rise=dot(n,delta)*inv;
        let cosine=clamp(depth*inv,-1.0,1.0);
        let falloff=sqrt(saturate(1.0-d2/(radius*radius)));
        let weight=smoothstep(0.018,0.09,rise)*falloff;
        let candidate=max(0.0,cosine-edge)*weight;
        let support=saturate(g.horizon.z/max(g.horizon.z,depth));
        // Promote a silhouette only when a coherent depth range supports it.
        if candidate<=0.0 || run<=0.0 || abs(lastDepth-depth)>g.horizon.z+1.6*footprint*(offset-lastSize) {
            first=offset;
            run=candidate;
        }else{ run=max(run,candidate); }
        let extent=footprint*(offset-first)/max(depth,g.horizon.z);
        peak=max(peak,run*mix(support,1.0,smoothstep(0.04,0.18,extent)));
        lastDepth=depth;
        lastSize=offset;
    }
    return min(1.0,edge+peak);
}

@fragment fn horizonAO(s: Screen) -> @location(0) vec4f {
    // Match the lower-left slice pattern and depth phase used by GLSL.
    let at=vec2i(vec2f(s.pos.x*g.horizon.w,g.size.y-s.pos.y*g.horizon.w));
    let pixel=vec2i(at.x,i32(g.size.y)-1-at.y);
    let z=textureLoad(depthTex,pixel,0);
    if z>=0.9999999 {return vec4f(0);}
    let n=unpackNormal(textureLoad(normalTex,pixel,0).rg);
    let p=reconstruct((vec2f(pixel)+0.5)*g.size.zw,z);
    let v=safeUnit(g.eye.xyz-p);
    let nv=max(0.0001,dot(n,v));
    let clipW=(g.clip*vec4f(p,1)).w;
    let phase=f32((at.x*773+at.y*583)&1023)/1024.0;
    let seed=0.19+0.56*fract(phase*4.137);
    let slices=select(select(2,4,g.options.x>=2.0),5,g.options.x>=3.0);
    let taps=select(select(4,5,g.options.x>=2.0),6,g.options.x>=3.0);
    var blockedMoment=vec3f(0);
    var total=0.0;
    var blocked=0.0;
    for(var i=0;i<slices;i++){
        let angle=PI*(f32(i)+phase)/f32(slices);
        let dir=vec2f(cos(angle),sin(angle));
        var plane=(g.world[0].xyz*dir.x*g.size.z+g.world[1].xyz*dir.y*g.size.w)*(2.0*clipW);
        plane-=v*dot(plane,v);
        let footprint=max(1.e-6,length(plane));
        let tangent=plane/footprint;
        let nt=dot(tangent,n);
        let lengthN=sqrt(nv*nv+nt*nt);
        let s0=nv/lengthN;
        for(var side=0;side<2;side++){
            let signT=select(1.0,-1.0,side==1);
            let along=nt*signT;
            let c0=clamp(-along/lengthN,-1.0,1.0);
            let a0=acos(c0);
            total+=0.5*(nv+along*a0);
            let c=traceArc(pixel,dir*vec2f(1,-1)*signT,p,n,v,c0,footprint,seed,taps);
            if c<=c0 {continue;}
            let sine=sqrt(max(0.0,1.0-c*c));
            // Integrate the cosine-weighted arc and its first moment.
            blocked+=0.5*(nv*c*c+along*(a0-acos(c)+sine*c));
            let dc=c*c*c-c0*c0*c0;
            let ds=s0*s0*s0-sine*sine*sine;
            blockedMoment+=v*(nv*dc+along*ds)+
                tangent*signT*(nv*ds+along*(3.0*(c-c0)-dc));
        }
    }
    total=max(total,0.001);
    let occlusion=saturate(blocked/total);
    let bent=safeUnit(n*(2.0*total+0.001)-blockedMoment);
    // Two digits of occlusion, with zero alpha reserved for the sky.
    let hi=occlusion*255.0;
    return vec4f(packNormal(bent),floor(hi)/255.0,(1.0+254.0*fract(hi))/255.0);
}

// Compare planes, not raw depth differences, at grazing angles. Full
// resolution uses a five-tap cross and half resolution four bilinear taps.
fn horizonFilter(uv: vec2f, p: vec3f, n: vec3f) -> vec4f {
    let stepPx=i32(g.horizon.w);
    let phase=vec2i(stepPx/2,0);
    let grid=(uv*g.size.xy-vec2f(phase)-0.5)/f32(stepPx);
    let origin=vec2i(floor(grid+0.0001));
    let f=fract(grid+0.0001);
    let tolerance=0.0025+0.0018*length(p-g.eye.xyz);
    var sum=0.0;
    var result=vec4f(0);
    let crossTaps=array<vec2i,5>(vec2i(0),vec2i(1,0),vec2i(-1,0),vec2i(0,-1),vec2i(0,1));
    for(var i=0;i<5;i++){
        var d=vec2i(i&1,(i>>1)&1);
        let blend=mix(1.0-f,f,vec2f(d));
        var w=blend.x*blend.y;
        if stepPx==1 {
            d=crossTaps[i];
            w=select(0.145,0.42,i==0);
        }else if i==4 {break;}
        let cell=origin+d;
        if any(cell<vec2i(0))||any(cell>=vec2i(textureDimensions(horizons))) {continue;}
        let tap=textureLoad(horizons,cell,0);
        if tap.w==0.0 {continue;}
        let at=cell*stepPx+phase;
        let q=reconstruct((vec2f(at)+0.5)*g.size.zw,textureLoad(depthTex,at,0));
        let m=unpackNormal(textureLoad(normalTex,at,0).rg);
        w*=smoothstep(0.65,0.97,dot(n,m))/(1.0+square(dot(n,q-p)/tolerance));
        let amount=tap.z+(255.0*tap.w-1.0)/(254.0*255.0);
        result+=vec4f(unpackNormal(tap.xy),amount)*w;
        sum+=w;
    }
    if sum<=0.001 {return vec4f(n,0);}
    return vec4f(safeUnit(result.xyz),result.w/max(sum,0.24));
}

fn horizonTerms(field: vec4f, n: vec3f, view: vec3f, rough: f32, material: f32) -> vec2f {
    let amount=saturate(field.w*g.horizon.y);
    let diffuse=1.0-amount*material;
    // Bent visibility cone for narrow lobes, diffuse limit for rough ones.
    let alignment=dot(reflect(-view,n),field.xyz);
    let blur=0.08+0.64*rough;
    let cone=smoothstep(sqrt(field.w)-blur,sqrt(field.w)+blur,alignment);
    let specular=1.0-(1.0-cone)*smoothstep(0.0,0.42,amount)*material;
    return vec2f(diffuse,mix(specular,diffuse,smoothstep(0.20,0.80,rough)));
}
