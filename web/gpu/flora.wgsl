// The same Rust-generated leaf masks feed the depth, material, mirror,
// shadow, early-Z and identity passes. Stems and blades use real triangles.
@group(0) @binding(67) var plantAtlas: texture_2d_array<f32>;
@group(0) @binding(68) var plantSampler: sampler;

fn plantMask(uv: vec2f, style: f32, dx: vec2f, dy: vec2f) -> vec4f {
    // Scale derivatives by 2^-0.8 for the same coverage bias as WebGL.
    let scale = 0.5743491775;
    let layer = select(1,0,style== -3.0);
    return textureSampleGrad(plantAtlas,plantSampler,uv,layer,dx*scale,dy*scale);
}

fn windPlacement(v: Vertex, world: vec3f) -> vec3f {
    var p = world;
    let style = v.tint.w;
    let wind = g.sky.z;
    if wind>0.0 {
        let t = g.eye.w*1.7;
        let wave = sin(dot(world.xz,vec2f(0.57,0.98))-t)+
            0.6*sin(dot(world.xz,vec2f(-1.32,2.1))-t*1.36);
        if style== -3.0 || style== -6.0 || style== -7.0 {
            let root = vec2f(v.r0.w,v.r2.w);
            let sway = sin(dot(root,vec2f(0.23,0.41))-t*0.67);
            p += vec3f(0.096,0,0.038)*(sway*wind*v.position.y);
            if style== -3.0 {
                let reach = 1.0-v.uv.y;
                p += vec3f(0.023,0.028,0.014)*(wave*wind*reach*reach);
            }
        } else {
            p += vec3f(0.052,0,0.025)*(wave*wind*v.uv.y*v.uv.y);
        }
    }
    if style== -2.0 || style== -5.0 {
        // Preserve the root position on the slope, ease the tip upright.
        let up = vec3f(v.r0.y,v.r1.y,v.r2.y);
        p += (vec3f(0,length(up),0)-up)*(0.72*max(0.0,v.position.y));
    }
    return p;
}

fn shadePlant(v: Varyings, dx: vec2f, dy: vec2f, n: ptr<function,vec3f>,
              base: ptr<function,vec3f>, ao: ptr<function,f32>) {
    if v.style== -3.0 || v.style== -6.0 {
        let mask = plantMask(v.uv,v.style,dx,dy);
        if mask.a<0.31 { discard; }
        *base *= mask.rgb;
        *ao = select(0.83,0.94-0.51*v.uv.y,v.style== -3.0);
    }
    if v.style== -7.0 {
        let bark = v.uv*vec2f(43,16);
        *base *= 0.63+0.69*valueNoise(bark+valueNoise(bark*0.43));
        *ao = 0.67;
    }
    if v.style== -2.0 || v.style== -5.0 {
        *n = safeUnit(*n+vec3f(0,0.36,0));
        *ao = mix(0.53,1.0,smoothstep(0.0,0.75,v.uv.y));
    }
}
