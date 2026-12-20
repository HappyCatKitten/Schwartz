// Probe rows count upwards from the bottom. This preserves the same
// fractional final tile and grain sequence even at non-divisible sizes.
// Primary pixels and scene textures themselves still count downwards.
fn probePixel(cell: vec2i) -> vec2i {
    let p = min(floor((vec2f(cell) + 0.5) * g.cardFlags.z), g.size.xy - 1.0);
    return vec2i(i32(p.x), i32(g.size.y - 1.0 - p.y));
}
fn probeUV(uv: vec2f) -> vec2f {
    return (vec2f(uv.x, 1.0 - uv.y) * g.size.xy - 0.5) / g.cardFlags.z;
}
fn probeDepth(depth: f32) -> f32 {
    return 1.0 / ((2.0 * depth - 1.0) * g.world[2].w + g.world[3].w);
}
fn probeScreenHit(p: vec3f, n: vec3f, ray: vec3f, viewDepth: f32) -> vec4f {
    let origin = p + n * max(0.028, 0.0015 * viewDepth);
    var t = clamp(0.004 * viewDepth, 0.03, 0.19);
    let projected = g.clip * vec4f(origin, 1);
    let along = g.clip * vec4f(ray, 0);
    for (var i = 0; i < 9; i++) {
        let q = projected + t * along;
        if q.w <= 0.01 || any(abs(q.xy) > vec2f(q.w)) { break; }
        let uv = q.xy * vec2f(0.5, -0.5) / q.w + 0.5;
        let pixel = screenPixel(uv);
        let gap = q.w - probeDepth(textureLoad(depthTex, pixel, 0));
        if gap > 0.0 {
            if gap > 0.052 + 0.22 * t { break; }
            let normal = unpackNormal(textureLoad(normalTex, pixel, 0).xy);
            if dot(normal, ray) > -0.04 { break; }
            let lit = textureSampleLevel(source, linearFilter, uv, 0).rgb;
            return vec4f(min(vec3f(16), lit), 1);
        }
        t = 1.79 * t + 0.035;
    }
    return vec4f(0);
}

@fragment fn screenProbe(s: Screen) -> @location(0) vec4f {
    let pixel = probePixel(vec2i(s.pos.xy));
    let st = (vec2f(pixel) + 0.5) * g.size.zw;
    let depth = textureLoad(depthTex, pixel, 0);
    let p = reconstruct(st, depth);
    let grid = (p - g.cardOrigin.xyz) * g.cardOrigin.w;
    if depth >= 0.999999 || !insideCards(grid) { return vec4f(0); }

    let n = unpackNormal(textureLoad(normalTex, pixel, 0).xy);
    let axis = select(vec3f(0,0,1), vec3f(0,1,0), abs(n.y) < 0.96);
    let tangent = safeUnit(cross(axis, n));
    let bitangent = cross(n, tangent);
    let z = probeDepth(depth);
    let seed = fract(52.982 * fract(dot(s.pos.xy, vec2f(0.06711056, 0.00583715))));
    let phase = fract(seed + g.options.w * 0.618033989);
    let offset = fract(0.5 + g.options.w * 0.75487766 + seed * 0.5);
    // Stratified cosine-weighted directions. Use twice as many on a light
    // edit or cut, when the previous frame has little or no influence.
    let stable = select(select(4, 6, g.options.x >= 2.0), 8, g.options.x >= 3.0);
    let rays = select(stable, stable * 2, g.cardFlags.w < 0.5);
    var sum = vec3f(0);
    for (var i = 0; i < rays; i++) {
        let radius = (f32(i) + offset) / f32(rays);
        let phi = 2.0 * PI * fract(f32(i) * 0.381966 + phase);
        let ray = n * sqrt(1.0 - radius) + (tangent * cos(phi) + bitangent * sin(phi)) * sqrt(radius);
        var hit = probeScreenHit(p, n, ray, z);
        if hit.a == 0.0 { hit = traceCards(p, n, ray, 26.0, 0.18).light; }
        let peak = max(0.0001, max(hit.r, max(hit.g, hit.b)));
        sum += hit.rgb * (min(1.0, 4.0 / peak) * hit.a);
    }
    return vec4f(log2(1.0 + sum / f32(rays)) * 0.25, log2(1.0 + z) / 12.0);
}
