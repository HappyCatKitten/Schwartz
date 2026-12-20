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
// @if radiosity
fn screenBounce(p: vec3f, n: vec3f) -> vec3f {
    let grid = (p - g.cardOrigin.xyz) * g.cardOrigin.w;
    if !insideCards(grid) { return vec3f(0); }
    let record = cardRecord(vec3i(grid));
    if record.w != 0 { return vec3f(0); }
    let local = fract(grid);
// @if layered_cards
    let best = pointCard(record, local, n, true);
    let card = best.xy;
    let axis = best.z;
// @else
    let card = cardAddress(record);
    let axis = cardAxis(card);
// @end
    let q = cardQuadrant(local, axis);
    let at = card * 2 + q;
    let surface = textureLoad(cardNormal, at, 0);
    let normal = unpackNormal(surface.xy);
    let alpha = textureLoad(cardBase, at, 0).a;
    if alpha <= 0.0 || dot(n,normal) < 0.65 { return vec3f(0); }
    let center = cardPoint(q, alpha, axis);
    if abs(dot(normal,center-local)) > 0.2 { return vec3f(0); }
    return cardIndirect(card)*surface.b;
}
// @end
struct ProbeSample {
    light: vec4f,
    travel: f32,
}
fn probeScreenHit(p: vec3f, n: vec3f, ray: vec3f, viewDepth: f32) -> ProbeSample {
    let origin = p + n * max(0.028, 0.0015 * viewDepth);
    var t = clamp(0.004 * viewDepth, 0.03, 0.19);
    let projected = g.clip * vec4f(origin, 1);
    let along = g.clip * vec4f(ray, 0);
    for (var i = 0; i < 9; i++) {
        let q = projected + t * along;
        if q.w <= 0.01 || any(abs(q.xy) > vec2f(q.w)) { break; }
        let uv = q.xy * vec2f(0.5, -0.5) / q.w + 0.5;
        let pixel = screenPixel(uv);
        let depth = textureLoad(depthTex, pixel, 0);
        let gap = q.w - probeDepth(depth);
        if gap > 0.0 {
            if gap > 0.052 + 0.22 * t { break; }
            let normal = unpackNormal(textureLoad(normalTex, pixel, 0).xy);
            if dot(normal, ray) > -0.04 { break; }
            var lit = textureSampleLevel(source, linearFilter, uv, 0).rgb;
            var travel = 0.0;
// @if layered_cards
            // A step longer than one capture cell can skip a whole wall.
            // Test only the interval before the visible tangent plane.
            if t * g.cardOrigin.w > 2.2 {
                let surface = reconstruct(uv, depth);
                travel = max(0.0, dot(surface - p, ray) - 0.6 / g.cardOrigin.w);
            }
// @end
// @if radiosity
            if g.cardBounce.x > 0.5 {
                let center = (vec2f(pixel) + 0.5) * g.size.zw;
                lit += screenBounce(reconstruct(center, depth), normal);
            }
// @end
            return ProbeSample(vec4f(min(vec3f(16), lit), 1), travel);
        }
        t = 1.79 * t + 0.035;
    }
    return ProbeSample();
}

@fragment fn screenProbe(s: Screen) -> @location(0) vec4f {
// @if adaptive_probes
    let pos = vec2i(s.pos.xy);
    var pixel = probePixel(pos);
    var address = 0.0;
    if pos.x >= i32(g.adaptive.x) {
        let cell = extraCell(pos);
        if cell.x < 0 { return vec4f(0); }
        address = chooseProbe(cell);
        if address <= 0.0 { return vec4f(0); }
        pixel = extraPixel(cell, address);
    }
// @else
    let pixel = probePixel(vec2i(s.pos.xy));
// @end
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
// @if card_guides
    let origin = p + n * (0.19 / g.cardOrigin.w);
    let weights = guideWeights(origin, n);
    // Stagger the transition between proposals and ordinary cosine rays
    // across probes. A fading sign cannot flip a whole frame's sequence.
    let threshold = 0.0001 + 0.01 * g.sunlight.w + 0.001 * g.sun.w;
    let confidence = smoothstep(0.0, threshold, weights.total * g.cardLo.w);
    let aimed = select(0, max(1, rays / 3), confidence > fract(seed * 13.217));
    let cosineRays = rays - aimed;
    let jitter = fract(seed * 1.643 + g.options.w * 0.41421356);
// @else
    let cosineRays = rays;
// @end
    var sum = vec3f(0);
    for (var i = 0; i < rays; i++) {
        var ray: vec3f;
// @if card_guides
        if i >= cosineRays {
            let j = f32(i - cosineRays);
            let uv = fract(vec2f(phase, offset) + vec2f(0.75487766, 0.56984029) * j);
            ray = guideSample(origin, weights, (j + jitter) / f32(aimed), uv);
            if dot(n, ray) <= 0.0 { continue; }
        } else
// @end
        {
            let radius = (f32(i) + offset) / f32(cosineRays);
            let phi = 2.0 * PI * fract(f32(i) * 0.381966 + phase);
            ray = n * sqrt(1.0 - radius) + (tangent * cos(phi) + bitangent * sin(phi)) * sqrt(radius);
        }
        let visible = probeScreenHit(p, n, ray, z);
        var hit = visible.light;
        if hit.a == 0.0 || visible.travel > 0.0 {
            let limit = select(26.0, visible.travel, visible.travel > 0.0);
            let world = traceCards(p, n, ray, limit, 0.18, false).light;
            // Keep the high-resolution hit unless an intervening patch
            // has substantial coverage. Trace no more than once per ray.
            if hit.a == 0.0 || world.a >= 0.5 { hit = world; }
        }
        let peak = max(0.0001, max(hit.r, max(hit.g, hit.b)));
        var weight = hit.a;
// @if card_guides
        if aimed > 0 && weight > 0.0 {
            let cosine = max(0.0, dot(n, ray)) / PI;
            let density = f32(cosineRays) * cosine + f32(aimed) * guidePdf(origin, ray, weights);
            weight *= f32(rays) * cosine / max(1e-8, density);
        }
// @end
        sum += hit.rgb * (min(1.0, 4.0 / peak) * weight);
    }
    var tag = log2(1.0 + z) / 12.0;
// @if adaptive_probes
    if address > 0.0 { tag = address; }
// @end
    return vec4f(log2(1.0 + sum / f32(rays)) * 0.25, tag);
}
