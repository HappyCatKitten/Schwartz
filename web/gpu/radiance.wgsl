// Rust writes the same 288 x 336 RGBA8 atlas to both browser backends.
// Rows are data addresses. Render-target UV orientation does not apply.
@group(0) @binding(11) var radianceAtlas: texture_2d<f32>;

fn fieldCell(cell: vec3i) -> vec4f {
    // Surface cells occupy rows 0..191 in six columns of XZ slices.
    let tile = vec2i(cell.y % 6, cell.y / 6);
    return textureLoad(radianceAtlas, cell.xz + tile * 48, 0);
}

fn fieldCoverage(point: vec3f) -> f32 {
    let edge = min(point, vec3f(48, 24, 48) - point);
    return smoothstep(2.5, 6.5, min(edge.x, min(edge.y, edge.z)));
}

fn fieldDiffuse(point: vec3f, n: vec3f, hemisphere: vec3f, row: i32) -> vec4f {
    let coverage = fieldCoverage(point);
    if (coverage <= 0.0) { return vec4f(hemisphere,0); }
    let biased = point + n * 1.03;
    let grid = clamp((biased - 1.5) * 0.5, vec3f(0), vec3f(22.999, 10.999, 22.999));
    let corner = vec3i(grid);
    let blend = fract(grid);
    let axes = n * n;
    // One of each pair of signed faces. Six bands of 24 rows start at row 192.
    let faces = select(vec3i(0, 2, 4), vec3i(1, 3, 5), n < vec3f(0));
    var value = vec4f(0);
    var total = 0.0;
    for (var i = 0; i < 8; i++) {
        let offset = vec3i(i & 1, (i >> 1u) & 1, i >> 2u);
        let factors = mix(1.0 - blend, blend, vec3f(offset));
        var weight = factors.x * factors.y * factors.z;
        let index = corner + offset;
        let center = vec3f(index) * 2.0 + 1.5;
        // Suppress probes on the back of the receiver and inside solid cells.
        weight *= smoothstep(-0.15, 0.65, dot(n, center - point));
        if (weight < 0.0001) { continue; }
        let texel = vec2i(index.x + index.y * 24, row + 192 + index.z);
        let x = textureLoad(radianceAtlas, texel + vec2i(0, faces.x * 24), 0);
        if (x.a == 0.0) { continue; }
        let y = textureLoad(radianceAtlas, texel + vec2i(0, faces.y * 24), 0);
        let z = textureLoad(radianceAtlas, texel + vec2i(0, faces.z * 24), 0);

        // Each alpha stores two directional wall flags over six sky bits.
        // Fade probes as a sample moves beyond an intervening wall.
        let info = vec3i(vec3f(x.a, y.a, z.a) * 255.0 + 0.5);
        let delta = biased - center;
        let side = select(vec3i(1), vec3i(2), delta >= vec3f(0));
        let blocked = ((info >> vec3u(6)) & side) != vec3i(0);
        let falloff = smoothstep(vec3f(0.35), vec3f(1.08), abs(delta));
        let visibility = 1.0 - select(vec3f(0), falloff, blocked);
        weight *= visibility.x * visibility.y * visibility.z;

        let sky = (vec3f(info & vec3i(63)) - 1.0) * (1.0 / 62.0);
        let light = (x.rgb * x.rgb * axes.x + y.rgb * y.rgb * axes.y + z.rgb * z.rgb * axes.z) * 8.0;
        value += vec4f(light, dot(sky, axes)) * weight;
        total += weight;
    }
    value /= max(total, 0.0001);
    // Keep sky strength independent of energy returned by local emitters.
    let reliable = smoothstep(0.0, 0.17, total);
    let openSky = mix(0.28, saturate(value.a), reliable);
    let ambient = hemisphere * mix(0.14, 1.0, openSky)
                + value.rgb * clamp(g.effects.y, 0.0, 2.0) * reliable;
    return vec4f(mix(hemisphere, ambient, coverage), coverage * reliable);
}

fn radianceWithConfidence(p: vec3f, n: vec3f, hemisphere: vec3f) -> vec4f {
    let fine = (p - g.radiance.xyz) * g.radiance.w;
// @if radiance_stream
    if (textureDimensions(radianceAtlas, 0).y > 336u) {
        let levelData = round(textureLoad(radianceAtlas, vec2i(0, 672), 0) * 255.0);
        let coarse = (fine + levelData.xyz) * 0.25;
        if (levelData.w == 2.0) { return fieldDiffuse(coarse, n, hemisphere, 336); }
        let coverage = fieldCoverage(fine);
        if (levelData.w == 3.0 && coverage < 1.0) {
            let broad = fieldDiffuse(coarse, n, hemisphere, 336);
            if (coverage <= 0.0) { return broad; }
            let base = vec4f(hemisphere, 0);
            // Each field already fades to the hemisphere. Only the uncovered
            // fraction takes the coarse correction, including confidence.
            return fieldDiffuse(fine, n, hemisphere, 0) + (broad - base) * (1.0 - coverage);
        }
    }
// @end
    return fieldDiffuse(fine, n, hemisphere, 0);
}

fn radianceDiffuse(p: vec3f, n: vec3f, hemisphere: vec3f) -> vec3f {
    return radianceWithConfidence(p,n,hemisphere).rgb;
}

fn fieldNeighbor(cell: vec3i, center: vec3f) -> vec3f {
    let readout = fieldCell(clamp(cell, vec3i(0), vec3i(47, 23, 47)));
    return select(center, readout.rgb * readout.rgb * 8.0, readout.a > 0.0);
}

fn radianceSpecular(p: vec3f, n: vec3f, ray: vec3f, rough: f32, environmentColor: vec3f) -> vec3f {
    if (rough >= 0.58 || g.options.x < 0.5) { return environmentColor; }
    let point = (p - g.radiance.xyz) * g.radiance.w;
    let coverage = fieldCoverage(point) * smoothstep(1.0, 1.7, g.radiance.w);
    if (coverage <= 0.0) { return environmentColor; }

    // Traverse world cells in ray order, including surfaces outside the frustum.
    let origin = point + n * 0.83 + ray * 0.20;
    var cell = vec3i(floor(origin));
    let stepAxis = vec3i(sign(ray));
    let interval = 1.0 / max(abs(ray), vec3f(1.e-6));
    let fraction = fract(origin);
    var crossing = select(fraction, 1.0 - fraction, ray >= vec3f(0)) * interval;
    let filtered = g.options.x >= 2.0;
    let steps = select(14, 25, filtered);
    for (var k = 0; k < steps; k++) {
        let t = min(crossing.x, min(crossing.y, crossing.z));
        let change = crossing <= vec3f(t);
        cell += select(vec3i(0), stepAxis, change);
        crossing += select(vec3f(0), interval, change);
        if (any(cell < vec3i(0)) || any(cell >= vec3i(48, 24, 48))) { break; }
        let hit = fieldCell(cell);
        if (hit.a <= 0.0) { continue; }
        var light = hit.rgb * hit.rgb * 8.0;
        if (filtered) {
            // Bilinear footprint on the hit plane. Empty neighbours keep the
            // original hit, avoiding dark outlines along exposed edges.
            let relative = origin + t * ray - vec3f(cell) - 0.5;
            let a = select(vec3i(1, 0, 0), vec3i(0, 1, 0), change.x);
            let b = select(vec3i(0, 0, 1), vec3i(0, 1, 0), change.z);
            let f = vec2f(dot(relative, vec3f(a)), dot(relative, vec3f(b)));
            let du = select(a, -a, f.x < 0.0);
            let dv = select(b, -b, f.y < 0.0);
            let u = fieldNeighbor(cell + du, light);
            let v = fieldNeighbor(cell + dv, light);
            let d = fieldNeighbor(cell + du + dv, light);
            let fine = mix(mix(light, u, abs(f.x)), mix(v, d, abs(f.x)), abs(f.y));
            let blur = smoothstep(0.13, 0.93, t * rough * rough);
            let broad = (light * 2.0 + u + v + fieldNeighbor(cell - du, light)
                       + fieldNeighbor(cell - dv, light)) / 6.0;
            light = mix(fine, broad, blur);
        }
        let edge = fieldCoverage(vec3f(cell) + 0.5);
        let fade = 1.0 - smoothstep(0.61, 1.0, f32(k + 1) / f32(steps));
        let strength = (1.0 - smoothstep(0.14, 0.58, rough)) * 0.84;
        return mix(environmentColor, light, coverage * edge * fade * strength);
    }
    return environmentColor;
}
