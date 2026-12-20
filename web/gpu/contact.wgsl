// Eight nearest rigid casters. Each frame record stores its world-space
// center and half-height, horizontal axes and extent, and a falloff tuple.
// Apply after planar reflections so an image cannot erase tyre contact.
fn contactVisibility(point: vec3f) -> f32 {
    var visibility = 1.0;
    for (var i = 0u; i < u32(g.contacts[0].x); i++) {
        let start = 1u + 3u * i;
        let shape = g.contacts[start];
        let axes = g.contacts[start + 1u];
        let falloff = g.contacts[start + 2u];
        let rise = shape.y - shape.w - point.y;
        let reach = falloff.x * 2.7 + 0.035;
        if rise < -0.036 || rise > reach { continue; }
        let d = point.xz - shape.xz;
        let local = abs(vec2f(dot(d, axes.xy), dot(d, vec2f(-axes.y, axes.x))));
        let radius = min(axes.z, axes.w) * mix(0.21, 0.57, falloff.w);
        let q = local - axes.zw + radius;
        let gap = length(max(q, vec2f(0))) + min(0.0, max(q.x, q.y)) - radius;
        let feather = falloff.x + 0.58 * max(rise, 0.0);
        let softness = 1.0 - smoothstep(-0.8 * feather, feather, gap);
        let altitude = smoothstep(-0.036, -0.006, rise) * (1.0 - smoothstep(0.0, reach, rise));
        visibility *= 1.0 - falloff.y * falloff.z * altitude * softness;
    }
    return max(0.034, visibility);
}
