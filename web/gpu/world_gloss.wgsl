// Half-resolution world reflection. Alpha is confidence, not opacity.
// The resolve pass uses it only where the screen-space ray has missed.
@group(0) @binding(58) var glossyCards: texture_2d<f32>;

@fragment fn worldGloss(s: Screen) -> @location(0) vec4f {
    let pixel = screenPixel(s.uv);
    let m = textureLoad(normalTex, pixel, 0);
    let limit = mix(0.37, 0.54, saturate(m.a * 1.4));
    let depth = textureLoad(depthTex, pixel, 0);
    if m.b >= limit || depth >= 0.999999 { return vec4f(0); }
    let p = reconstruct(s.uv, depth);
    let n = unpackNormal(m.xy);
    let sight = safeUnit(p - g.eye.xyz);
    if dot(sight, n) > -0.025 { return vec4f(0); }
    let hit = traceCards(p, n, reflect(sight, n), 42.0, square(m.b), false);
    if hit.light.a <= 0.0 { return vec4f(0); }
    let width = square(m.b) * g.cardOrigin.w * hit.travel;
    var weight = hit.light.a * (1.0 - smoothstep(0.16, limit, m.b));
    weight *= 1.0 - smoothstep(24.0, 42.0, hit.travel);
    weight *= 1.0 - 0.86 * smoothstep(0.35, 2.4, width);
    return vec4f(log2(1.0 + min(hit.light.rgb, vec3f(63))) / 6.0, weight);
}

// Keep only contributors consistent with the final pixel's plane.
// Decode the HDR samples before blending to preserve small bright lights.
fn glossyGather(uv: vec2f, p: vec3f, n: vec3f, dist: f32) -> vec4f {
    let pixel = uv * g.size.xy * 0.5 - 0.5;
    let f = fract(pixel);
    let size = vec2i(textureDimensions(glossyCards));
    var sum = 0.0;
    var light = vec3f(0);
    for (var i = 0; i < 4; i++) {
        let q = vec2i(i & 1, i >> 1u);
        let cell = clamp(vec2i(floor(pixel)) + q, vec2i(0), size - 1);
        let value = textureLoad(glossyCards, cell, 0);
        if value.a == 0.0 { continue; }
        let st = (vec2f(cell) + 0.5) * 2.0 * g.size.zw;
        let at = screenPixel(st);
        let point = reconstruct(st, textureLoad(depthTex, at, 0));
        let cosine = saturate(dot(n, unpackNormal(textureLoad(normalTex, at, 0).xy)));
        let w = mix(1.0 - f, f, vec2f(q));
        var weight = w.x * w.y * value.a * square(square(cosine));
        weight /= 1.0 + square(dot(n, p - point) / (0.018 + 0.003 * dist));
        light += (exp2(value.rgb * 6.0) - 1.0) * weight;
        sum += weight;
    }
    return vec4f(light / max(0.0001, sum), sum * g.cardFlags.y);
}
