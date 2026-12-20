// Screen-space effects read the unfiltered lighting pass. The G-buffer
// is sampled at the nearest full-resolution pixel, even on a half-size pass.
fn screenPixel(uv: vec2f) -> vec2i {
    return clamp(vec2i(uv * g.size.xy), vec2i(0), vec2i(g.size.xy) - 1);
}

// Use bottom-left positions for the noise sequence on both renderer APIs.
fn screenGrain(position: vec2f, height: f32) -> f32 {
    let point = vec2f(position.x, height - position.y);
    return fract(52.982 * fract(dot(point, vec2f(0.06711056, 0.00583715))));
}

fn screenLight(s: Screen, center: vec4f) -> vec4f {
    let mode = u32(g.debug.x + 0.5);
    if mode != 0u && mode != 3u && mode != 4u { return center; }
// @if radiance
    // The local volume's Bounce view takes priority over screen-space GI.
    if mode == 4u && g.radiance.w > 0.0 { return center; }
// @end
    let depth = textureLoad(depthTex, vec2i(s.pos.xy), 0);
// @if stellar
    if g.star.w>0.0 {
        let ray = safeUnit(reconstruct(s.uv,0.98)-g.eye.xyz);
        let entry = starEntry(g.eye.xyz,ray);
        if entry>0.0 && entry<distance(g.eye.xyz,reconstruct(s.uv,depth)) {
            return vec4f(center.rgb,log2(1.0+entry)/13.0);
        }
    }
// @end
    if depth >= 0.9999999 { return center; }
    let point = reconstruct(s.uv, depth);
    let dist = distance(point, g.eye.xyz);
    var color = center.rgb;
// @if reflections
    if mode == 0u && g.options.x >= 2.0 && dist < 70.0 {
        color = reflectedLight(s, color, point, dist, depth);
    }
// @end
// @if indirect
    var ambient = vec4f(0);
    if g.effects.x > 0.0 || g.effects.y > 0.0 {
        ambient = filterIndirect(s.uv, dist);
        color *= 1.0 - min(0.86, ambient.a * g.effects.x);
        if g.effects.y > 0.0 {
            let pixel = vec2i(s.pos.xy);
            let albedo = linearize(textureLoad(baseTex, pixel, 0).rgb);
            let m = textureLoad(normalTex, pixel, 0);
            let v = safeUnit(g.eye.xyz - point);
            let nv = clamp(dot(unpackNormal(m.rg), v), 0.023, 1.0);
            let f0 = mix(vec3f(0.04), albedo, m.a);
            let diffuse = albedo * (1.0 - m.a) * (vec3f(1) - ggxEnergy(f0, m.b, nv).spec);
            color += diffuse * ambient.rgb * g.effects.y;
        }
    }
    if mode == 3u { return vec4f(vec3f(1.0 - saturate(ambient.a * 1.8)), center.a); }
    if mode == 4u { return vec4f(ambient.rgb * 2.0, center.a); }
// @else
    if mode == 3u { return vec4f(vec3f(1), center.a); }
    if mode == 4u { return vec4f(vec3f(0), center.a); }
// @end
    // Fog is integrated once, after compositing the two local effects.
    let fog = fogColor(safeUnit(point - g.eye.xyz));
    let lit = mix(fog, color, transmission(point.y, dist, g.eye.y));
    return vec4f(max(vec3f(0), lit), center.a);
}
