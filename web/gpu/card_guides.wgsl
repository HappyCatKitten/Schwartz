// Each proposal describes a rectangle in one of the card capture planes.
// Its flux only chooses a direction. The real trace supplies visibility and
// radiance, including any intervening dark wall, glass omission or shutter.
struct EmitterGuide {
    center: vec4f,
    shape: vec4f,
}
@group(0) @binding(108) var<uniform> guides: array<EmitterGuide, 8>;
struct GuideWeights {
    score: array<f32, 8>,
    count: i32,
    total: f32,
}
fn guideWeights(origin: vec3f, n: vec3f) -> GuideWeights {
    var weights: GuideWeights;
    if g.cardLo.w <= 0.0 { return weights; }
    for (var i = 0; i < 8; i++) {
        let r = guides[i];
        if r.center.w == 0.0 { break; }
        let delta = r.center.xyz - origin;
        let axis = i32(r.shape.z);
        let offset = abs(delta[axis]);
        let d2 = dot(delta, delta);
        let span = length(r.shape.xy);
        if offset < 0.01 || d2 > square(26.0 + span) { continue; }
        let facing = max(0.0, dot(delta, n) + 0.25 * span);
        // Prefer high-power patches with appreciable projected area at p.
        let reach = 1.0 - smoothstep(23.0 + span, 26.0 + span, sqrt(d2));
        let score = reach * r.center.w * offset * facing / square(d2 + 0.25 * span * span);
        weights.score[i] = score;
        weights.total += score;
        weights.count = i + 1;
    }
    return weights;
}
fn guideSample(origin: vec3f, weights: GuideWeights, selector: f32, uv: vec2f) -> vec3f {
    var threshold = selector * weights.total;
    var index = 0;
    for (var i = 0; i < weights.count; i++) {
        if weights.score[i] <= 0.0 { continue; }
        index = i;
        threshold -= weights.score[i];
        if threshold <= 0.0 { break; }
    }
    let r = guides[index];
    let choice = vec3f((2.0 * uv - 1.0) * r.shape.xy, 0);
    let offset = select(select(choice, choice.yzx, r.shape.z == 1.0), choice.zxy, r.shape.z == 0.0);
    return safeUnit(r.center.xyz - origin + offset);
}
// Convert the *entire* mixture to density per unit solid angle. A direction
// can pass through several proposal rectangles. Count every matching one,
// even when a nearer object stops the actual light trace.
fn guidePdf(origin: vec3f, ray: vec3f, weights: GuideWeights) -> f32 {
    var pdf = 0.0;
    for (var i = 0; i < weights.count; i++) {
        if weights.score[i] <= 0.0 { continue; }
        let r = guides[i];
        let axis = i32(r.shape.z);
        let delta = r.center.xyz - origin;
        let cosine = ray[axis];
        if delta[axis] * cosine <= 0.0 || abs(cosine) < 1e-6 { continue; }
        let t = delta[axis] / cosine;
        let projected = cardUV(ray * t - delta, axis);
        if all(abs(projected) <= r.shape.xy) {
            pdf += weights.score[i] * t * t * r.shape.w / abs(cosine);
        }
    }
    return pdf / weights.total;
}
