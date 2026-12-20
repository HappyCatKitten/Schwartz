// @if finishes
// Two oblique projections keep continuous plaster, limestone, patina and
// sandstone grain across adjoining faces. Fade detail above its footprint.
fn finishSurface(layer: f32, p: vec3f, footprint: f32,
                 base: ptr<function, vec3f>, n: ptr<function, vec3f>, rough: ptr<function, f32>) {
    let uv = vec2f(p.x + 0.653 * p.z, p.y - 0.779 * p.z);
    let k = vec2f(p.x - 0.619 * p.y, p.z + 0.73 * p.y);
    let broad = valueNoise(uv * 0.52) + valueNoise(k * 0.94) - 1.0;
    let cloud = valueNoise(k * 3.1 + 0.31 * broad) + valueNoise(uv * 7.7) - 1.0;
    let detail = 1.0 - smoothstep(0.005, 0.043, footprint);
    let grain = (valueNoise(uv * 83.1) + valueNoise(k * 57.17) - 1.0) * detail;
    let pit = smoothstep(0.43, 0.88, grain + 0.21 * cloud);
    var wear = 0.0;
    if layer == -2.0 {
        *base *= 0.974 + 0.065 * broad + 0.053 * cloud + 0.093 * grain - 0.25 * pit;
        wear = 0.081;
    } else if layer == -3.0 {
        let seam = valueNoise(vec2f(0.59 * uv.x, 9.0 * uv.y) + cloud * 0.11 + 0.41 * broad);
        *base *= 0.91 + 0.11 * broad + 0.061 * cloud + 0.163 * grain + 0.092 * seam - 0.27 * pit;
        wear = 0.095;
    } else if layer == -4.0 {
        let oxide = smoothstep(0.15, 0.79, broad + 0.38 * cloud + 0.36 * grain);
        *base = mix(*base, vec3f(0.11, 0.40, 0.334), oxide * 0.73);
        *rough = mix(*rough, 0.81, oxide);
        wear = 0.041;
    } else {
        let fault = vec2f(p.x + 0.71 * p.z, p.y + 0.081 * p.x + 0.13 * broad);
        let strata = valueNoise(fault * vec2f(0.13, 2.7));
        let rib = valueNoise(fault * vec2f(0.6, 9.0) + cloud * 0.5);
        *base *= vec3f(0.79, 0.71, 0.64) + vec3f(0.16, 0.18, 0.19) * (strata + rib + cloud + 1.6 * broad);
        *base *= 1.0 - 0.19 * smoothstep(0.79, 0.96, strata);
        wear = 0.24;
    }
    *n = safeUnit(*n + vec3f(grain, cloud * 0.36, pit - grain * 0.55) * wear);
    *rough = clamp(*rough + wear * (cloud + grain), 0.03, 1.0);
}
// @end

// @if coatings
fn coatPlane(v: vec3f, axis: u32) -> vec2f {
    if axis == 0u { return v.zy; }
    if axis == 1u { return v.xz; }
    return v.xy;
}
// @if weather
fn beadSlope(p: vec2f, size: f32, wet: f32, glass: bool) -> vec3f {
    let grid = p * size;
    let cell = floor(grid);
    let seed = hash2D(cell + 7.61);
    var q = fract(grid) - 0.5 + 0.502 * (vec2f(hash2D(cell), hash2D(cell + 31.7)) - 0.5);
    let radius = 0.073 + 0.17 * seed * seed;
    q.y *= select(0.94, 0.66 + 0.33 * seed, glass);
    let d = length(q) / radius;
    let weight = (1.0 - smoothstep(0.64, 1.18, d)) * smoothstep(0.33 - wet * 0.25, 0.45 - wet * 0.27, seed);
    var tail = 0.0;
    if glass {
        tail = smoothstep(0.86, 0.99, seed) * (1.0 - smoothstep(0.01, 0.048, abs(q.x)))
             * smoothstep(0.015, 0.16, q.y) * (1.0 - smoothstep(0.19, 0.35, q.y));
    }
    return vec3f(q * (weight / radius) + vec2f(q.x * 19.0 * tail, 0), max(tail, weight));
}
// @end

// Project in the moving mesh's local coordinates. The two pairs of
// derivatives come from the same triangle, even in the visibility pass.
fn coatSurface(glass: bool, v: Varyings, dx: vec3f, dy: vec3f, localX: vec3f, localY: vec3f,
               n: ptr<function, vec3f>, base: ptr<function, vec3f>,
               rough: ptr<function, f32>, metal: ptr<function, f32>) {
    let w = abs(v.localNormal);
    let axis = select(select(2u, 1u, w.y > w.z), 0u, w.x > max(w.y, w.z));
    let p = coatPlane(v.local, axis);
    let du = coatPlane(localX, axis);
    let dv = coatPlane(localY, axis);
    let pixel = max(length(du), length(dv));
    let detail = 1.0 - smoothstep(0.004, 0.038, pixel);
    let flake = (valueNoise(p * 337.0) + valueNoise(p * 594.0) - 1.0) * detail;
    let peel = valueNoise(p * 73.0) - 0.5;
    let fine = select(flake, 0.0, glass);
    *base *= 1.0 + 0.087 * fine;
    var wet = 0.0;
    var drop = vec3f(0);
// @if weather
    wet = g.weather.y * (0.69 + 0.31 * g.weather.x);
    if wet > 0.01 && detail > 0.01 {
        drop = beadSlope(p, select(34.0, 30.0, glass), wet, glass);
        drop += beadSlope(p + vec2f(0.31, 7.23), 67.0, wet, glass) * 0.66;
        drop *= wet * detail * select(0.88, 1.0, glass);
    }
// @end
    let slope = drop.xy * select(0.158, 0.247, glass) +
                vec2f(peel, fine) * select(0.014, 0.002, glass) * detail;
    let orientation = sign(du.x * dv.y - du.y * dv.x);
    let tangent = safeUnit(dx * dv.y - dy * du.y) * orientation;
    let bitangent = safeUnit(dy * du.x - dx * dv.x) * orientation;
    *n = safeUnit(*n + tangent * slope.x + bitangent * slope.y);
    *rough = clamp(*rough * (1.0 - 0.26 * wet) + fine * 0.038 - 0.03 * drop.z, 0.065, 0.66);
    *metal = mix(*metal, 0.0, min(0.8, drop.z));
    if glass { *base *= 0.74 + 0.13 * valueNoise(p * 1.7); }
}
// @end
