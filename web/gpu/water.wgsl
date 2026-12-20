// Planar water. The primary lighting pass computes sun visibility at the
// wave hit. Resolve replaces that signal with the water's log distance.
@group(0) @binding(21) var mirrorTex: texture_2d<f32>;

fn waterDistance(ray: vec3f, bed: f32) -> f32 {
// @if swell
    if g.swell.z != 0u { return swellHit(ray, bed); }
// @end
    if g.lake.z < 0.5 || ray.y >= -0.00001 || g.eye.y <= g.lake.x { return bed; }
    var hit = (g.lake.x - g.eye.y) / ray.y;
// @if ocean
    if g.lake.z > 2.5 && hit < bed + 2.0 { hit = seaHit(ray, hit); }
// @end
    return min(bed, hit);
}

fn waterSlope(p: vec2f) -> vec2f {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let du = 6.0 * f * (1.0 - f);
    let a = hash2D(i);
    let b = hash2D(i + vec2f(1,0));
    let c = hash2D(i + vec2f(0,1));
    let d = hash2D(i + 1.0);
    return du * (vec2f(b - a, c - a) + (a - b - c + d) * u.yx);
}

// XYZ is the world-space normal, W the concentration of surface foam.
fn lakeNormal(p: vec2f, dist: f32) -> vec4f {
    let time = g.eye.w * max(g.sky.z, 0.12);
    let a = vec2f(0.135, -0.063) * time;
    let b = vec2f(0.086, 0.112) * time;
    var grad = waterSlope(p * vec2f(0.61, 1.72) + a) * 0.43;
    grad += waterSlope(p * vec2f(2.4, 4.7) - b * 3.1) * 0.54;
    let close = 1.0 - smoothstep(24.0, 138.0, dist);
    if close > 0.0 {
        grad += waterSlope(p * vec2f(6.7, 14.2) + a * 8.6) * (0.51 * close);
        grad += waterSlope(p * vec2f(15.1, 29.3) + b * 14.4) * (0.28 * close);
    }
    grad += 0.18 * vec2f(sin(p.x * 3.1 + p.y * 5.7 + time), cos(p.y * 8.82 + p.x * 0.52 - 1.6 * time));
    grad *= 0.084 * g.lake.y;
    var froth = 0.0;
    for (var i = 0u; i < 8u; i++) {
        if f32(i) >= g.focus.z { break; }
        let hit = g.splashes[i];
        let delta = p - hit.xy;
        let age = hit.z;
        let r = length(delta);
        let x = r - 2.45 * age;
        if abs(x) > 1.5 || r < 0.0001 { continue; }
        let envelope = exp(-0.88 * age - square(x / (0.30 + 0.27 * age))) * hit.w;
        let phase = 18.6 * x + 4.4 * age;
        grad += delta / r * (0.245 * sin(phase) + 0.089 * sin(1.69 * phase)) * envelope;
        froth += saturate(1.0 - age * 2.7) * envelope * (0.47 + 0.36 * cos(phase));
    }
    return vec4f(safeUnit(vec3f(grad.x, 1, grad.y)), froth);
}

fn mirrorSample(q: vec2f) -> vec3f {
    return textureSampleLevel(mirrorTex, linearFilter, q, 0).rgb;
}
fn mirrorBorder(q: vec2f, width: f32) -> f32 {
    let d = min(q, 1.0 - q);
    return smoothstep(0.0, width, min(d.x, d.y));
}
fn lakeColor(uv: vec2f, ray: vec3f, dist: f32, thickness: f32, shade: f32) -> vec3f {
// @if ocean
    if g.lake.z > 2.5 { return seaColor(uv, ray, dist, thickness, shade); }
// @end
    let p = g.eye.xyz + ray * dist;
// @if weather
    if g.lake.z>1.5 {return weatherFilm(uv,p.xz,dist,ray);}
// @end
    let wave = lakeNormal(p.xz, dist);
    let n = wave.xyz;
    let nv = saturate(dot(n, -ray));
    let f = 0.024 + 0.976 * fifthPower(1.0 - nv);
    let specRay = reflect(ray, n);
    // World-space XZ waves are unchanged. Only screen offsets have inverted Y.
    let offset = n.xz * vec2f(1, -1) * (0.063 + 0.18 * nv);
    let q = uv + offset * vec2f(0.8, 1.6);
    var reflection = skyColor(specRay, 2.4);
    if g.lake.w > 0.5 { reflection = mix(reflection, mirrorSample(q), mirrorBorder(q, 0.033)); }
    var refractedUV = uv + offset * saturate(thickness) * 0.38;
    let depth = textureLoad(depthTex, screenPixel(refractedUV), 0);
    if reconstruct(refractedUV, depth).y > g.lake.x { refractedUV = uv; }
    let bed = tap(refractedUV);
    let atten = exp(-vec3f(1.43, 0.56, 0.476) * (max(0.0, thickness) * 0.82));
    let scatter = linearize(g.water.rgb) * (0.26 + shade * 0.78) * skyLight();
    let refracted = mix(scatter, bed * vec3f(0.81, 0.96, 0.94), atten);
    let mu = saturate(dot(specRay, g.sun.xyz));
    let spec = pow(mu, 725.0) * 1.38 + pow(mu, 95.0) * 0.106;
    let pattern = valueNoise(p.xz * 4.6 + g.eye.w * 0.115) + 0.4 * valueNoise(p.xz * 14.0 + n.xz * 5.0);
    let edge = (1.0 - smoothstep(0.03, 0.81, thickness * max(0.29, -ray.y))) * smoothstep(0.5, 1.2, pattern);
    let color = mix(refracted, reflection, f) + sunlight() * (spec * shade);
    return mix(color, vec3f(0.46, 0.56, 0.54) * (0.39 + 0.61 * shade), saturate(edge * 0.44 + wave.w));
}
