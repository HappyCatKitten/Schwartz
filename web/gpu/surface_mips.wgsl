// Mount-time passes. Each input is a single layer, single mip 2D view.
// Reading an sRGB view and writing an sRGB attachment averages linear RGB.
@group(0) @binding(1) var parentLevel: texture_2d<f32>;
@group(0) @binding(2) var linearSampler: sampler;

@fragment fn surfaceAverage(v: Screen) -> @location(0) vec4f {
    return textureSampleLevel(parentLevel,linearSampler,v.uv,0.0);
}
@fragment fn surfaceNormalMip(v: Screen) -> @location(0) vec4f {
    let size = textureDimensions(parentLevel);
    let span = vec2f(size)/vec2f(max(size/2u,vec2u(1)));
    let lo = floor(v.pos.xy)*span;
    let hi = lo+span;
    let start = vec2u(lo);
    var normal = vec3f(0);
    var width2 = 0.0;
    var metal = 0.0;
    // Include fractional edges for odd-sized and one-texel-wide parents.
    for(var y=0u;y<3u;y++){
        if start.y+y>=size.y || f32(start.y+y)>=hi.y {break;}
        for(var x=0u;x<3u;x++){
            let p = start+vec2u(x,y);
            if p.x>=size.x || f32(p.x)>=hi.x {break;}
            let area = min(hi,vec2f(p)+1.0)-max(lo,vec2f(p));
            let weight = area.x*area.y/(span.x*span.y);
            let value = textureLoad(parentLevel,p,0);
            let xy = value.xy*2.0-1.0;
            normal += normalize(vec3f(xy,sqrt(max(1.e-6,1.0-dot(xy,xy)))))*weight;
            let alpha = value.z*value.z;
            width2 += weight*alpha*alpha;
            metal += weight*value.w;
        }
    }
    // Split unresolved normal variance over two axes, as in normalSpread.
    let variance = max(0.0,1.0-dot(normal,normal));
    let r = sqrt(sqrt(min(1.0,width2+0.5*variance)));
    return vec4f(0.5*normalize(normal).xy+0.5,r,metal);
}
// @if canopy
@group(0) @binding(3) var<uniform> correction: vec4f;
@fragment fn surfaceCorrect(v: Screen) -> @location(0) vec4f {
    var value = textureLoad(parentLevel,vec2i(v.pos.xy),0);
    if correction.w>0.0 { value.b = pow(value.b,correction.y)*correction.z; }
    value.a *= correction.x;
    return value;
}
// @end
