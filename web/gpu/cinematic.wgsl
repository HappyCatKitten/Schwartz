// The resolved image uses a stable pixel grid, while actor IDs and the
// inverse camera still refer to the current frame's jittered render size.
@group(0) @binding(7) var horizontal: texture_2d<f32>;

fn shutter(s: Screen, center: vec4f, dist: f32, px: vec2f) -> vec3f {
    var spread=vec2f(0);
    if g.lens.z>0.0 {
        let uv=s.uv-g.outputGrid.zw*vec2f(1,-1);
        var p=g.eye.xyz + dist*safeUnit(reconstruct(uv,0.98)-g.eye.xyz);
        let label=u32(textureLoad(ids,pixel(uv),0).a*255.0+0.5);
        if label>=3u && label<=194u && (g.lake.z<0.5 || abs(p.y-g.lake.x)>0.02) {
            let i=3u*(label-3u);
            let world=vec4f(p,1);
            p=vec3f(dot(g.motion[i],world),dot(g.motion[i+1u],world),dot(g.motion[i+2u],world));
        }
        let old=g.previous*vec4f(p,1);
        if old.w>0.0 {spread=(old.xy*vec2f(0.5,-0.5)/old.w+0.5-s.uv)*0.44;}
    }
// @if supersample
    let dense=g.size.x*px.x>1.001;
    // A longer effective shutter on fast surfaces integrates the gap
    // between adjacent frames. Leave stationary and in-focus detail intact.
    if dense {spread*=mix(1.5,2.05,smoothstep(1.5,4.0,length(spread/px)));}
// @end
    let travel=length(spread/px);
    spread*=min(1.0,0.026/max(1.e-6,length(spread)));
    let radius=clamp(g.focus.y*abs(1.0-g.focus.x/max(0.35,dist)),0.0,16.0);
    if travel+radius<0.6 {return center.rgb;}
    var sum=center.rgb;
    var weight=1.0;
    let frag=vec2f(s.pos.x,f32(textureDimensions(image).y)-s.pos.y);
    let angle=fract(52.982*fract(dot(frag,vec2f(0.06711056,0.00583715))));
    var phase=vec2f(cos(6.2831853*angle),sin(6.2831853*angle));
    for(var i=0u;i<20u;i++){
        let t=(f32(i)+angle)*0.05;
        let r=sqrt(fract(t*7.0+0.23));
        let shift=phase*(r*radius)*px*vec2f(0.84,-1.08)+spread*(t-0.5);
        let sample=at(s.uv+shift);
        let w=mix(1.0,0.022,smoothstep(0.005,0.04,abs(sample.a-center.a)));
        sum+=w*sample.rgb;
        weight+=w;
        phase=mat2x2f(vec2f(-0.73737,0.67549),vec2f(-0.67549,-0.73737))*phase;
    }
// @if supersample
    if dense {return mix(center.rgb,sum/weight,smoothstep(0.6,1.35,travel+radius));}
// @end
    return sum/weight;
}

fn streak(uv: vec2f) -> vec3f {
    let spacing=min(0.0072,4.0/f32(textureDimensions(horizontal).x));
    var beam=textureSampleLevel(horizontal,linearFilter,uv,0).rgb;
    var total=1.0;
    for(var i=1u;i<=11u;i++){
        let x=f32(i);
        let amount=exp2(-0.063*x*x);
        let dx=vec2f(x*spacing,0);
        let left=textureSampleLevel(horizontal,linearFilter,uv-dx,0).rgb*step(dx.x,uv.x);
        let right=textureSampleLevel(horizontal,linearFilter,uv+dx,0).rgb*step(dx.x,1.0-uv.x);
        beam+=(left+right)*amount;
        total+=2.0*amount;
    }
// @if stellar
    if g.star.w>0.0 {
        var blue=vec3f(0);
        for(var i=1u;i<=12u;i++){
            let d=vec2f(f32(i)*0.011,0);
            let a=textureSampleLevel(halo,linearFilter,uv-d,0).rgb*step(d.x,uv.x);
            let b=textureSampleLevel(halo,linearFilter,uv+d,0).rgb*step(d.x,1.0-uv.x);
            let hot=max(vec3f(0),a+b-vec3f(1));
            blue+=hot*max(0.0,hot.b-hot.r)*(0.043-0.003*f32(i));
        }
        beam+=min(blue,vec3f(1.1))*vec3f(0.39,0.75,1.1)*total;
    }
// @end
    return beam/total*vec3f(0.22,0.27,0.36);
}
