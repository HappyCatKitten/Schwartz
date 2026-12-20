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

    // UV and depth are affine in world travel / destination clip w.
    // Keep this ray fixed. Only the reconstruction kernel rotates.
    let slope = 2.0 * g.world[2].w;
    let invW = (2.0 * depth - 1.0) * g.world[2].w + g.world[3].w;
    let projected = vec2f(0.5, -0.5) * clip.xy - (s.uv - 0.5) * clip.w;
    let delta = vec3f(projected, -clip.w * invW / slope);
    let edge = select(s.uv, 1.0 - s.uv, projected > vec2f(0));
    let limit = (edge - 0.5 * g.size.zw) / max(abs(projected), vec2f(0.00001));
    let ultra = g.options.x > 2.0;
    let reach = select(33.0, 54.0, ultra);
    let end = min(min(limit.x, limit.y), 1.0 / max(0.8, 1.0 / (reach * invW) + clip.w));
    let span = length(projected * g.size.xy);
    if span * end < 3.0 { return ScreenHit(); }
    let start = vec3f(s.uv, depth);
    let begin = 1.35 / span;
    let bias = 0.7 / span;
    let invZ = 1.0 / max(1.e-7, delta.z);
    var last = 0.0;
    var hit = 0.0;
    var gap = 0.0;
    var error = 0.0;
// @if hierarchical_reflections
    // Thin distant targets benefit most on sharp, receding rays.
    // Wide footprints, short segments and rays towards the camera
    // retain the original tracer and its perspective step predictor.
    if arrayLength(&reflectionMin)>1u && clip.w>0.0 && rough<0.30 && span*end>24.0 {
        let found = walkReflection(start,delta,span,end,ultra);
        if found.x<0.0 {return ScreenHit();}
        last = found.x;
        hit = found.x;
        error = found.y;
    }
    if hit==0.0 {
// @end
    var predict = end;
    let steps = select(12, 20, ultra);
    for (var i = 0; i <= steps; i++) {
        let a = min(predict, mix(begin, end, square(f32(i)/f32(steps))));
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
// @if hierarchical_reflections
    }
// @end

    // Refine to a subpixel bracket and use the projected texel size on
    // the hit plane to reject disjoint foreground geometry in metres.
    let refinements = select(5, 6, ultra);
    for (var i = 0; i < refinements; i++) {
        if (hit - last) * span < 0.35 { break; }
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
    let invHit = invW * (1.0 - clip.w * hit);
    let w = 1.0 / invHit;
    let penetration = w - 1.0 / (invHit - error*slope);
    let pixel = 2.0 * g.size.w * length(g.world[1].xyz) * w;
    let bracket = abs(clip.w) * (hit - last) * w * w * invW;
    let sampleUV = s.uv + hit*projected;
    let surface = unpackNormal(textureLoad(normalTex, screenPixel(sampleUV), 0).rg);
    let toPixel = safeUnit(reconstruct(sampleUV, 0.98) - g.eye.xyz);
    let incidence = max(0.12, abs(dot(surface, toPixel)));
    let thickness = 0.015 + min(0.27, 2.0*pixel/incidence) + min(0.16, bracket);
    if penetration >= thickness { return ScreenHit(); }

    var refined = mix(last, hit, gap / max(1.e-9, gap + error));
    let split = abs(gap + error - delta.z*(hit-last)) * (-slope) * w*w;
    if split > thickness { refined = hit; }
    let uv = s.uv + refined * projected;
    let travel = refined / (invW * (1.0 - clip.w * refined));
    let facing = dot(-ray, unpackNormal(textureLoad(normalTex, screenPixel(uv), 0).rg));
    var weight = smoothstep(0.02, 0.26, facing) * smoothstep(1.35, 3.8, refined*span);
    weight *= 1.0 - smoothstep(0.48, 1.0, penetration / thickness);
    weight *= 1.0 - smoothstep(0.60, 0.72, -clip.w) * smoothstep(0.24, 0.36, rough);
    weight *= 1.0 - smoothstep(0.65 * reach, reach, travel);
    let border = min(uv, 1.0-uv) * g.size.xy;
    weight *= smoothstep(1.0, max(4.0, g.size.y*(0.03+0.09*square(rough))), min(border.x, border.y));
    var axis = vec2f(0.896, -0.444);
    if g.lens.z > 0.0 {
        let noise = screenGrain(s.pos.xy, g.size.y);
        let phase = f32(u32(g.options.w) & 7u);
        let angle = 2.0 * PI * fract(noise + phase * 0.375);
        axis = vec2f(cos(angle), -sin(angle));
    }
    return ScreenHit(uv, axis, refined, travel, weight);
}

struct ReflectionPlane {
    normal: vec3f,
    center: vec2f,
    slope: vec2f,
    invW: f32,
}

// Validate each texel before combining HDR colours. A hardware bilinear
// lookup could pull a bright foreground sample into a background hit.
fn reflectionTap(plane: ReflectionPlane, pixel: vec2f, amount: f32) -> vec4f {
    if any(pixel < vec2f(0)) || any(pixel >= g.size.xy) { return vec4f(0); }
    let at = vec2i(pixel);
    let depth = textureLoad(depthTex, at, 0);
    let offset = pixel - plane.center;
    let prediction = dot(offset, plane.slope);
    let expected = plane.invW + clamp(prediction, -0.15*plane.invW, 0.15*plane.invW);
    let tolerance = plane.invW * (0.004 + g.size.w*(2.5 + length(offset)));
    let actual = (2.0*depth-1.0) * g.world[2].w + g.world[3].w;
    let residual = abs(actual - expected);
    if depth >= 0.9999999 || residual >= tolerance { return vec4f(0); }
    let agreement = dot(plane.normal, unpackNormal(textureLoad(normalTex, at, 0).rg));
    let weight = amount * (1.0 - smoothstep(0.3, 1.0, residual/tolerance)) *
                 smoothstep(0.05, 0.78, agreement);
    return vec4f(textureLoad(source, at, 0).rgb, 1) * weight;
}

fn reflectionGather(s: Screen, hit: ScreenHit, relative: vec3f, n: vec3f, nv: f32, rough: f32) -> vec4f {
    let pixel = hit.uv*g.size.xy;
    let center = floor(pixel);
    let normal = unpackNormal(textureLoad(normalTex, vec2i(center), 0).rg);
    let d = textureLoad(depthTex, vec2i(center), 0);
    let invW = (2.0*d-1.0)*g.world[2].w + g.world[3].w;
    let distanceToPlane = dot(normal, relative);
    var slope = vec2f(0);
    if abs(distanceToPlane) > 0.03 {
        let gradient = vec2f(dot(normal,g.world[0].xyz), -dot(normal,g.world[1].xyz));
        slope = 2.0 * gradient * g.size.zw / distanceToPlane;
    }
    let plane = ReflectionPlane(normal, center, slope, invW);
    let corner = floor(pixel-0.5);
    let f = fract(pixel-0.5);
    let radius = square(rough)*hit.span*g.size.y*0.43;
    let blur = 0.81 * smoothstep(0.45, 2.0, radius);
    var sum = vec4f(0);
    for (var i=0; i<4; i++) {
        let shift = vec2f(f32(i&1), f32(i>>1u));
        let w = mix(1.0-f, f, shift);
        sum += reflectionTap(plane, corner+shift, w.x*w.y*(1.0-blur));
    }
    if blur > 0.0 {
        let direction = g.clip * vec4f(n, 0);
        var major = (vec2f(0.5,-0.5)*direction.xy - (s.uv-0.5)*direction.w)*g.size.xy;
        if dot(major,major) > 0.0001 { major = normalize(major); }
        else { major = vec2f(1,0); }
        let minor = vec2f(-major.y,major.x) * mix(0.48, 1.0, nv);
        let count = select(4,8,g.options.x>2.0);
        let size = min(radius, select(8.0,12.0,count==8));
        var axis = hit.axis;
        for(var i=0; i<count; i++) {
            let offset = (axis.x*major+axis.y*minor) * (size*sqrt((f32(i)+0.5)/f32(count)));
            sum += reflectionTap(plane, floor(pixel+offset), blur/f32(count));
            axis = vec2f(-0.73737*axis.x+0.67549*axis.y,-0.67549*axis.x-0.73737*axis.y);
        }
    }
    return vec4f(sum.rgb/max(sum.w,0.0001), smoothstep(0.08,0.84,sum.w));
}

fn reflectedLight(s: Screen, color: vec3f, point: vec3f, dist: f32, depth: f32) -> vec3f {
    let pixel = vec2i(s.pos.xy);
    let material = textureLoad(normalTex, pixel, 0);
    let metal = material.a;
// @if material_layers
    let n = unpackNormal(material.rg);
    let view = safeUnit(g.eye.xyz - point);
    let nv = dot(n, view);
    let baked = readLayer(textureLoad(irradianceTex,pixel,0),n,max(nv,0.023));
    let rough = layerFilter(material.b,metal);
// @else
    let rough = material.b;
// @end
    let cutoff = mix(0.43, 0.62, saturate(metal * 1.42));
    if rough >= cutoff { return color; }
// @if material_layers
// @else
    let n = unpackNormal(material.rg);
    let view = safeUnit(g.eye.xyz - point);
    let nv = dot(n, view);
// @end
    let viewLimit = 1.0 - 0.088 * smoothstep(0.22, 0.4, rough);
// @if surface_cache
    if nv < 0.025 || (nv >= viewLimit && g.cardFlags.y == 0.0) { return color; }
// @else
    if nv < 0.025 || nv >= viewLimit { return color; }
// @end

    let ray = reflect(-view, n);
// @if surface_cache
    var hit = traceReflection(s, depth, ray, rough);
    if g.lake.z > 0.5 && point.y + ray.y * hit.travel < g.lake.x { hit.confidence = 0.0; }
    var world = vec4f(0);
    if g.cardFlags.y > 0.0 && hit.confidence < 0.999 {
        world = glossyGather(s.uv, point, n, dist);
    }
    if hit.confidence <= 0.0 && world.a <= 0.0 { return color; }
// @else
    let hit = traceReflection(s, depth, ray, rough);
    if hit.confidence <= 0.0 { return color; }
    if g.lake.z > 0.5 && point.y + ray.y * hit.travel < g.lake.x { return color; }
// @end
    var weight = hit.confidence * smoothstep(0.02, 0.15, nv);
    weight *= 1.0 - smoothstep(0.28, cutoff, rough);
    weight *= 1.0 - smoothstep(viewLimit - 0.06, viewLimit, nv);
    weight *= 1.0 - smoothstep(32.0, 70.0, dist);

// @if surface_cache
    var filtered = vec4f(0);
    if weight > 0.0 { filtered = reflectionGather(s, hit, point + ray*hit.travel - g.eye.xyz, n, nv, rough); }
// @else
    let filtered = reflectionGather(s, hit, point + ray*hit.travel - g.eye.xyz, n, nv, rough);
// @end
    weight *= filtered.w;
    let clear = transmission(point.y + ray.y * hit.travel, hit.travel, point.y);
    let light = mix(fogColor(ray), min(filtered.rgb, vec3f(8)), clear);

    // Replace the same Fresnel-weighted environment term as lighting.
    let base = textureLoad(baseTex, pixel, 0);
    let f0 = mix(vec3f(0.04), linearize(base.rgb), metal);
// @if material_layers
    let fresnel = layerEnvironment(ggxEnergy(f0,material.b,nv).spec);
// @else
    let fresnel = ggxEnergy(f0, rough, nv).spec;
// @end
    let horizon = smoothstep(-0.14 - 0.68 * rough, 0.04 + 0.44 * rough, ray.y);
    let day = smoothstep(-0.2, 0.18, g.sun.y);
// @if surfaces
// @if material_layers
// @else
    let baked = textureLoad(irradianceTex,pixel,0);
// @end
    var sky = mix(vec3f(0.09, 0.097, 0.1) * day, skyColor(ray, 8.2 * rough), horizon) * skyLight();
// @if radiance
    if baked.a == 0.0 && g.radiance.w > 0.0 {
        sky = radianceSpecular(point, n, ray, rough, sky);
    }
// @end
// @else
    var sky = mix(vec3f(0.09, 0.097, 0.1) * day, skyColor(ray, 8.2 * rough), horizon) * g.sunlight.w;
// @if radiance
    if g.radiance.w > 0.0 {
        sky = radianceSpecular(point, n, ray, rough, sky);
    }
// @end
// @end
// @if stellar
    if g.star.w>0.0 { sky=stellarSpecular(point,ray,rough,1.0); }
// @end
// @if probes
    if g.probe.w>0.0 && rough<0.54 {sky=localReflection(sky,point,ray,rough);}
// @end
// @if surfaces
    if baked.a > 0.0 { sky *= specularVisibility(baked); }
// @end
// @if reflection_maps
    sky = captureReflection(sky, point, ray, rough);
// @end
    var environmentGain=vec2f(1);
// @if horizon_ao
    if g.horizon.x>0.0 {
        var openMaterial=base.a;
// @if surfaces
        if baked.a>0.0 { openMaterial*=specularVisibility(baked); }
// @end
        environmentGain=horizonTerms(horizonFilter(s.uv,point,n),n,view,rough,openMaterial);
    }
// @end
// @if contact_shadows
    var materialOpen=vec2f(base.a,glossyOcclusion(base.a,nv,rough));
// @if surfaces
    if baked.a>0.0 {materialOpen*=specularVisibility(baked);}
// @end
    if abs(textureLoad(metaTex,pixel,0).a*255.0-1.0)>0.5 {
        environmentGain=contactTerms(environmentGain,contactOpen(point,n),rough,materialOpen);
    }
// @end
    sky*=environmentGain.y;
// @if surface_cache
    // Both traces replace the same preintegrated environment lobe.
    // A confident screen hit takes precedence over the world capture.
    let traced = world.a * (1.0 - weight) * smoothstep(0.02, 0.15, nv);
    return color + fresnel * glossyOcclusion(base.a, nv, rough) *
        (weight * (light - sky) + traced * (world.rgb - sky));
// @else
    return color + weight * fresnel * glossyOcclusion(base.a, nv, rough) * (light - sky);
// @end
}
