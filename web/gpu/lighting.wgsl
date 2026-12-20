// Deferred lighting. Base RGB is stored as encoded bytes in an unorm target.
// Alpha carries material occlusion. The output is scene-linear HDR with log depth.
@group(0) @binding(1) var baseTex: texture_2d<f32>;
@group(0) @binding(2) var normalTex: texture_2d<f32>;
@group(0) @binding(3) var metaTex: texture_2d<f32>;
@group(0) @binding(4) var depthTex: texture_depth_2d;
// @if shadows
@group(0) @binding(5) var nearShadow: texture_depth_2d;
@group(0) @binding(6) var farShadow: texture_depth_2d;
@group(0) @binding(7) var movingShadow: texture_depth_2d;
@group(0) @binding(8) var compareSampler: sampler_comparison;
// @end
// @if skies
@group(0) @binding(9) var skyTexture: texture_2d_array<f32>;
@group(0) @binding(10) var skySampler: sampler;
// @end

const PI = 3.14159265359;
fn square(x: f32) -> f32 { return x * x; }
fn fifthPower(x: f32) -> f32 { return square(square(x)) * x; }
fn sunlight() -> vec3f { return g.sunlight.rgb * g.sun.w; }

// @if skies
fn longitude(direction: vec3f) -> f32 {
    if (dot(direction.xz, direction.xz) < 1.e-14) { return 0.0; }
    return atan2(direction.x, -direction.z);
}
fn panorama(ray: vec3f, lod: f32) -> vec3f {
    // Keep the solar disk aligned with the photographed sun. Above the sun,
    // taper the elevation correction smoothly towards the zenith.
    let layer = g.sky.x;
    let azimuth = longitude(ray) - longitude(g.sun.xyz);
    let u = fract(azimuth / (2.0 * PI) + mix(0.61182, 0.59961, layer));
    let h = max(0.001, asin(clamp(ray.y, -1.0, 1.0)));
    let elevation = asin(saturate(g.sun.y));
    let original = mix(0.0813, 0.661, layer);
    let mapped = select(h + (original - elevation) * exp(-1.35 * (h - elevation)),
                        h * original / max(0.001, elevation), h < elevation);
    let v = clamp(1.0 - mapped * (2.0 / PI), 0.002, 0.998);
    let encoded = textureSampleLevel(skyTexture, skySampler, vec2f(u, v),
                                     i32(layer + 0.5), max(0.0, lod)).rgb;
    return (exp2(encoded * 7.0) - vec3f(1.0)) * 0.125;
}
// @end

fn skyColor(ray: vec3f, lod: f32) -> vec3f {
// @if landscapes
// @if storm_sky
    if land[1].x > 0.0 { return weatherSky(landPanorama(ray,lod),ray,lod); }
// @else
    if land[1].x > 0.0 { return landPanorama(ray,lod); }
// @end
// @end
// @if worlds
    if g.focus.w>0.5 { return polarSky(ray,lod)*g.sky.w; }
// @end
    let mu = saturate(dot(ray, g.sun.xyz));
    let horizon = exp(-3.9 * max(0.0, ray.y));
    var sky = mix(vec3f(0.165, 0.365, 0.68), vec3f(0.84, 0.88, 0.89), horizon);
// @if skies
    if (g.sky.y > 0.0) { sky = mix(sky, panorama(ray, lod), g.sky.y); }
// @end
    let glow = 0.11 * square(square(mu)) + 0.38 * pow(mu, 21.0) + 1.6 * pow(mu, 256.0);
    sky += g.sunlight.rgb * glow;
    sky *= mix(vec3f(0.02, 0.037, 0.082), vec3f(1.0), smoothstep(-0.175, 0.13, g.sun.y));
    let width = 0.000035 + square(lod) * 0.00055;
    let disk = smoothstep(1.0 - width, 1.0 - 0.6 * width, mu);
    sky += sunlight() * disk * (6.0 / (1.0 + square(lod) * 3.0));
// @if weather
    return weatherSky(max(vec3f(0.0),sky*g.sky.w),ray,lod);
// @else
    return max(vec3f(0.0), sky * g.sky.w);
// @end
}

fn fogColor(ray: vec3f) -> vec3f {
// @if storm_sky
    if g.weather.z>0.001 {return stormFog(ray);}
// @end
// @if landscapes
    // Sample the captured horizon rather than the procedural sky. Preserve
    // its orientation even where the ray points below the water plane.
    if land[1].x>0.0 {
        let horizon = safeUnit(vec3f(ray.x,0.047,ray.z));
// @if ocean
        if g.lake.z>2.5 {
            let alignment = saturate(dot(horizon,g.sun.xyz));
            let sky = mix(vec3f(0.48,0.68,0.94),vec3f(1.48,1.31,1.14),square(alignment));
            return mix(sky,min(landPanorama(horizon,5.0),vec3f(2.4)),0.43)*g.air.z;
        }
// @end
        return min(landPanorama(horizon,7.0),vec3f(3.2))*g.air.z;
    }
// @end
// @if worlds
    if g.focus.w>0.5 { return polarHaze(ray)*g.air.z*g.sky.w; }
// @end
    let mu = saturate(dot(ray, g.sun.xyz));
    let haze = mix(vec3f(0.455, 0.616, 0.784), vec3f(0.91, 0.884, 0.84), square(mu))
               + g.sunlight.rgb * 0.41 * pow(mu, 13.0);
    let day = smoothstep(-0.18, 0.17, g.sun.y);
    return haze * g.air.z * g.sky.w * mix(vec3f(0.019, 0.042, 0.087), vec3f(1.0), day);
}

fn transmission(height: f32, distanceToEye: f32, originHeight: f32) -> f32 {
    let reference = select(0.0, g.lake.x, g.lake.z > 0.5);
    let scale = 1.0 / max(2.0, g.air.y);
    let h0 = max(-2.0, originHeight - reference) * scale;
    let h1 = max(-2.0, height - reference) * scale;
    // Integrate exponential height fog along the segment. At the horizon use
    // the constant-density limit to avoid subtracting two nearly equal values.
    var column = exp(-h0);
    if (abs(h1 - h0) >= 0.01) { column = (column - exp(-h1)) / (h1 - h0); }
    let path = distanceToEye * mix(0.29, 1.0, smoothstep(0.0, 104.0, distanceToEye));
    return exp(-path * g.air.x * (0.78 * column + 0.22));
}

// @if shadows
fn shadowCoord(matrix: mat4x4f, point: vec3f, bias: f32) -> vec3f {
    // Orthographic light matrices use OpenGL clip coordinates. WebGPU stores
    // depth in [0,1] and writes the top row of the light frustum first.
    let clip = matrix * vec4f(point, 1.0);
    let uvw = vec3f(0.5) + vec3f(0.5, -0.5, 0.5) * clip.xyz;
    // Apply bias after conversion so grazing receivers use the same rounding
    // as the depth comparison in the WebGL path.
    return vec3f(uvw.xy, uvw.z - bias);
}
fn edgeFade(p: vec3f) -> f32 {
    let d = abs(2.0 * p - vec3f(1.0));
    return smoothstep(0.865, 0.997, max(max(d.x, d.y), d.z));
}
fn filteredShadow(map: texture_depth_2d, p: vec3f, radius: f32, gradient: vec2f) -> f32 {
    let a = radius * vec2f(-0.86, -0.37);
    let b = radius * vec2f(0.37, -0.86);
    // Extrapolate the receiver depth to each tap, including the flipped
    // framebuffer Y axis. Zero gradients retain the ordinary comparison.
    let za = dot(a,gradient);
    let zb = dot(b,gradient);
    // Explicit level zero permits depth comparisons inside a per-pixel branch.
    return 0.25 * (
        textureSampleCompareLevel(map, compareSampler, p.xy + a, p.z + za) +
        textureSampleCompareLevel(map, compareSampler, p.xy + b, p.z + zb) +
        textureSampleCompareLevel(map, compareSampler, p.xy - a, p.z - za) +
        textureSampleCompareLevel(map, compareSampler, p.xy - b, p.z - zb));
}
fn shadowVisibility(point: vec3f, n: vec3f) -> f32 {
    let texel = 1.0 / max(1.0, g.debug.w);
    let slope = 1.0 - saturate(dot(n, g.sun.xyz));
    let offset = 0.004 + (0.36 + slope) * texel * 78.0;
// @if receiver_plane
    // The light basis is orthogonal. Convert its unit directions to
    // d(shadow depth) / d(uv) using the radius/depth of each cascade.
    let plane = (g.shadow0 * vec4f(n,0)).xy * vec2f(38,-38) / max(0.13, dot(n,g.sun.xyz));
    let innerGradient = plane * (38.0 / 160.0);
    let outerGradient = plane * (154.0 / 360.0);
// @else
    let innerGradient = vec2f(0);
    let outerGradient = vec2f(0);
// @end
    let near = shadowCoord(g.shadow0, point + n * offset,
                           (0.007 + 0.014 * slope + texel * 5.0) / 320.0);
    let fade = edgeFade(near);
    var visibility = 1.0;
    if (fade < 1.0) {
        visibility = filteredShadow(nearShadow, near, 1.03 * texel, innerGradient);
// @if shadow_pages
        visibility = pageShadow(point,n,visibility);
// @end
        if (g.lens.w > 0.5) {
            let moving = shadowCoord(g.shadow0, point + n * offset * 1.85,
                                     (0.018 + 0.029 * slope + texel * 10.0) / 320.0);
            visibility = min(visibility, filteredShadow(movingShadow, moving, 1.65 * texel, innerGradient));
        }
    }
    if (fade > 0.0) {
        let far = shadowCoord(g.shadow1, point + n * (offset * 3.6),
                              (0.032 + 0.08 * slope + texel * 18.0) / 720.0);
        let edge = edgeFade(far);
        var outer = 1.0;
        if (edge < 1.0) {
            outer = mix(filteredShadow(farShadow, far, 0.94 * texel, outerGradient), 1.0, edge);
        }
// @if stable_sun
        if g.pageTable[63].w==1u {outer=pageShadow(point,n,outer);}
// @end
        visibility = mix(visibility, outer, fade);
    }
    return visibility;
}
// @else
fn shadowVisibility(point: vec3f, n: vec3f) -> f32 { return 1.0; }
// @end

// Integrated height-correlated Smith GGX, fit to 71 alpha x 78 view samples.
// x = missing single-scatter power at unit Fresnel, y = Schlick residual.
// Both are reflected fractions, so no additional PI appears in environment light.
fn ggxDirectional(a: f32, cosine: f32) -> vec2f {
    let v: f32 = clamp(cosine, 0.023, 1.0);
    let a2: f32 = a*a;
    let x: f32 = 1.0 - v*inverseSqrt(v*v*(1.0-a2)+a2);
    let angle: vec4f = vec4f(1.0, x, x*x, x*x*x);
    let width: vec4f = vec4f(1.0, a, a2, a2*a);
    let loss: f32 = saturate(dot(angle, mat4x4f(
        0.0, 1.28053224, 1.1416398, -2.55438127,
        0.0, 13.17884028, -33.90740627, 21.63700224,
        0.60551264, 2.35217955, 38.76609967, -42.98361073,
        12.65680868, 6.05357588, -83.52566563, 65.32257955) * width) /
        dot(angle, mat4x4f(
        1.0, 4.33807751, 21.2905643, -13.35550647,
        6.8620309, 60.86002781, -127.93951769, 45.51630805,
        -2.20399903, -46.04309559, 107.26795037, -54.56277697,
        13.47507343, 19.28921205, -99.0259977, 65.14068405) * width));
    let p: f32 = a/(v+a);
    let u: vec4f = vec4f(1.0, p, p*p, p*p*p);
    let w: vec3f = vec3f(1.0, sqrt(v+a), v+a);
    let edge: f32 = square(1.0-v)*(1.0-v)*dot(u, mat3x4f(
        1.05821342, -1.99566077, 4.17185899, -2.28019673,
        -1.6123977, 2.69597698, -4.93997288, 2.7723512,
        0.4849881, 0.7025082, -2.00233351, 1.26955341) * w) /
        dot(u, mat3x4f(
        1.0, -1.73687779, 4.64827064, -3.39166104,
        -1.12435809, 0.83825896, -0.04177618, 2.25977968,
        0.90491578, 0.17983993, -0.20949967, 4.35467767) * w);
    return vec2f(loss, clamp(edge, 0.0, 1.0-loss));
}

// The same two quantities averaged over a cosine-weighted hemisphere.
fn ggxMean(r: f32) -> vec2f {
    let u: vec4f = vec4f(1.0, r, r*r, r*r*r);
    let loss: f32 = square(u.z)*dot(u, vec4f(8.66254921, 11.79544453, -25.1956008, 10.18875858)) /
        dot(u, vec4f(1.0, 9.15177328, -3.17089772, 2.24295226));
    let edge: f32 = dot(u.xyz, vec3f(0.04676586, -0.05750306, 0.02081169)) /
        dot(u.xyz, vec3f(1.0, -1.67747868, 4.32891176));
    return vec2f(loss, edge);
}

fn ggxReflectance(f0: vec3f, scatter: vec3f, terms: vec2f) -> vec3f {
    return f0*(1.0-terms.x) + (vec3f(1.0)-f0)*terms.y + scatter*terms.x;
}

struct GGXEnergy { spec: vec3f, scatter: vec3f, multiple: vec3f, invEscape: vec3f, alpha: f32 }
fn ggxEnergy(f0: vec3f, rough: f32, nv: f32) -> GGXEnergy {
    let r: f32 = max(0.08, rough);
    let d: vec2f = ggxDirectional(r*r, nv);
    let mean: vec2f = ggxMean(r);
    // Schlick averaged over the projected hemisphere. Hill's correction
    // starts the returning lobe at the second bounce, avoiding double counting.
    let f: vec3f = mix(f0, vec3f(1.0), 1.0/21.0);
    let scatter: vec3f = f*f*(1.0-mean.x)/(vec3f(1.0)-f*mean.x);
    let spec: vec3f = ggxReflectance(f0, scatter, d);
    let escape: vec3f = vec3f(1.0)-ggxReflectance(f0, scatter, mean);
    return GGXEnergy(spec, scatter, scatter*(d.x/mean.x), vec3f(1.0)/max(escape, vec3f(1.e-6)), r*r);
}

// Return both diffuse transmission factors and the broad Kulla-Conty
// lobe. Light and view use the same directional response.
fn ggxBroad(f0: vec3f, e: GGXEnergy, diffuse: vec3f, nl: f32) -> vec3f {
    let d: vec2f = ggxDirectional(e.alpha, nl);
    let transmit: vec3f = vec3f(1.0)-ggxReflectance(f0, e.scatter, d);
    return (diffuse*transmit*e.invEscape + e.multiple*d.x)/PI;
}

fn glossyOcclusion(ao: f32, nv: f32, rough: f32) -> f32 {
    return saturate(pow(nv + ao, exp2(-16.0 * rough - 0.5)) - 1.0 + ao);
}

// The same GGX distribution, Smith visibility and Schlick reflectance serve
// sunlight, local bulbs and cones. Roughness is squared twice for alpha².
struct Surface {
    normal: vec3f,
    view: vec3f,
    diffuse: vec3f,
    f0: vec3f,
    energy: GGXEnergy,
    alpha2: f32,
    nv: f32,
    foliage: bool,
// @if surfaces
    localBake: bool,
// @end
}
fn directLight(m: Surface, light: vec3f) -> vec3f {
    let cosine = dot(m.normal, light);
    let nl = saturate(cosine);
    let halfway = safeUnit(m.view + light);
    let nh = saturate(dot(m.normal, halfway));
    let vh = saturate(dot(m.view, halfway));
    // Cross products retain precision around polished highlights.
    let axis = cross(m.normal, halfway);
    let d = m.alpha2 / (PI * square(max(m.alpha2, dot(axis,axis) + m.alpha2*nh*nh)));
    let smith = 0.5 / max(1.e-6,
        nl * sqrt(square(m.nv) * (1.0 - m.alpha2) + m.alpha2) +
        m.nv * sqrt(square(nl) * (1.0 - m.alpha2) + m.alpha2));
    let fresnel = mix(m.f0, vec3f(1), fifthPower(1.0 - vh));
    let broad = ggxBroad(m.f0, m.energy, m.diffuse, nl);
// @if material_layers
    var dg = d*smith;
    if optical.stretch>0.0 {dg=stretchDG(m,light,halfway,nh,nl);}
    var lighted = (broad+dg*fresnel)*nl;
    if optical.coverage>0.0 {lighted=filmDirect(lighted,m.nv,nl,nh,vh,dot(axis,axis));}
// @else
    var lighted = (broad + d * smith * fresnel) * nl;
// @end
    if (m.foliage) {
        let back = (saturate(-cosine) * 0.43 + 0.12) * square(saturate(dot(-m.view, light)));
        lighted += m.diffuse * back * vec3f(0.84, 0.78, 0.38);
    }
    return lighted;
}
// @if rect_lights
fn localLighting(m: Surface, point: vec3f, uv: vec2f, mirror: bool,
                 receiverPlane: vec3f, pixel: vec2f) -> vec3f {
    var panel: PanelLobe;
    var prepared = false;
// @else
fn localLighting(m: Surface, point: vec3f, uv: vec2f, mirror: bool) -> vec3f {
// @end
    // CPU binning enumerates 16 x 8 tiles from the bottom of the view.
    let coord = vec2f(uv.x, 1.0 - uv.y) * vec2f(16, 8);
    let tile = vec2u(clamp(coord, vec2f(0), vec2f(15, 7)));
    let cell = tile.x + 16u * tile.y + select(0u, 128u, mirror);
// @if tiled_lights
    var result = vec3f(0.0);
    var cursor = tiledBegin(cell);
    loop {
        let index = tiledNext(&cursor);
        if index == 0xffffffffu { break; }
        let light = tiledRead(index);
// @else
    var bits = g.tileLights[cell / 4u][cell % 4u];
    var result = vec3f(0.0);
    while (bits != 0u) {
        let index = countTrailingZeros(bits);
        bits &= bits - 1u;
        let light = g.lights[index];
// @end
        let delta = light.posRadius.xyz - point;
        let d2 = dot(delta, delta);
        let radius2 = square(light.posRadius.w);
        if (d2 >= radius2) { continue; }
// @if tiled_lights
        let cutoff = tiledCutoff(index, delta, saturate(1.0 - square(d2 / radius2)));
// @else
        let cutoff = square(saturate(1.0 - square(d2 / radius2)));
// @end
// @if surfaces
        // Only fixtures represented in the local atlas lose live diffuse.
        var local = m;
        if m.localBake && light.power.w < 0.5 { local.diffuse = vec3f(0); }
// @else
        let local = m;
// @end
// @if rect_lights
        if light.cone.w < 0.0 {
            if !prepared {
                panel = panelLobe(m.normal,m.view,m.nv,sqrt(m.alpha2));
                prepared = true;
            }
// @if material_layers
            result += panelLight(light,delta,receiverPlane,panel,local.diffuse*optical.throughput,
                layerEnvironment(m.energy.spec),cutoff,pixel);
// @else
            result += panelLight(light,delta,receiverPlane,panel,local.diffuse,m.energy.spec,cutoff,pixel);
// @end
            continue;
        }
// @end
        let direction = safeUnit(delta);
        var gain = cutoff / (0.18 + d2);
// @if spotlights
        let cone = light.cone;
        if (cone.w != 0.0) {
            gain *= smoothstep(cone.w, mix(cone.w, 1.0, 0.72), dot(cone.xyz, -direction));
        }
// @end
        var visibility=1.0;
// @if local_shadows
        if gain>0.0 && light.rectU.w>0.5 {
            visibility=localVisibility(light,delta,receiverPlane);
        }
// @end
// @if contact_shadows
        visibility=min(visibility,contactRay(direction));
// @end
        result += directLight(local, direction) * light.power.rgb * (gain*visibility);
    }
    return result;
}
// @if material_layers
fn environment(substrate: Surface, r: f32, metal: f32, point: vec3f, occlusion: f32,
// @else
fn environment(m: Surface, roughness: f32, metal: f32, point: vec3f, occlusion: f32,
// @end
// @if surfaces
    baked: vec4f,
// @end
// @if horizon_ao
    gains: vec2f,
// @end
) -> vec3f {
// @if material_layers
    var m = substrate;
    m.diffuse *= optical.throughput;
    m.energy.spec = layerEnvironment(substrate.energy.spec);
    let roughness = layerFilter(r,metal);
// @end
    var visibility=vec2f(1);
// @if horizon_ao
    visibility=gains;
// @end
    let glossy=glossyOcclusion(occlusion,m.nv,roughness);
// @if contact_shadows
    var materialOpen=vec2f(occlusion,glossy);
// @if surfaces
    if baked.a>0.0 { materialOpen*=specularVisibility(baked); }
// @end
    visibility=contactTerms(visibility,1.0-supportProfile.w,roughness,materialOpen);
// @end
    let ao=occlusion*visibility.x;
    let specAO=glossy*visibility.y;
    let up = m.normal.y * 0.5 + 0.5;
    let day = smoothstep(-0.2, 0.18, g.sun.y);
// @if surfaces
    var hemisphere = mix(vec3f(0.218, 0.187, 0.15), vec3f(0.51, 0.65, 0.84), up)
                   * mix(vec3f(0.048, 0.067, 0.135), vec3f(1), day) * skyLight();
// @if landscapes
    if land[1].x > 0.0 { hemisphere = skyIrradiance(m.normal)*skyLight(); }
// @end
// @else
    let hemisphere = mix(vec3f(0.218, 0.187, 0.15), vec3f(0.51, 0.65, 0.84), up)
                   * mix(vec3f(0.048, 0.067, 0.135), vec3f(1), day) * g.sunlight.w;
// @end
// @if storm_sky
    var irradiance = stormAmbient(hemisphere,up);
    var reflection = irradiance;
// @else
    var irradiance = hemisphere;
    var reflection = hemisphere;
// @end
    if (metal > 0.03 || roughness < 0.54) {
        let ray = reflect(-m.view, m.normal);
        let weight = smoothstep(-0.14 - 0.68 * roughness, 0.04 + 0.44 * roughness, ray.y);
        reflection = mix(vec3f(0.09, 0.097, 0.1) * day, skyColor(ray, 8.2 * roughness), weight)
// @if surfaces
                   * skyLight();
// @else
                   * g.sunlight.w;
// @end
// @if radiance
// @if surfaces
        if g.radiance.w > 0.0 && baked.a == 0.0 {
// @else
        if g.radiance.w > 0.0 {
// @end
            reflection = radianceSpecular(point, m.normal, ray, roughness, reflection);
        }
// @end
// @if probes
        if g.probe.w>0.0 && roughness<0.54 {
            reflection = localReflection(reflection, point, ray, roughness);
        }
// @end
    }
// @if surfaces
    if baked.a > 0.0 {
        irradiance = bakedIrradiance(baked,m.normal,point);
        reflection *= specularVisibility(baked);
    }
// @if radiance
    else if g.radiance.w > 0.0 { irradiance = radianceDiffuse(point,m.normal,hemisphere); }
// @end
// @if canopy
    var ambient = m.diffuse * irradiance;
    if baked.a == 0.0 && any(baked.rgb*g.canopy.x > vec3f(0)) {
        var opposite = hemisphere;
        if land[1].x > 0.0 { opposite = skyIrradiance(-m.normal)*skyLight(); }
        ambient += 0.29*baked.rgb*g.canopy.x*opposite;
    }
    return ambient * ao +
// @else
    return m.diffuse * irradiance * ao +
// @end
// @else
// @if radiance
    if g.radiance.w > 0.0 {irradiance = radianceDiffuse(point, m.normal, hemisphere);}
// @end
    return m.diffuse * irradiance * ao +
// @end
// @if reflection_maps
        m.energy.spec * captureReflection(reflection, point, reflect(-m.view,m.normal), roughness) *
        specAO;
// @else
        m.energy.spec * reflection * specAO;
// @end
}

// @if plumes
// See gasColumn in shaders/lighting.frag. Only the segment between
// the nozzle plane and the nearest surface emits light.
fn gasColumn(eye:vec3f,ray:vec3f,axis:vec3f,span:f32,radius:f32,limit:f32) -> f32 {
    let k=radius/span-1.0;
    let o=eye+axis*(dot(eye,axis)*k);
    let v=ray+axis*(dot(ray,axis)*k);
    let velocity=length(v);
    let dir=v/velocity;
    let mid=-dot(dir,o);
    let offset=o+mid*dir;
    let edge=1.6*radius;
    let visible=smoothstep(-edge,edge,mid)-smoothstep(-edge,edge,mid-limit*velocity);
    return exp(-dot(offset,offset)/square(radius))*visible/sqrt(velocity);
}
fn exhaustLight(eye:vec3f,ray:vec3f,distanceToSurface:f32,mirror:bool,uv:vec2f) -> vec3f {
    let hit=starEntry(eye,ray);
    let limit=select(distanceToSurface,min(hit,distanceToSurface),hit>0.0);
    let tile=vec2u(clamp(vec2f(uv.x,1.0-uv.y)*vec2f(16,8),vec2f(0),vec2f(15,7)));
    let cell=tile.x+16u*tile.y+select(0u,128u,mirror);
    var sum=vec3f(0);
// @if tiled_lights
    var cursor=tiledBegin(cell);
    loop {
        let index=tiledNext(&cursor);
        if index==0xffffffffu { break; }
        let lamp=tiledRead(index);
// @else
    var bits=g.tileLights[cell/4u][cell%4u];
    while bits!=0u {
        let index=countTrailingZeros(bits);
        bits&=bits-1u;
        let lamp=g.lights[index];
// @end
        if lamp.cone.w<0.98 { continue; }
        let reach=lamp.posRadius.w;
        var p=eye-lamp.posRadius.xyz;
        let axis=lamp.cone.xyz;
        let radius=reach*sqrt(max(0.0001,1.0-square(lamp.cone.w)));
        let along=dot(p,axis);
        let speed=dot(ray,axis);
        var entry=0.0;
        var exitAt=limit;
        if speed>0.00001 { entry=max(0.0,-along/speed); }
        else if speed< -0.00001 { exitAt=min(limit,-along/speed); }
        else if along<0.0 { continue; }
        if entry>=exitAt { continue; }
        p+=entry*ray;
        let core=gasColumn(p,ray,axis,reach*0.24,radius*0.46,exitAt-entry);
        let tail=gasColumn(p,ray,axis,reach*0.455,radius*0.79,exitAt-entry);
        // Hot axial filament surrounded by a hollow, cooler jacket.
        if tail>0.0001 {
            let thread=gasColumn(p-0.085*reach*axis,ray,axis,reach*0.221,radius*0.211,exitAt-entry);
            let jacket=gasColumn(p-0.196*reach*axis,ray,axis,reach*0.307,radius*0.56,exitAt-entry);
            let body=gasColumn(p-0.196*reach*axis,ray,axis,reach*0.307,radius*0.41,exitAt-entry);
            let inner=vec3f(2.6,1.43,1)*thread*0.79;
            let outer=vec3f(0.37,1.12,1.54)*max(0.0,jacket-body)*1.12;
            sum+=lamp.power.rgb*(inner+outer+core*1.45+tail*0.167);
        }
    }
    return sum;
}
// @end
@fragment fn lighting(s: Screen) -> @location(0) vec4f {
// @if water
    return lightScene(s, false);
}
@fragment fn mirrorLighting(s: Screen) -> @location(0) vec4f {
    return lightScene(s, true);
}
fn lightScene(s: Screen, mirror: bool) -> vec4f {
// @else
    let mirror = false;
// @end
    let pixel = vec2i(s.pos.xy);
    let depth = textureLoad(depthTex, pixel, 0);
    var point = reconstruct(s.uv, depth);
// @if rect_lights
    // Take derivatives before any depth-dependent exits. Reflect the
    // resulting plane as well as the position in the secondary view.
    var receiverPlane = safeUnit(cross(dpdy(point),dpdx(point)));
    if mirror {receiverPlane.y = -receiverPlane.y;}
// @end
    var eye = g.eye.xyz;
    let dist = distance(eye, point);
    var alpha = log2(1.0 + dist) / 13.0;
    let mode = select(u32(g.debug.x + 0.5), 0u, mirror);
// @if stellar
    // Take derivatives across the unoccluded ray field before any debug exits.
    var starRay = safeUnit(reconstruct(s.uv,0.98)-g.eye.xyz);
    if mirror { starRay.y = -starRay.y; }
    let beamWidth = length(fwidth(starRay))*0.65;
// @end
// @if water
    if mirror {
        point.y = 2.0 * g.lake.x - point.y;
        eye.y = 2.0 * g.lake.x - eye.y;
    } else if g.lake.z > 0.5 {
        let ray = safeUnit(point - eye);
        let hit = waterDistance(ray, dist);
        if hit < dist {
            let at = eye + ray * hit;
            let sun = shadowVisibility(at, vec3f(0, 1, 0));
            let hitDepth = log2(1.0 + hit) / 13.0;
            // Underwater bed color is still required for refraction.
            // Reuse its depth channel until the resolve writes hitDepth.
            alpha = select(hitDepth, sun, mode == 0u);
            if mode == 5u { return vec4f(vec3f(1.0 - exp(-hit * 0.023)), hitDepth); }
            if mode == 6u { return vec4f(vec3f(sun), hitDepth); }
// @if shadow_pages
            if mode == 8u { return vec4f(pageDebug(at, sun), hitDepth); }
// @end
        }
    }
// @end
// @if stellar
    var envelope = vec3f(0);
    if g.star.w>0.0 && mode==0u {
        let sky = depth>=0.9999999;
        let backdrop = stellarSky(vec2f(s.pos.x,g.size.y-s.pos.y),eye,starRay,select(dist,1e15,sky),sky,beamWidth);
        envelope = backdrop.light;
        var limit=select(dist,1e15,sky);
        var covered=backdrop.covered;
// @if satellite
        if g.satellite.w>0.0 {
            let moon=moonHit(eye,starRay);
            let disk=starEntry(eye,starRay);
            let clearPath=select(limit,min(disk,limit),disk>0.0);
            if moon.x>0.0 && moon.y<1.17 && select(moon.x*g.satellite.w,moon.z,moon.z>0.0)<clearPath {
                let tangent=(eye-g.satellite.xyz)/g.satellite.w+starRay*moon.x;
                let sun=safeUnit(g.star.xyz-g.satellite.xyz);
                let pixelWidth=moon.x*beamWidth;
                if moon.z>0.0 {
                    let n=safeUnit(tangent-starRay*sqrt(max(0.0,1.0-square(moon.y))));
                    let clock=select(g.stellarCycle.x,g.eye.w,g.stellarCycle.x<0.0);
                    envelope=moonSurface(n,sun,starRay,pixelWidth,clock);
                    covered=true;
                    limit=moon.z;
                }
                envelope+=moonAtmosphere(safeUnit(tangent),sun,moon.y-1.0,pixelWidth);
            }
        }
// @end
// @if plumes
        envelope+=exhaustLight(eye,starRay,limit,mirror,s.uv);
// @end
        if covered { return vec4f(min(envelope,vec3f(120)),alpha); }
    }
// @end
    if (depth >= 0.9999999) {
        if (mode != 0u) { return vec4f(vec3f(0.027), alpha); }
        var ray = safeUnit(reconstruct(s.uv, 0.98) - g.eye.xyz);
        if mirror { ray.y = -ray.y; }
        let air = max(0.0, 1.0 - max(0.0, ray.y) * 9.0);
        var haze = 0.29 * square(air) * saturate(g.air.x * 300.0);
// @if water
        if g.lake.z > 0.5 && eye.y > g.lake.x {
            haze = max(haze, (1.0 - smoothstep(0.0, 0.107, ray.y)) * saturate(g.air.x * 1400.0));
        }
// @if ocean
        if g.lake.z > 2.5 { haze = 0.28 * (1.0 - smoothstep(0.0, 0.065, ray.y)); }
// @end
// @end
        return vec4f(mix(skyColor(ray, select(0.0, 1.65, mirror)), fogColor(ray), haze), alpha);
    }
    let base = textureLoad(baseTex, pixel, 0);
    let packed = textureLoad(normalTex, pixel, 0);
    let properties = textureLoad(metaTex, pixel, 0);
    let color = linearize(base.rgb);
    let n = unpackNormal(packed.rg);
    let roughness = packed.b;
    let metal = packed.a;
// @if material_layers
    let view = safeUnit(eye - point);
    let baked = readLayer(textureLoad(irradianceTex,pixel,0),n,max(0.023,dot(n,view)));
// @else
// @if surfaces
    let baked = textureLoad(irradianceTex,pixel,0);
// @end
// @end
// @if surfaces
    var receiver = n;
// @if canopy
    let through = baked.rgb*g.canopy.x;
    let plant = baked.a == 0.0 && any(through > vec3f(0));
    if plant && dot(n,g.sun.xyz) < 0.0 { receiver = -n; }
// @end
// @end
    switch mode {
        case 1u: { return vec4f(color, alpha); }
        case 2u: { return vec4f(linearize(n * 0.5 + vec3f(0.5)), alpha); }
// @if radiance
        case 4u: {
            if g.radiance.w > 0.0 {return vec4f(radianceDiffuse(point,n,vec3f(0)),alpha);}
// @if indirect
            // The screen-space bounce diagnostic still needs the lit scene.
// @else
            return vec4f(vec3f(0),alpha);
// @end
        }
// @end
        case 5u: { return vec4f(vec3f(1.0 - exp(-dist * 0.023)), alpha); }
// @if canopy
        case 6u: { return vec4f(vec3f(shadowVisibility(point, receiver)), alpha); }
// @else
        case 6u: { return vec4f(vec3f(shadowVisibility(point, n)), alpha); }
// @end
        case 7u: { return vec4f(roughness, metal, 0.0, alpha); }
// @if shadow_pages
// @if canopy
        case 8u: { return vec4f(pageDebug(point,shadowVisibility(point,receiver)),alpha); }
// @else
        case 8u: { return vec4f(pageDebug(point,shadowVisibility(point,n)),alpha); }
// @end
// @end
        default: {}
    }
// @if material_layers
// @else
    let view = safeUnit(eye - point);
// @end
// @if horizon_ao
    var gains=vec2f(1);
    if !mirror && g.horizon.x>0.0 {
        var openMaterial=base.a;
// @if surfaces
        if baked.a>0.0 { openMaterial*=specularVisibility(baked); }
// @end
// @if material_layers
        gains=horizonTerms(horizonFilter(s.uv,point,n),n,view,layerFilter(roughness,metal),openMaterial);
// @else
        gains=horizonTerms(horizonFilter(s.uv,point,n),n,view,roughness,openMaterial);
// @end
    }
// @end
    let nv = clamp(dot(n, view), 0.023, 1.0);
    let f0 = mix(vec3f(0.04), color, metal);
    let energy = ggxEnergy(f0, roughness, nv);
    let diffuse = color * (1.0 - metal) * (vec3f(1) - energy.spec);
// @if contact_shadows
    var thin=abs(properties.a*255.0-1.0)<0.5;
// @if canopy
    thin=thin || plant;
// @end
    if !thin { supportProfile=contactProfile(point,n); }
// @end
// @if surfaces
    var surface = Surface(n, view, diffuse, f0, energy,
                          square(square(max(0.08, roughness))), nv,
                          abs(properties.a * 255.0 - 1.0) < 0.5, baked.a > 0.5);
    var vis = shadowVisibility(point, receiver);
    if baked.a > 0.0 && baked.a < 0.5 { vis = baked.g; }
// @if contact_shadows
    vis=min(vis,contactRay(g.sun.xyz));
// @end
// @if weather
    vis *= weatherShadow(point);
// @end
// @if canopy
    if plant { surface.foliage = false; }
// @end
    var lit = directLight(surface, g.sun.xyz) * sunlight() * vis;
// @if canopy
    if plant { lit += through * sunlight() * (canopySun(n,view)*vis); }
// @end
    lit += environment(surface, roughness, metal, point, base.a, baked,
// @if horizon_ao
        gains,
// @end
    );
// @else
    let surface = Surface(n, view, diffuse, f0, energy,
                          square(square(max(0.08, roughness))), nv,
                          abs(properties.a * 255.0 - 1.0) < 0.5);
    var vis=shadowVisibility(point,n);
// @if contact_shadows
    vis=min(vis,contactRay(g.sun.xyz));
// @end
    var lit = directLight(surface, g.sun.xyz) * sunlight() * vis;
// @if weather
    lit *= weatherShadow(point);
// @end
    lit += environment(surface, roughness, metal, point, base.a,
// @if horizon_ao
        gains,
// @end
    );
// @end
// @if stellar
    if g.star.w>0.0 {
        lit = collectorLighting(surface,point,roughness,base.a,envelope,shadowVisibility(point,n));
    }
// @end
// @if rect_lights
    lit += localLighting(surface, point, s.uv, mirror, receiverPlane,
                         vec2f(s.pos.x, f32(textureDimensions(depthTex).y)-s.pos.y));
// @else
    lit += localLighting(surface, point, s.uv, mirror);
// @end
    var emission = color;
// @if surfaces
    var spare = baked.a==0.0 && any(baked.rgb>vec3f(0));
// @if canopy
    spare = spare && g.canopy.x==0.0;
// @end
    if spare { emission = baked.rgb; }
    let code = u32(properties.a*255.0+0.5);
    if code>=195u && code<255u {
        let k = code-195u;
        let bin = vec2f(f32((k%20u)/4u), f32(k%4u));
        var q = vec3f(bin.x,5.0,bin.y);
        if k>=40u { q = vec3f(bin.y,bin.x,3.0); }
        else if k>=20u { q = vec3f(4.0,bin); }
        q /= vec3f(4,5,3);
        emission = q*q;
    }
// @end
    lit += emission * (exp2(8.0 * properties.b) - 1.0);
// @if water
    if mirror { lit = mix(fogColor(-view), lit, transmission(point.y, dist, eye.y)); }
// @end
// @if screen_effects
    return vec4f(clamp(lit,vec3f(0),vec3f(120)),alpha);
// @else
    let fogged = mix(fogColor(-view), min(lit, vec3f(120.0)), transmission(point.y, dist, g.eye.y));
    return vec4f(max(vec3f(0.0), fogged), alpha);
// @end
}
