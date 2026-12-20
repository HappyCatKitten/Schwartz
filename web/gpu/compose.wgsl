@group(0) @binding(13) var source: texture_2d<f32>;
@group(0) @binding(14) var linearFilter: sampler;

fn tap(uv: vec2f) -> vec3f {
    return textureSampleLevel(source, linearFilter, uv, 0).rgb;
}
fn contrastSignal(v: vec3f) -> f32 {
    // Limit sensitivity to individual bright samples on emissive lamps.
    let l = luminance(v);
    return sqrt(l/(1.0+l));
}
@fragment fn resolve(s: Screen) -> @location(0) vec4f {
    let center = textureLoad(source,vec2i(s.pos.xy),0);
// @if screen_effects
    return screenLight(s,center);
// @else
    if g.debug.x > 0.5 || g.options.x < 0.5 {return center;}
// @if taa
    if g.lens.z > 0.0 {return center;}
// @if upscale
    if any(g.outputGrid.zw != vec2f(0)) || any(abs(g.outputGrid.xy*g.size.xy-1.0)>vec2f(0.0001)) {return center;}
// @end
// @end
    // Edge-directed spatial filter in the HDR buffer. Keep the centre
    // pixel's distance for the lens pass and avoid smoothing flat interiors.
    let px = g.size.zw;
    let tl = contrastSignal(tap(s.uv-px));
    let tr = contrastSignal(tap(s.uv+vec2f(px.x,-px.y)));
    let bl = contrastSignal(tap(s.uv+vec2f(-px.x,px.y)));
    let br = contrastSignal(tap(s.uv+px));
    let mid = contrastSignal(center.rgb);
    let dark = min(mid,min(min(tl,tr),min(bl,br)));
    let bright = max(mid,max(max(tl,tr),max(bl,br)));
    let range = bright-dark;
    if range < max(0.035,0.12*bright) {return center;}
    let edge = vec2f((bl+br)-(tl+tr),(tl+bl)-(tr+br));
    let span = max(0.0078,0.03125*(tl+tr+bl+br));
    let v = clamp(edge/(min(abs(edge.x),abs(edge.y))+span),vec2f(-6),vec2f(6))*px;
    let inner = 0.5*(tap(s.uv-v/6.0)+tap(s.uv+v/6.0));
    let outer = 0.5*inner+0.25*(tap(s.uv-v*0.5)+tap(s.uv+v*0.5));
    let outside = contrastSignal(outer);
    let estimate = select(outer,inner,outside<dark || outside>bright);
    return vec4f(mix(center.rgb,estimate,0.85),center.a);
// @end
}

// @if bloom
@fragment fn brightPass(s: Screen) -> @location(0) vec4f {
    let px = 1.0/vec2f(textureDimensions(source));
    var sum = vec3f(0);
    for(var i=0u;i<4u;i++){
        let delta = vec2f(f32(i&1u),f32(i>>1u))*2.0-1.0;
        let c = max(vec3f(0),tap(s.uv+px*delta));
        let peak = max(max(c.x,c.y),c.z);
        let knee=clamp(peak-0.69,0.0,0.84);
        let energy=max(peak-1.11,knee*knee/1.68);
        sum+=c*(0.25*energy/max(peak,0.0001));
    }
    return vec4f(sum,1);
}
fn gaussian(uv: vec2f, direction: vec2f) -> vec4f {
    let delta = direction / vec2f(textureDimensions(source));
    let pairs = array<vec2f,4>(vec2f(1.451629,0.245817),vec2f(3.388677,0.131413),
        vec2f(5.329232,0.042538),vec2f(7.274791,0.008328));
    var c=tap(uv)*0.143808;
    for(var i=0u;i<4u;i++){
        let shift=delta*pairs[i].x;
        c+=(tap(uv+shift)+tap(uv-shift))*pairs[i].y;
    }
    return vec4f(c,1);
}
@fragment fn blurX(s: Screen) -> @location(0) vec4f {return gaussian(s.uv,vec2f(1,0));}
@fragment fn blurY(s: Screen) -> @location(0) vec4f {return gaussian(s.uv,vec2f(0,1));}
// @end
