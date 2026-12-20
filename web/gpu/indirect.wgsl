// Half resolution. RGB stores incident diffuse light. Alpha stores
// horizon-weighted occlusion. This texture is read only by resolve.
@group(0) @binding(15) var indirectTex: texture_2d<f32>;

// @if surface_cache
// Interpolate only probes on the receiver's plane. A surface too thin
// to own a probe retains its original short-range estimate.
fn probeIrradiance(uv: vec2f, p: vec3f, n: vec3f, dist: f32, fallback: vec3f) -> vec3f {
    let grid = probeUV(uv) - 0.5;
// @if adaptive_probes
    let size = vec2i(g.adaptive.xw);
// @else
    let size = vec2i(textureDimensions(probeHistory));
// @end
    let f = fract(grid);
    var sum = vec3f(0);
    var total = 0.0;
    for (var i = 0; i < 4; i++) {
        let delta = vec2i(i & 1, i >> 1u);
        let cell = vec2i(floor(grid)) + delta;
        if any(cell < vec2i(0)) || any(cell >= size) { continue; }
        let value = textureLoad(probeHistory, cell, 0);
        if value.a <= 0.0 { continue; }
        let at = probePixel(cell);
        let q = probePoint(at);
        let m = unpackNormal(textureLoad(normalTex, at, 0).xy);
        let w = mix(1.0 - f, f, vec2f(delta));
        var weight = w.x * w.y * square(saturate(dot(n, m)));
        weight /= 1.0 + square(dot(n, q - p) / (0.03 + 0.006 * dist));
// @if adaptive_probes
        if g.adaptive.y > 0.0 {
            let mismatch = max(abs(dot(n,q-p)),abs(dot(m,q-p)));
            weight *= 1.0 - smoothstep(0.025 + 0.0075*dist, 0.090 + 0.022*dist, mismatch);
        }
// @end
        sum += (exp2(value.rgb * 4.0) - 1.0) * weight;
        total += weight;
    }
// @if adaptive_probes
    if g.adaptive.y > 0.0 && total < 0.62 {
        let extra = gatherExtra(uv,p,n,dist,vec2i(floor(grid)));
        let uncovered = 1.0 - smoothstep(0.20,0.62,total);
        sum += extra.rgb * uncovered;
        total += extra.a * uncovered;
    }
// @end
    let weight = g.cardFlags.x * smoothstep(0.02, 0.48, total);
    return mix(fallback, sum / max(0.0001, total), weight);
}
// @end
@fragment fn indirect(s: Screen) -> @location(0) vec4f {
    // Resolve the tie between four source texels using the fractional
    // error in the interpolated UVs. GL's lower-left origin reverses the
    // vertical choice. An exactly representable boundary favours +X and -Y.
    let pair = vec2i(s.pos.xy) * 2;
    let residual = fma(s.uv, g.size.xy, -vec2f(pair + 1));
    let pixel = pair + select(vec2i(0, 1), vec2i(1, 0), residual >= vec2f(0));
    let d = textureLoad(depthTex, pixel, 0);
    let point = reconstruct(s.uv, d);
    let dist = distance(point, g.eye.xyz);
    if d >= 0.999999 || dist > 370.0 { return vec4f(0); }
    let n = unpackNormal(textureLoad(normalTex, pixel, 0).rg);
    let grain = screenGrain(s.pos.xy, g.size.y * 0.5);
    let angle = 2.0 * PI * fract(grain + g.options.w * 0.618034);
    var dir = vec2f(cos(angle), sin(angle));
    let spiral = mat2x2f(-0.73737, 0.67549, -0.67549, -0.73737);
    let radius = clamp(dist * 0.17, 0.55, 3.8);
    let pixels = clamp(g.size.y * radius / max(dist, 0.4), 6.0, 135.0);
    let uvStep = vec2f(g.size.z, -g.size.w);
    let taps = select(select(6, 10, g.options.x > 0.0), 16, g.options.x >= 2.0);
    var occlusion = 0.0;
    var bounce = vec3f(0);
    for (var i = 0; i < taps; i++) {
        let r = (f32(i) + 0.4) / f32(taps);
        let uv = s.uv + dir * (2.5 + r * r * pixels) * uvStep;
        dir = spiral * dir;
        if any(abs(uv - 0.5) > vec2f(0.5)) { continue; }
        let other = screenPixel(uv);
        let depth = textureLoad(depthTex, other, 0);
        let delta = reconstruct(uv, depth) - point;
        let d2 = dot(delta, delta) + 0.00002;
        let ray = delta * inverseSqrt(d2);
        let horizon = max(dot(n, ray) - 0.115, 0.0);
        occlusion += horizon * saturate(1.0 - d2 / (radius * radius));
        // A sample hidden below the horizon cannot contribute light.
        if g.effects.y > 0.0 && horizon > 0.0 && d2 < radius * radius * 3.0 {
            let otherNormal = unpackNormal(textureLoad(normalTex, other, 0).rg);
            let shape = horizon * max(0.0, dot(otherNormal, -ray));
            let transfer = shape * saturate(1.0 - d2 / (radius * radius * 3.0));
            let incoming = textureSampleLevel(source, linearFilter, uv, 0).rgb;
            bounce += min(incoming, vec3f(6)) * transfer;
        }
    }
// @if surface_cache
    let estimated = vec4f(bounce * 5.2, occlusion * 2.15) / f32(taps);
    if g.cardFlags.x > 0.0 {
        return vec4f(probeIrradiance(s.uv, point, n, dist, estimated.rgb), estimated.a);
    }
    return estimated;
// @else
    return vec4f(bounce * 5.2, occlusion * 2.15) / f32(taps);
// @end
}

// GLSL projects each half-size texel centre through normalized, bottom-up
// coordinates to fetch its guiding depth. Here the centre lies exactly at
// a full-size texel boundary before rounding. Keep the error with fma so
// choosing the nearest side doesn't amplify tiny coordinate differences at
// silhouettes. Clamp outer taps just like the render-target sampler.
fn guidePixel(cell: vec2i, texel: vec2f) -> vec2i {
    let size = vec2i(g.size.xy);
    let origin = vec2i(cell.x, size.y / 2 - 1 - cell.y);
    let center = (vec2f(origin) + 0.5) * texel;
    let residual = fma(center, g.size.xy, -vec2f(2 * origin + 1));
    let sourcePixel = 2 * origin + select(vec2i(0), vec2i(1), residual >= vec2f(0));
    return clamp(vec2i(sourcePixel.x, size.y - 1 - sourcePixel.y), vec2i(0), size - 1);
}

fn filterIndirect(uv: vec2f, dist: f32) -> vec4f {
    let texel = 2.0 * g.size.zw;
    let grid = uv / texel - 0.5;
    let base = floor(grid);
    let blend = fract(grid);
    var result = vec4f(0);
    var sum = 0.0;
    for (var i = 0; i < 4; i++) {
        let offset = vec2i(i & 1, i >> 1u);
        let cell = vec2i(base) + offset;
        let q = (vec2f(cell) + 0.5) * texel;
        let w = mix(1.0 - blend, blend, vec2f(offset));
        let depth = textureLoad(depthTex, guidePixel(cell, texel), 0);
        let d = distance(reconstruct(q, depth), g.eye.xyz);
        let weight = w.x * w.y / (1.0 + 12.0 * abs(d - dist) / (0.25 + 0.021 * dist));
        result += textureSampleLevel(indirectTex, linearFilter, q, 0) * weight;
        sum += weight;
    }
    return result / max(sum, 0.001);
}
