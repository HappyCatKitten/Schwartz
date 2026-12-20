// Moving reflection probe. Each direction keeps the eye used to render it.
// The atlas uses logarithmic color and stores a radial range of 64 metres.
@group(0) @binding(79) var movingProbe: texture_2d<f32>;
@group(0) @binding(80) var probeSampler: sampler;

fn localFace(d: vec3f) -> u32 {
    let a = abs(d);
    if a.x>=max(a.y,a.z) {return select(1u,0u,d.x>0.0);}
    if a.y>=a.z {return select(3u,2u,d.y>0.0);}
    return select(5u,4u,d.z>0.0);
}
fn localUv(d: vec3f, face: u32) -> vec2f {
    let a = max(vec3f(1.e-6),abs(d));
    var p: vec2f;
    if face<2u {
        p = vec2f(select(-d.z,d.z,face==0u),d.y)/a.x;
    } else if face<4u {
        p = vec2f(d.x,select(-d.z,d.z,face==2u))/a.y;
    } else {
        p = vec2f(select(d.x,-d.x,face==4u),d.y)/a.z;
    }
    let tile = vec2f(f32(face%3u),f32(face/3u));
    return (tile+0.5+0.5*p*g.probeFaces[face].w)/vec2f(3,2);
}
fn localTap(uv: vec2f, sky: vec3f) -> vec3f {
    let a = textureSampleLevel(movingProbe,probeSampler,uv,0);
    return mix(sky,exp2(4.0*a.rgb)-1.0,smoothstep(0.0,0.012,a.a));
}
fn localReflection(sky: vec3f, point: vec3f, ray: vec3f, rough: f32) -> vec3f {
    let strength = (1.0-smoothstep(3.0,7.0,distance(g.probe.xyz,point)))*
                   (1.0-smoothstep(0.32,0.54,rough));
    if strength<0.001 {return sky;}
    // Intersect the reflected ray with the sphere through a first radial
    // hit. Limit near-field correction and leave a larger proxy for misses.
    let first = ray*10.0+(point-g.probe.xyz);
    let face = localFace(first);
    let hit = textureSampleLevel(movingProbe,probeSampler,localUv(first,face),0).a;
    let radius = select(36.0,max(3.0,64.0*hit),hit>0.005);
    let delta = point-g.probeFaces[face].xyz;
    let b = dot(delta,ray);
    let t = max(1.0,sqrt(max(1.0,radius*radius-dot(delta,delta)+b*b))-b);
    let corrected = delta+ray*t;
    let uv = localUv(corrected,localFace(corrected));
    let step = (0.38+min(1.05,rough*rough*19.0))/(vec2f(3,2)*g.probe.w);
    let dx = vec2f(step.x,0);
    let dy = vec2f(0,step.y);
    let side = localTap(uv+dx,sky)+localTap(uv-dx,sky)+localTap(uv+dy,sky)+localTap(uv-dy,sky);
    let reflected = 0.40*localTap(uv,sky)+0.15*side;
    return mix(sky,reflected*1.18+sky*0.12,strength);
}
