// Mirrors the std140-compatible prefix of src/gpu.rs. The high quality
// paths append optional blocks after tileLights. Offsets are in bytes.
struct Light {
    posRadius: vec4f,
    power: vec4f,
// @if spotlights
    cone: vec4f,
// @end
// @if rect_lights
    rectU: vec4f,
    rectV: vec4f,
// @end
}
struct Frame {
    clip: mat4x4f,
    world: mat4x4f,
    previous: mat4x4f,
    shadow0: mat4x4f,
    shadow1: mat4x4f,
    eye: vec4f,             // 320
    sun: vec4f,
    sunlight: vec4f,
    sky: vec4f,
    air: vec4f,
    lake: vec4f,
    water: vec4f,
    grade: vec4f,
    lens: vec4f,
    effects: vec4f,
    size: vec4f,
    options: vec4f,
    debug: vec4f,
    focus: vec4f,
    cursor: vec4f,
    lights: array<Light, 32>, // 560
    splashes: array<vec4f, 8>,
    tileLights: array<vec4u, 64>,
// @if taa
    outputGrid: vec4f,
// @end
// @if upscale
    motion: array<vec4f, 576>,
// @end
// @if radiance
    radiance: vec4f,
// @end
// @if shadow_pages
    pageClip: mat4x4f,
    pageParams: vec4f,
    pageTable: array<vec4u, 64>,
// @end
// @if texture_stream
    tiled: vec4f,
// @end
// @if weather
    weather: vec4f,             // Rain, wetness, cloud fraction and mist
    weatherWind: vec4f,         // Velocity and periodic drop displacement XZ
    weatherFlow: vec4f,         // Cloud offset XZ, clock, streak gain
    weatherMotion: vec4f,       // Camera velocity and valid frame interval
    mistLights: array<vec4u,32>,
// @end
// @if probes
    probe: vec4f,
    probeFaces: array<vec4f, 6>,
// @end
// @if contact_shadows
    contacts: array<vec4f, 25>,
// @end
// @if surfaces
    skyTint: vec4f,
// @end
// @if reflection_maps
    captureInfo: vec4f,
    captureBox: array<vec4f, 8>,
    captureExtent: array<vec4f, 8>,
// @end
// @if exposure
    meter: vec4f,
    adapt: vec4f,
    film: vec4f,
    shadows: vec4f,
    midtones: vec4f,
    highlights: vec4f,
// @end
// @if surface_cache
    cardOrigin: vec4f,      // Minimum corner, inverse pitch
    cardShape: vec4f,       // XYZ cell counts, active cards
    cardFlags: vec4f,       // Diffuse, specular, spacing, history weight
    cardLo: vec4f,          // Changed light bounds, emissive multiplier
    cardHi: vec4f,          // Changed light bounds, diagnostic view
// @end
// @if radiosity
    cardBounce: vec4f,     // Completed transfers, rays per card, reserved
// @end
// @if adaptive_probes
    adaptive: vec4f,       // Regular columns, side columns, capacity, rows
// @end
// @if horizon_ao
    horizon: vec4f,
// @end
// @if swell
    swell: vec4u,
// @end
// @if buoyancy
    wake: vec4u,
    trail: vec4u,
// @end
// @if stellar
    star: vec4f,
    plasma: vec4f,
    stellarCycle: vec4f,
// @if satellite
    satellite: vec4f,
// @end
// @end
// @if canopy
    canopy: vec4f,
// @end
// @if aerial
    aerial: vec4f,
    aerialWind: vec4f,
// @end
}
@group(0) @binding(0) var<uniform> g: Frame;

// @if surfaces
fn skyLight() -> vec3f {
    return mix(vec3f(1),g.skyTint.rgb,g.skyTint.a)*g.sunlight.w;
}
fn specularVisibility(baked: vec4f) -> f32 {
    if baked.a>0.5 {return (baked.a-0.5)*2.0;}
    return clamp(0.035+0.26*baked.a+1.15*baked.r,0.045,1.0);
}
// @else
fn skyLight() -> vec3f { return vec3f(g.sunlight.w); }
// @end

// @if value_noise
fn hash2D(p: vec2f) -> f32 {
    var u = fract(p.xyx*vec3f(0.1031,0.1030,0.0973));
    u += dot(u,u.yzx+33.33);
    return fract((u.x+u.y)*u.z);
}
fn valueNoise(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let t = f*f*(3.0-2.0*f);
    return mix(mix(hash2D(i),hash2D(i+vec2f(1,0)),t.x),
               mix(hash2D(i+vec2f(0,1)),hash2D(i+1.0),t.x),t.y);
}
// @end

// @if exposure
fn decodeExposure(v: vec2f) -> f32 {
    return (floor(v.x*255.0+0.5)+v.y)*(16.0/255.0)-8.0;
}
// @end

// Shared full-screen pass. WebGPU's render-target origin is top left.
// UV has that same origin. Flip Y only when converting to/from clip space.
struct Screen {
    @builtin(position) pos: vec4f,
    @location(0) uv: vec2f,
}
@vertex fn fullScreen(@builtin(vertex_index) index: u32) -> Screen {
    let v = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    return Screen(vec4f(v * vec2f(2, -2) + vec2f(-1, 1), 0, 1), v);
}
fn reconstruct(uv: vec2f, depth: f32) -> vec3f {
    let p = g.world * vec4f(uv * vec2f(2, -2) + vec2f(-1, 1), 2.0 * depth - 1.0, 1);
    return p.xyz / p.w;
}
fn safeUnit(v: vec3f) -> vec3f {
    return v * inverseSqrt(max(1.e-16, dot(v,v)));
}
fn nonzeroSign(v: vec2f) -> vec2f {
    return select(vec2f(-1), vec2f(1), v >= vec2f(0));
}
fn packNormal(n: vec3f) -> vec2f {
    let p = n.xy / max(dot(vec3f(1), abs(n)), 1.e-10);
    return select((1.0 - abs(p.yx)) * nonzeroSign(p), p, n.z >= 0.0) * 0.5 + 0.5;
}
fn unpackNormal(p: vec2f) -> vec3f {
    let v = 2.0 * p - 1.0;
    let z = 1.0 - abs(v.x) - abs(v.y);
    return safeUnit(vec3f(v - max(-z, 0.0) * nonzeroSign(v), z));
}
fn luminance(rgb: vec3f) -> f32 {
    return dot(rgb, vec3f(0.2126, 0.7152, 0.0722));
}
fn linearize(rgb: vec3f) -> vec3f {
    return max(vec3f(0), rgb * (rgb * (rgb * 0.305306011 + 0.682171111) + 0.012522878));
}
// @if local_shadows
// Match src/render/rect/local.rs and shaders/frame.glsl.
struct LocalBasis {
    right: vec3f,
    up: vec3f,
    forward: vec3f,
    slope: f32,
}
fn localBasis(lamp: Light, face: u32) -> LocalBasis {
    let c=lamp.cone.w;
    if c<0.0 {return LocalBasis(safeUnit(lamp.rectU.xyz),safeUnit(lamp.rectV.xyz),lamp.cone.xyz,4.0);}
    if c>0.0 {return LocalBasis(lamp.rectU.xyz,lamp.rectV.xyz,lamp.cone.xyz,
        1.03125*sqrt(max(0.0,1.0-c*c))/c);}
    let x=vec3f(1,0,0);
    let y=vec3f(0,1,0);
    let z=vec3f(0,0,1);
    let s=select(1.0,-1.0,(face&1u)!=0u);
    if face<2u {return LocalBasis(s*z,y,s*x,1.03125);}
    if face<4u {return LocalBasis(x,s*z,s*y,1.03125);}
    return LocalBasis(-s*x,y,s*z,1.03125);
}
// @end
