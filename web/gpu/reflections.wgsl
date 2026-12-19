// A miss keeps the original environment or world-space reflection.
// A hit carries the projected distance used to filter its HDR footprint,
// plus a distance in metres used for fog and range attenuation.
struct ScreenHit {
    uv: vec2f,
    axis: vec2f,
    span: f32,
    travel: f32,
    confidence: f32,
}

fn traceReflection(s: Screen, depth: f32, ray: vec3f, rough: f32) -> ScreenHit {
    let clip = g.clip * vec4f(ray, 0);
    if clip.w < -0.72 && rough > 0.36 { return ScreenHit(); }

    // UV and hardware depth are affine in world travel / destination clip w.
    // Matrices in Frame use OpenGL clip coordinates on both APIs.
    let slope = 2.0 * g.world[2].w;
    let invW = (2.0 * depth - 1.0) * g.world[2].w + g.world[3].w;
    var projected = vec2f(0.5, -0.5) * clip.xy - (s.uv - 0.5) * clip.w;
    var axis = vec2f(0.896, -0.444);
    if g.lens.z > 0.0 {
        // Match the eight camera jitter positions. Keep the ray stationary
        // without temporal history, including the first frame after a cut.
        let noise = screenGrain(s.pos.xy, g.size.y);
        let phase = f32(u32(g.options.w) & 7u);
        let angle = 2.0 * PI * fract(noise + phase * 0.375);
        axis = vec2f(cos(angle), -sin(angle));
        let spread = square(rough) * 0.111 * sqrt(fract(7.5 * noise + phase * 0.125));
        projected += axis * spread * vec2f(g.size.y * g.size.z, 1);
    }
    let delta = vec3f(projected, -clip.w * invW / slope);

    // Clip to the viewport and distance budget before the first depth read.
    let edge = select(s.uv, 1.0 - s.uv, projected > vec2f(0));
    let limit = edge / max(abs(projected), vec2f(0.00001));
    let ultra = g.options.x > 2.0;
    let reach = select(33.0, 54.0, ultra);
    let end = min(min(limit.x, limit.y), 1.0 / max(0.8, 1.0 / (reach * invW) + clip.w));
    let span = length(projected * g.size.xy);
    if span * end < 3.0 { return ScreenHit(); }

    let start = vec3f(s.uv, depth);
    let begin = 1.45 / span;
    let bias = 0.7 / span;
    let invZ = 1.0 / max(1.e-7, delta.z);
    var last = 0.0;
    var hit = 0.0;
    var gap = 0.0;
    var error = 0.0;
    var predict = end;
    let steps = select(11, 18, ultra);
    for (var i = 1; i <= steps; i++) {
        // Short steps near contact. In a long step, avoid jumping across a
        // thin feature if the preceding depth predicts a nearer crossing.
        let fraction = f32(i) / f32(steps);
        let a = min(predict, begin + (end - begin) * fraction * fraction);
        let q = start + delta * a;
        let d = q.z - textureLoad(depthTex, screenPixel(q.xy), 0);
        if d > 0.0 && last > 0.0 {
            hit = a;
            error = d;
            break;
        }
        last = select(0.0, a, d < 0.0);
        gap = -d;
        predict = select(end, a + bias - d * invZ, d < 0.0);
    }
    if hit == 0.0 { return ScreenHit(); }

    // Refine the crossing and reject foreground discontinuities using a
    // tolerance in metres, independent of the nonlinear depth encoding.
    let refinements = select(4, 5, ultra);
    for (var i = 0; i < refinements; i++) {
        let a = 0.5 * (last + hit);
        let q = start + delta * a;
        let d = q.z - textureLoad(depthTex, screenPixel(q.xy), 0);
        if d > 0.0 {
            hit = a;
            error = d;
        } else {
            last = a;
            gap = -d;
        }
    }
    let w = 1.0 / (invW * (1.0 - clip.w * hit));
    let penetration = error * (-slope) * w * w;
    let thickness = 0.075 + 0.009 * w + abs(clip.w) * (hit - last) * w * w * invW;
    if penetration >= thickness { return ScreenHit(); }

    let refined = mix(last, hit, gap / max(1.e-9, gap + error));
    let uv = s.uv + refined * projected;
    let travel = refined / (invW * (1.0 - clip.w * refined));
    let facing = dot(-ray, unpackNormal(textureLoad(normalTex, screenPixel(uv), 0).rg));
    let border = max(abs(uv.x - 0.5), abs(uv.y - 0.5));
    var weight = smoothstep(0.015, 0.28, facing);
    weight *= 1.0 - smoothstep(0.451, 0.5, border);
    weight *= 1.0 - smoothstep(0.66, 1.0, penetration / thickness);
    weight *= 1.0 - smoothstep(0.60, 0.72, -clip.w) * smoothstep(0.24, 0.36, rough);
    weight *= 1.0 - smoothstep(0.65 * reach, reach, travel);
    return ScreenHit(uv, axis, refined, travel, weight);
}

fn reflectedLight(s: Screen, color: vec3f, point: vec3f, dist: f32, depth: f32) -> vec3f {
    let pixel = vec2i(s.pos.xy);
    let material = textureLoad(normalTex, pixel, 0);
    let rough = material.b;
    let metal = material.a;
    let cutoff = mix(0.36, 0.60, saturate(metal * 1.42));
    if rough >= cutoff { return color; }
    let n = unpackNormal(material.rg);
    let view = safeUnit(g.eye.xyz - point);
    let nv = dot(n, view);
    let viewLimit = 1.0 - 0.088 * smoothstep(0.22, 0.4, rough);
    if nv < 0.025 || nv >= viewLimit { return color; }

    let ray = reflect(-view, n);
    let hit = traceReflection(s, depth, ray, rough);
    if hit.confidence <= 0.0 { return color; }
    if g.lake.z > 0.5 && point.y + ray.y * hit.travel < g.lake.x { return color; }
    var weight = hit.confidence * smoothstep(0.02, 0.15, nv);
    weight *= 1.0 - smoothstep(0.28, cutoff, rough);
    weight *= 1.0 - smoothstep(viewLimit - 0.06, viewLimit, nv);
    weight *= 1.0 - smoothstep(32.0, 70.0, dist);

    // Read the original lighting buffer to avoid recursive feedback.
    var light = tap(hit.uv);
    let radius = min(6.0, square(rough) * hit.span * g.size.y * 0.26);
    if radius > 0.5 {
        let x = radius * hit.axis * g.size.zw;
        let y = radius * vec2f(-hit.axis.y, hit.axis.x) * g.size.zw;
        let blur = tap(hit.uv + x) + tap(hit.uv - x) + tap(hit.uv + y) + tap(hit.uv - y);
        light = mix(light, blur * 0.25, 0.76 * smoothstep(0.5, 1.5, radius));
    }
    let clear = transmission(point.y + ray.y * hit.travel, hit.travel, point.y);
    light = mix(fogColor(ray), min(light, vec3f(8)), clear);

    // Replace the same Fresnel-weighted environment term as lighting.
    let base = textureLoad(baseTex, pixel, 0);
    let f0 = mix(vec3f(0.04), linearize(base.rgb), metal);
    let fresnel = mix(f0, max(vec3f(1.0 - rough), f0), fifthPower(1.0 - nv));
    let horizon = smoothstep(-0.14 - 0.68 * rough, 0.04 + 0.44 * rough, ray.y);
    let day = smoothstep(-0.2, 0.18, g.sun.y);
    var sky = mix(vec3f(0.09, 0.097, 0.1) * day, skyColor(ray, 8.2 * rough), horizon) * g.sunlight.w;
// @if radiance
    if g.radiance.w > 0.0 {
        sky = radianceSpecular(point, n, ray, rough, sky);
    }
// @end
    return color + weight * fresnel * (1.0 - rough * 0.53) * base.a * (light - sky);
}
