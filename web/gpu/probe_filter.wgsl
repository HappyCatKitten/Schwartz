// The same binding holds the previous frame here and the just-filtered
// frame in indirect and the diagnostic view. Ping-pong is owned by Rust.
@group(0) @binding(30) var probeHistory: texture_2d<f32>;
@group(0) @binding(55) var probeRaw: texture_2d<f32>;

fn probePoint(pixel: vec2i) -> vec3f {
    return reconstruct((vec2f(pixel) + 0.5) * g.size.zw, textureLoad(depthTex, pixel, 0));
}

@fragment fn probeFilter(s: Screen) -> @location(0) vec4f {
    let pos = vec2i(s.pos.xy);
// @if adaptive_probes
    if pos.x >= i32(g.adaptive.x) { return filterExtra(pos); }
    let size = vec2i(g.adaptive.xw);
// @else
    let size = vec2i(textureDimensions(probeRaw));
// @end
    let raw = textureLoad(probeRaw, pos, 0);
    if raw.a == 0.0 { return raw; }
    let pixel = probePixel(pos);
    let n = unpackNormal(textureLoad(normalTex, pixel, 0).xy);
    let p = probePoint(pixel);
    let z = exp2(12.0 * raw.a) - 1.0;
    var sum = raw.rgb;
    var lo = sum;
    var hi = sum;
    var total = 1.0;
    // A tangent-plane metric keeps coplanar sloped surfaces together while
    // rejecting thin foreground objects and silhouettes.
    for (var j = 0; j < 25; j++) {
        if j == 12 { continue; }
        let d = vec2i(j % 5, j / 5) - 2;
        let q = pos + d;
        if any(q < vec2i(0)) || any(q >= size) { continue; }
        let v = textureLoad(probeRaw, q, 0);
        if v.a <= 0.0 { continue; }
        let other = probePixel(q);
        let m = unpackNormal(textureLoad(normalTex, other, 0).xy);
        let delta = probePoint(other) - p;
        var weight = square(square(saturate(dot(n, m))));
        weight /= 1.0 + square(dot(n, delta) / (0.046 + 0.008 * z));
// @if adaptive_probes
        if g.adaptive.y > 0.0 {
            let mismatch = max(abs(dot(n,delta)),abs(dot(m,delta)));
            weight *= 1.0 - smoothstep(0.026 + 0.008*z, 0.11 + 0.024*z, mismatch);
        }
// @end
        weight *= 0.84 / (1.0 + 0.55 * dot(vec2f(d), vec2f(d)));
        if weight < 0.019 { continue; }
        sum += v.rgb * weight;
        total += weight;
        lo = min(lo, v.rgb);
        hi = max(hi, v.rgb);
    }
    var color = sum / total;
// @if adaptive_probes
    if g.adaptive.y > 0.0 { return vec4f(adaptiveHistory(p,n,color,lo,hi),raw.a); }
// @end
    // Previous clip XY already uses the upwards Y of the probe grid.
    let old = g.previous * vec4f(p, 1);
    if g.cardFlags.w > 0.0 && old.w > 0.01 && all(abs(old.xy) < vec2f(old.w)) {
        let projected = (old.xy * (0.5 / old.w) + 0.5) * g.size.xy;
        let grid = (projected - 0.5) / g.cardFlags.z - 0.5;
        let f = fract(grid);
        var prev = vec3f(0);
        var accepted = 0.0;
        for (var i = 0; i < 4; i++) {
            let d = vec2i(i & 1, i >> 1u);
            let q = vec2i(floor(grid)) + d;
            if any(q < vec2i(0)) || any(q >= size) { continue; }
            let value = textureLoad(probeHistory, q, 0);
            let dz = abs(exp2(12.0 * value.a) - 1.0 - old.w);
            if value.a <= 0.0 || dz > 0.06 + 0.035 * old.w { continue; }
            let w = mix(1.0 - f, f, vec2f(d));
            prev += value.rgb * (w.x * w.y);
            accepted += w.x * w.y;
        }
        if accepted > 0.025 {
            let prior = clamp(prev / accepted, lo - 0.012, hi + 0.012);
            color = mix(color, prior, g.cardFlags.w * smoothstep(0.025, 0.75, accepted));
        }
    }
    return vec4f(color, raw.a);
}
