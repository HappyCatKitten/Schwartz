// The fourth material target distinguishes sky transfer, complete baked
// light, live receivers and transmissive vegetation by its alpha channel.
@group(0) @binding(39) var irradianceTex: texture_2d<f32>;

// @if landscapes
@group(0) @binding(41) var landscapeSky: texture_2d_array<f32>;
@group(0) @binding(66) var landscapeSampler: sampler;

fn landPanorama(ray: vec3f, lod: f32) -> vec3f {
    let d = skySpace(ray);
    var elev = asin(clamp(d.y, -1.0, 1.0));
    if elev > 0.0 {
        // Align the captured disk with the directional light without
        // stretching mountains on the far side of the horizon.
        let horizon = asin(clamp(land[1].y, 0.01, 1.0));
        let toSun = asin(clamp(g.sun.y, 0.01, 1.0));
        let bend = select(horizon + (elev-toSun)*(PI*0.5-horizon)/max(0.001,PI*0.5-toSun),
                          elev*horizon/toSun, elev < toSun);
        let a = ray.xz;
        let b = g.sun.xz;
        let alignment = dot(a,b) / max(0.00001,length(a)*length(b));
        elev = mix(elev,bend,smoothstep(0.15,0.91,alignment));
    }
    var longitude = 0.0;
    if dot(d.xz,d.xz) > 1.e-14 { longitude = atan2(d.z,d.x); }
    let at = vec2f(longitude/(2.0*PI)+0.5, clamp(0.5-elev/PI,0.001,0.999));
    let encoded = textureSampleLevel(landscapeSky,landscapeSampler,at,0,max(lod,0.0)).rgb;
    let hdr = (exp2(10.0*encoded)-1.0)*0.125;
    let mu = saturate(dot(ray,g.sun.xyz));
    let r = 0.000016 + lod*lod*0.00058;
    let disk = sunlight()*smoothstep(1.0-r,1.0-0.55*r,mu)*(8.0/(1.0+lod*lod*4.0));
    let tint = mix(vec3f(luminance(hdr)),hdr,land[0].w);
    return max(vec3f(0),tint*land[0].z+disk);
}
// @end

// The live field returns only local light for a baked receiver. Retain
// the authored high-frequency sky visibility and soften any double count.
fn bakedIrradiance(baked: vec4f, n: vec3f, point: vec3f) -> vec3f {
    var live = vec4f(0);
// @if radiance
    if g.radiance.w > 0.0 { live = radianceWithConfidence(point, n, vec3f(0)); }
// @end
    if baked.a > 0.5 {
        let local = (exp2(14.0*baked.rgb)-1.0)/32.0;
        return local + live.rgb*(0.32+0.36*specularVisibility(baked));
    }
    let up = n.y*0.5+0.5;
    var sky = vec3f(0.49,0.70,0.96);
// @if landscapes
    if land[1].x > 0.0 { sky = skyIrradiance(n)/max(0.28,up); }
// @end
    let scatter = mix(vec3f(0.025,0.034,0.049),vec3f(0.08,0.084,0.085),up)*(baked.a*2.0);
    let bounced = sunlight()*(square(baked.b)/PI);
    return (sky*baked.r+scatter)*skyLight() +
        bounced*(1.0-0.78*live.a) + live.rgb*(0.52+0.48*saturate(2.0*baked.a));
}

// @if canopy
fn canopySun(n: vec3f, view: vec3f) -> f32 {
    let cosine = dot(n,g.sun.xyz);
    let back = saturate(-cosine);
    let edge = 1.0-abs(cosine);
    let forward = square(square(saturate(dot(-view,g.sun.xyz))));
    return (0.17*edge + 0.78*back + forward*(0.37*edge+1.12*back))/PI;
}
// @end
