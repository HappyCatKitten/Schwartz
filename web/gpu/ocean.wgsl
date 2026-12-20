// Deep-water dispersion. Four long wave trains move the intersection.
// Shorter waves change the normal and fade before the pixel footprint
// can undersample them.
// @if landscapes
@group(0) @binding(37) var lightmaps: texture_2d_array<f32>;
@group(0) @binding(65) var atlasSampler: sampler;
// @end
fn swell(p: vec2f, time: f32) -> vec3f {
    let kx = vec4f(0.281, 0.491, 0.672, -0.177);
    let kz = vec4f(0.183, -0.028, 0.727, 0.522);
    let amplitude = vec4f(0.122, 0.091, 0.052, 0.044);
    let phase = kx * p.x + kz * p.y - vec4f(1.813, 2.197, 3.116, 2.326) * time;
    let dx = amplitude * cos(phase);
    return vec3f(dot(kx, dx), dot(kz, dx), dot(amplitude, sin(phase))) * g.lake.y;
}

fn seaHit(ray: vec3f, dist: f32) -> f32 {
    if dist > 1800.0 { return dist; }
    let time = g.eye.w * max(g.sky.z, 0.05);
    let p = g.eye.xz + ray.xz * dist;
    let lift = swell(p, time).z;
    let fade = smoothstep(0.021, 0.22, -ray.y);
    // Bound a single Newton refinement so tangent hits at the horizon
    // cannot jump across a wave train from frame to frame.
    var travel = lift / max(0.14, -ray.y);
    let surface = swell(p - ray.xz * travel, time);
    travel += (surface.z + travel * ray.y) / max(0.14, dot(surface.xy, ray.xz) - ray.y);
    return max(0.02, dist - fade * clamp(travel, -2.0, 2.0));
}

fn seaNormal(p: vec2f, dist: f32, time: f32) -> vec4f {
    let longWave = swell(p, time);
    let advect = vec2f(0.65, 0.31) * time;
    var q = p - longWave.xy * 2.7;
    var s = waterSlope(q * vec2f(0.37, 0.19) - advect * 0.73) * 0.104;
    s += waterSlope(q.yx * vec2f(0.71, 0.81) - advect.yx * 0.88).yx * 0.083;
    let close = 1.0 - smoothstep(80.0, 660.0, dist);
    let fine = 1.0 - smoothstep(20.0, 155.0, dist);
    q += s * 1.04;
    s += waterSlope(q * vec2f(1.88, 2.32) - advect * 1.8) * (0.081 * close);
    s += waterSlope(q * vec2f(4.33, 6.45) + advect.yx * 2.1) * (0.059 * fine);
    s += waterSlope(q * vec2f(13.13, 15.73) - advect * 3.4) * (0.041 * fine * fine);
    let total = (longWave.xy + s * g.lake.y) * (1.0 - smoothstep(280.0, 1850.0, dist));
    let foam = smoothstep(0.165, 0.348, length(total)) * smoothstep(0.055, 0.185, longWave.z)
             * (1.0 - smoothstep(180.0, 685.0, dist));
    return vec4f(safeUnit(vec3f(-total.x, 1, -total.y)), foam);
}

fn seaColor(uv: vec2f, ray: vec3f, dist: f32, thickness: f32, sun: f32) -> vec3f {
// @if swell
    if g.swell.z != 0u { return swellColor(uv, ray, dist, thickness, sun); }
// @end
    let p = g.eye.xyz + ray * dist;
    let time = g.eye.w * max(0.05, g.sky.z);
    let wave = seaNormal(p.xz, dist, time);
    let n = wave.xyz;
    let r = reflect(ray, n);
    let nv = saturate(dot(n, -ray));
    let glancing = saturate(-ray.y);
    let f = (0.0204 + 0.9796 * fifthPower(1.0 - max(nv, glancing * 0.42)))
          * (1.0 - 0.56 * smoothstep(230.0, 1300.0, dist));

    // Project the wave onto camera right and forward. WebGPU screen Y
    // increases down the image, unlike the vertical world coordinate.
    let centerRay = safeUnit(reconstruct(vec2f(0.5), 0.98) - g.eye.xyz);
    let forward = safeUnit(vec3f(centerRay.x, 0.0, centerRay.z + 0.0001));
    let warp = vec2f(dot(n.xz, vec2f(-forward.z, forward.x)), -dot(n.xz, forward.xz));
    let q = uv + warp * vec2f(0.125, 0.33) * (0.52 + nv);
    let sky = skyColor(safeUnit(vec3f(r.x, abs(r.y), r.z)), 2.1);
    var reflected = sky;
    if g.lake.w > 0.5 {
        let stretch = vec2f(0.0002, -0.0014 - 0.0048 * (1.0 - nv));
        let image = mirrorSample(q) * 0.5 + 0.25 * (mirrorSample(q + stretch) + mirrorSample(q - stretch));
        reflected = mix(sky, image, mirrorBorder(q, 0.042) * 0.96);
    }

    var shade = sun;
    var shelter = 1.0;
// @if landscapes
    if land[3].a > 0.0 {
        // This lookup is in author-space XZ, independent of screen origin.
        let at = (p.xz - vec2f(land[4].a, land[5].a)) * land[6].a;
        let transfer = textureSampleLevel(lightmaps, atlasSampler, at, i32(land[3].a) - 1, 0);
        let edge = abs(at * 2.0 - 1.0);
        let weight = 1.0 - smoothstep(0.97, 0.999, max(edge.x, edge.y));
        shade = mix(shade, transfer.g, weight);
        shelter = mix(1.0, transfer.r, weight);
    }
// @end
// @if storm_sky
    shade*=stormVisibility();
// @end
    var refractedUV = clamp(uv - warp * 0.096 * saturate(thickness * 0.42), vec2f(0.001), vec2f(0.999));
    let bedDepth = textureLoad(depthTex, screenPixel(refractedUV), 0);
    let samplePos = reconstruct(refractedUV, bedDepth);
    if samplePos.y > p.y || dot(samplePos - p, ray) < 0.0 { refractedUV = uv; }
    var bed = tap(refractedUV);
    let depth = max(0.0, thickness * glancing);
    let path = min(110.0, mix(thickness, depth, 0.46));
    let trans = exp(-vec3f(0.69, 0.245, 0.201) * path);
    let shallows = 1.0 - smoothstep(0.0, 10.0, depth);
    let silt = valueNoise(p.xz * 0.012 + 0.28 * n.xz) * 0.74 + valueNoise(p.xz * 0.031) * 0.26;
    let deep = linearize(g.water.rgb) * vec3f(0.67, 0.61, 0.86);
    let scatter = mix(deep, vec3f(0.014, 0.42, 0.35), shallows * (0.38 + 0.49 * silt))
                * (0.19 * shelter + 0.86 * shade);
    if depth < 7.0 {
        let caustic = p.xz - n.xz * 0.5;
        let ridges = waterSlope(caustic * 1.26 + time * 0.27) + 0.6 * waterSlope(caustic * 1.77 - time * 0.39);
        let light = exp(-4.4 * abs(ridges.x * ridges.y));
        bed *= vec3f(0.83, 0.94, 0.98) * (0.73 + 0.83 * light * shade);
    }
    let transmitted = mix(scatter, bed, trans);
    let h = safeUnit(g.sun.xyz - ray);
    let nh = saturate(dot(n, h));
    let vh = saturate(dot(-ray, h));
    let a2 = square(0.053 + 0.083 * smoothstep(120.0, 800.0, dist));
    let micro = a2 / (PI * square(1.0 - nh * nh * (1.0 - a2)));
    var glitter = min(4.5, micro * (0.02 + 0.98 * fifthPower(1.0 - vh)) / (4.0 * max(nv, 0.09)));
// @if storm_sky
    glitter*=stormVisibility();
// @end
    let color = mix(transmitted, reflected, f) + sunlight() * (glitter * shade);

    let wind = vec2f(0.54, 0.18) * time;
    let grains = valueNoise(p.xz * 3.71 - wind + n.xz) + 0.41 * valueNoise(p.xz * 11.37 + wind * 1.4);
    let breaker = 0.34 + 0.17 * sin(5.3 * depth - 0.86 * time) + 0.16 * valueNoise(p.xz * 0.91);
    let line = 1.0 - smoothstep(breaker * 0.13, breaker + 0.25, depth);
    let foam = wave.w + line * smoothstep(0.37, 1.05, grains);
    return mix(color, vec3f(0.67, 0.82, 0.83) * (0.35 + 1.12 * shade), saturate(foam * 0.79));
}
