// View-independent diffuse exitance. Shadow rays test only the occupied
// portions of the captured surfaces, without using the eye's shadow maps.
@group(0) @binding(53) var cardEmission: texture_2d<f32>;

fn cardShadow(start: vec3f, ray: vec3f, limit: f32) -> f32 {
// @if card_occluders
    let p0 = start / g.cardOrigin.w + g.cardOrigin.xyz;
    if firstBox(p0, ray, limit / g.cardOrigin.w, true).index >= 0 { return 0.0; }
// @end
    let inv = 1.0 / max(abs(ray), vec3f(0.000001));
    var t = 0.05;
    for (var k = 0; k < 32; k++) {
        let p = start + t * ray;
        if t >= limit || !insideCards(p) { break; }
        let record = cardRecord(vec3i(p));
        let local = fract(p);
        let leave = cardExit(local, ray, inv);
// @if layered_cards
        if record.z >= 128 {
            let plane = rayCard(record, local, ray, leave, t, limit);
            if plane.area > 0.07 { return 1.0 - smoothstep(0.07, 0.77, plane.area); }
        } else
// @end
        if record.w == 0 && t > 0.22 {
            let card = cardAddress(record);
            let axis = cardAxis(card);
            let halfStep = 0.5 * min(limit - t, leave);
            let q = local + halfStep * ray;
            let at = 2 * card + cardQuadrant(q, axis);
            let alpha = textureLoad(cardBase, at, 0).a;
            let gap = abs((alpha * 255.0 - 1.0) / 254.0 - q[axis]);
            if alpha > 0.0 && gap < halfStep * abs(ray[axis]) + 0.20 {
                return 1.0 - smoothstep(0.07, 0.77, textureLoad(cardNormal, at, 0).b);
            }
        }
        t += cardStep(record, leave);
    }
    return 1.0;
}

// @if triangle_trace
// Test from the actual receiver. The card march uses a much wider bias
// which would step through the very details this path is meant to keep.
fn meshVisible(p:vec3f,n:vec3f,ray:vec3f,limit:f32)->bool {
    return meshCast(p+n*0.0004,ray,0.0002,limit-0.0004,true).index<0;
}
// @end
fn cardIrradiance(grid: vec3f, p: vec3f, n: vec3f) -> vec3f {
    let start = grid + n * 0.28;
    let sun = saturate(dot(n, g.sun.xyz)) * g.sun.w;
    var irradiance = vec3f(0);
    if sun > 0.0 {
// @if triangle_trace
        if meshVisible(p,n,g.sun.xyz,120./g.cardOrigin.w) {
// @end
        irradiance = g.sunlight.rgb * sun * cardShadow(start, g.sun.xyz, 120.0);
// @if triangle_trace
        }
// @end
    }
    for (var i = 0; i < i32(g.options.z); i++) {
        let light = g.lights[i];
        let delta = light.posRadius.xyz - p;
        let d2 = dot(delta, delta);
        let radius2 = square(light.posRadius.w);
        let facing = dot(n, delta);
        if d2 >= radius2 || facing <= 0.0 { continue; }
        let dist = sqrt(d2);
        let ray = delta / dist;
        var gain = square(saturate(1.0 - square(d2 / radius2))) / (0.18 + d2);
// @if spotlights
        let cone = light.cone;
// @if rect_lights
        if cone.w < 0.0 { gain *= saturate(dot(cone.xyz, -ray)); } else
// @end
        if cone.w != 0.0 {
            gain *= smoothstep(cone.w, mix(cone.w, 1.0, 0.72), dot(cone.xyz, -ray));
        }
// @end
        if gain < 0.00001 { continue; }
// @if triangle_trace
        if !meshVisible(p,n,ray,dist) {continue;}
// @end
        let vis = cardShadow(start, ray, dist * g.cardOrigin.w - 0.3);
        irradiance += light.power.rgb * (facing / dist * gain * vis);
    }
    let day = smoothstep(-0.2, 0.18, g.sun.y);
// @if surfaces
    let sky = mix(vec3f(0.019, 0.023, 0.042), vec3f(0.26, 0.35, 0.47), day) * skyLight();
// @else
    let sky = mix(vec3f(0.019, 0.023, 0.042), vec3f(0.26, 0.35, 0.47), day) * g.sunlight.w;
// @end
    return irradiance / PI + sky * (0.56 + 0.42 * n.y);
}

// Optional SCCARDS1 residual, matched by radiance/card_energy.rs.
// Alpha 0 uses the original RGB. Codes 251–255 remain reserved.
fn unpackCardEmission(v: vec4f) -> vec3f {
    let n = i32(v.a * 255.0 + 0.5) - 1;
    if n < 0 || n >= 250 { return exp2(8.0 * v.rgb) - 1.0; }
    let code = floor(255.0 * v.rgb + 0.5);
    let digit = vec3f((vec3i(n) / vec3i(1, 5, 25)) % vec3i(5));
    let d = digit - 2.0;
    let bias = select(vec3f(0), clamp(d, vec3f(-1), vec3f(1)), n >= 125);
    let low = digit * digit * digit * select(0.00625, 0.0015625, n >= 125);
    let fine = select(low, code + 0.1 * (2.0 * d - bias), code > vec3f(0));
    return exp2(min(fine, vec3f(255)) * (8.0 / 255.0)) - 1.0;
}

@fragment fn cardLight(s: Screen) -> @location(0) vec4f {
    let at = vec2i(s.pos.xy);
    let card = at / 2;
    let base = textureLoad(cardBase, at, 0);
    if card.x + 512 * card.y >= i32(g.cardShape.w) || base.a == 0.0 { return vec4f(0); }
    var address = vec4i(255.0 * textureLoad(cardIndex, card, 0) + 0.5);
// @if layered_cards
    address.w &= 3;
// @end
    let grid = vec3f(address.xyz) + cardPoint(at & vec2i(1), base.a, address.w);
    let p = grid / g.cardOrigin.w + g.cardOrigin.xyz;
    // The attachment is loaded. Preserve its previous value outside the
    // old and new extents of the lights that changed.
    if any(p < g.cardLo.xyz) || any(p > g.cardHi.xyz) { discard; }

    let normal = textureLoad(cardNormal, at, 0);
    let n = unpackNormal(normal.xy);
    let reflected = (base.rgb * base.rgb) * cardIrradiance(grid, p, n);
    let emission = unpackCardEmission(textureLoad(cardEmission, at, 0)) * g.cardLo.w;
    return encodeCardLight(clamp(emission + reflected, vec3f(0), vec3f(255)));
}
