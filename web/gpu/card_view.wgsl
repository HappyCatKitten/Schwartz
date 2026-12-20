// Diagnostic views use the same rendered data as the beauty path. A pink
// guide pixel marks a missing surface, dark violet lies outside the volume.
fn displayCardLight(light: vec3f) -> vec3f {
    return light / (0.36 + light);
}

@fragment fn cardView(s: Screen) -> @location(0) vec4f {
    let depth = textureLoad(depthTex, vec2i(s.pos.xy), 0);
    let p = reconstruct(s.uv, depth);
    let alpha = log2(1.0 + distance(p, g.eye.xyz)) / 13.0;
    if depth >= 0.999999 { return vec4f(0.002, 0.003, 0.006, alpha); }
    if g.cardHi.w < 1.5 {
        var st = probeUV(s.uv) / vec2f(textureDimensions(probeHistory));
// @if adaptive_probes
        if g.adaptive.y > 0.0 {
            st.x = min(st.x,(g.adaptive.x-0.5)/f32(textureDimensions(probeHistory).x));
            let cell = vec2i(floor(vec2f(s.uv.x,1.0-s.uv.y) * g.size.xy / g.cardFlags.z));
            let slot = extraSlot(cell);
            if slot.x >= 0 {
                let info = extraMetadata(slot);
                if info.x > 0.0 && all(vec2i(s.pos.xy) == extraPixel(cell, info.x)) {
                    return vec4f(1,0.72,0.1,alpha);
                }
            }
        }
// @end
        let value = textureSampleLevel(probeHistory, linearFilter, st, 0);
        return vec4f(displayCardLight(exp2(value.rgb * 4.0) - 1.0), alpha);
    }
// @if reflections
    if g.cardHi.w < 2.5 {
        let lit = textureSampleLevel(glossyCards, linearFilter, s.uv, 0);
        return vec4f(displayCardLight((exp2(lit.rgb * 6.0) - 1.0) * lit.a), alpha);
    }
// @end
    let grid = (p - g.cardOrigin.xyz) * g.cardOrigin.w;
    if !insideCards(grid) { return vec4f(0.024, 0.014, 0.042, alpha); }
    let record = cardRecord(vec3i(grid));
    let missing = vec4f(select(vec3f(0.9,0.008,0.28), vec3f(0.001), g.cardHi.w >= 3.5), alpha);
    if record.w != 0 { return missing; }
    let local = fract(grid);
// @if layered_cards
    let best = pointCard(record, local, normalize(g.eye.xyz - p), false);
    let card = best.xy;
    let axis = best.z;
// @else
    let card = cardAddress(record);
    let axis = cardAxis(card);
// @end
    let quadrant = cardQuadrant(local, axis);
    let at = 2 * card + quadrant;
    let lit = textureLoad(litCards, at, 0);
    if lit.a == 0.0 { return missing; }
    if g.cardHi.w > 3.5 { return vec4f(displayCardLight(decodeCardLight(lit)), alpha); }
    let surface = textureLoad(cardNormal, at, 0);
    if surface.b <= 0.0 { return missing; }
    let normal = unpackNormal(surface.xy);
    let center = cardPoint(quadrant, textureLoad(cardBase, at, 0).a, axis);
    if abs(dot(normal, center - local)) > 0.17 { return missing; }
    let axes = array(vec3f(0.8, 0.33, 0.06), vec3f(0.08, 0.74, 0.38), vec3f(0.04, 0.3, 0.85));
    let st = cardUV(local, axis);
    let edges = min(st, 1.0 - st);
    let margin = min(edges.x, edges.y);
    return vec4f(axes[axis] * (0.38 + 0.62 * surface.b) * (0.52 + 0.48 * smoothstep(0.0,0.04,margin)), alpha);
}
