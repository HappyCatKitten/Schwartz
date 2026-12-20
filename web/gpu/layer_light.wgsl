// @if surfaces
// @else
@group(0) @binding(39) var irradianceTex: texture_2d<f32>;
// @end
struct OpticalLayer {
    coverage: f32, width: f32, stretch: f32, tangent: vec3f,
    f0: vec3f, film: GGXEnergy, throughput: f32,
}
var<private> optical: OpticalLayer;

fn isOptical(data: vec4f) -> bool {return abs(data.a*255.0-1.0)<0.5;}
fn readLayer(data: vec4f, n: vec3f, nv: f32) -> vec4f {
    optical.throughput = 1.0;
    if !isOptical(data) {return data;}
    let rgb = vec3u(data.rgb*255.0+0.5);
    let code = rgb.x | (rgb.y<<8u) | (rgb.z<<16u);
    optical.coverage = f32(code&31u)/31.0;
    optical.width = f32((code>>5u)&31u)/31.0;
    optical.stretch = f32((code>>10u)&31u)/31.0;
    if optical.stretch>0.0 {
        let angle = f32(code>>17u)*(PI/128.0);
        let x = safeUnit(cross(select(vec3f(0,0,1),vec3f(0,1,0),abs(n.z)>0.92),n));
        optical.tangent = x*cos(angle)+cross(n,x)*sin(angle);
    }
    if optical.coverage>0.0 {
        let wet = f32((code>>15u)&3u)/3.0;
        optical.f0 = vec3f(mix(0.04,0.0204,wet));
        optical.film = ggxEnergy(optical.f0,optical.width,clamp(nv,0.001,1.0));
        let through = (1.0-optical.film.spec.x)/optical.film.invEscape.x;
        optical.throughput = mix(1.0,through,optical.coverage);
    }
    return vec4f(0);
}
fn layerEnvironment(specular: vec3f) -> vec3f {
    return specular*optical.throughput+optical.coverage*optical.film.spec;
}
fn layerFilter(rough: f32, metal: f32) -> f32 {
    // One filtered ray for both lobes, weighted toward the metallic base.
    return mix(rough,min(rough,optical.width),optical.coverage*mix(0.85,0.2,metal));
}
fn stretchDG(m: Surface, light: vec3f, h: vec3f, nh: f32, nl: f32) -> f32 {
    let a = sqrt(m.alpha2);
    // Keep the determinant and bound the narrower axis at the AA floor.
    let ratio = max(sqrt(1.0-0.90*optical.stretch),max(a,0.0064/a));
    let axes = vec2f(a/ratio,a*ratio);
    let x = optical.tangent;
    let y = cross(m.normal,x);
    let v = axes*vec2f(dot(x,m.view),dot(y,m.view));
    let l = axes*vec2f(dot(x,light),dot(y,light));
    let q = vec2f(dot(x,h),dot(y,h))/axes;
    let d = 1.0/(PI*m.alpha2*square(max(1.e-6,dot(q,q)+nh*nh)));
    return 0.5*d/max(1.e-6,nl*length(vec3f(v,m.nv))+m.nv*length(vec3f(l,nl)));
}
// Transmission into and out of the base uses the same directional GGX
// energy as the film, including the multiple-scattering return.
fn filmDirect(lower: vec3f, nv: f32, nl: f32, nh: f32, vh: f32, sin2: f32) -> vec3f {
    let e = optical.film;
    let a2 = e.alpha*e.alpha;
    let d = a2/(PI*square(max(a2,sin2+a2*nh*nh)));
    let g2 = 0.5/max(1.e-6,nl*sqrt(nv*nv*(1.0-a2)+a2)+nv*sqrt(nl*nl*(1.0-a2)+a2));
    let f = mix(optical.f0,vec3f(1),fifthPower(1.0-vh));
    let terms = ggxDirectional(e.alpha,nl);
    let trans = vec3f(1)-ggxReflectance(optical.f0,e.scatter,terms);
    let upper = (d*g2*f+e.multiple*terms.x/PI)*nl;
    return mix(lower,lower*(vec3f(1)-e.spec)*trans+upper,optical.coverage);
}
