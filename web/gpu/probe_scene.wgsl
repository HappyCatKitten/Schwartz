// Six independently refreshed perspective views. The Rust visibility list
// excludes the marked actor and its siblings. Capture only static geometry
// using vertex colors, sunlight and emission to bound the per-face cost.
@group(0) @binding(81) var<uniform> captureFace: u32;

struct FaceVertex {
    @builtin(position) position: vec4f,
    @location(0) relative: vec3f,
    @location(1) normal: vec3f,
    @location(2) tint: vec3f,
    @location(3) @interpolate(flat) glow: f32,
}
@vertex fn probeVertex(v: Vertex) -> FaceVertex {
    let p = vec4f(v.position,1);
    let world = vec3f(dot(v.r0,p), dot(v.r1,p), dot(v.r2,p));
    let cofactors = mat3x3f(cross(v.r1.xyz,v.r2.xyz),cross(v.r2.xyz,v.r0.xyz),cross(v.r0.xyz,v.r1.xyz));
    let n = safeUnit(v.normal*cofactors);
    let style = v.tint.w;
    let painted = style==0.0 || style==4.0 || style==6.0 || style==8.0;
    let tint = v.tint.rgb*select(vec3f(1),v.tintID.rgb,painted);
    let glow = select(0.0,v.surface.z,style==0.0 || style==3.0 || style==4.0);
    let eye = g.probeFaces[captureFace];
    let d = world-eye.xyz;
    var q: vec3f;
    switch captureFace {
        case 0u: {q = d.zyx;}
        case 1u: {q = vec3f(-d.z,d.y,-d.x);}
        case 2u: {q = d.xzy;}
        case 3u: {q = vec3f(d.x,-d.z,-d.y);}
        case 4u: {q = vec3f(-d.x,d.y,d.z);}
        default: {q = vec3f(d.xy,-d.z);}
    }
    // The per-face scale reserves a two-texel overscan. Retain the atlas
    // orientation of the GL texture and convert the clip depth to [0,w].
    let z = (64.05*q.z-6.4)/63.95;
    let clip = vec4f(q.xy*vec2f(eye.w,-eye.w),0.5*(q.z+z),q.z);
    return FaceVertex(clip,d,n,tint,glow);
}
@fragment fn probeColor(v: FaceVertex) -> @location(0) vec4f {
    let n = safeUnit(v.normal);
    let diffuse = linearize(saturate(v.tint));
    let day = smoothstep(-0.2,0.18,g.sun.y);
    let sky = mix(vec3f(0.029,0.05,0.118),vec3f(0.39,0.5,0.75),day)*g.sunlight.w;
    let sun = g.sunlight.rgb*g.sun.w*saturate(dot(n,g.sun.xyz))/3.14159265;
    let d = length(v.relative);
    let lit = diffuse*(sky*(0.78+0.45*n.y)+sun+1.52*v.glow)/(1.0+0.0011*d*d);
    return vec4f(log2(1.0+lit)*0.25,clamp(d/64.0,1.0/255.0,1.0));
}

// A full-screen triangle clipped to the selected tile clears both color and
// depth, including when a previously occupied direction becomes empty.
@vertex fn clearFace(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let v = vec2f(f32((i<<1u)&2u),f32(i&2u));
    return vec4f(v*2.0-1.0,1,1);
}
@fragment fn emptyFace() -> @location(0) vec4f {
    return vec4f(0);
}
