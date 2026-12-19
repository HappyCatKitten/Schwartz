@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var linearFilter: sampler;
@vertex fn fullScreen(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let p = vec2f(f32((i<<1u)&2u),f32(i&2u));
    return vec4f(p*vec2f(2,-2)+vec2f(-1,1),0,1);
}
@fragment fn downsample(@builtin(position) p: vec4f) -> @location(0) vec4f {
    let uv = p.xy/max(vec2f(1),floor(vec2f(textureDimensions(source))*0.5));
    return textureSampleLevel(source,linearFilter,uv,0);
}
