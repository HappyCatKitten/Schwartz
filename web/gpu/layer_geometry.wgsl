// The fourth RGBA8 target is shared with irradiance. Alpha byte one
// is reserved for optical data. Zero is unbaked, two and up are light.
fn layerBasis(n: vec3f) -> vec3f {
    let up = select(vec3f(0,0,1), vec3f(0,1,0), abs(n.z)>0.92);
    return safeUnit(cross(up,n));
}
fn layerTangent(n: vec3f, candidate: vec3f) -> vec3f {
    let t = candidate - n*dot(n,candidate);
    if dot(t,t)<1.e-14 { return layerBasis(n); }
    return normalize(t);
}
fn encodeLayer(n: vec3f, tangent: vec3f, optics: vec4f, water: f32, variance: f32) -> vec4f {
    let wet = clamp(water,0.0,1.0);
    let coat = wet + (1.0-wet)*clamp(optics.x,0.0,1.0);
    let amount = u32(31.0*coat+0.5);
    let stretch = u32(31.0*min(abs(optics.z),1.0)+0.5);
    if amount+stretch==0u {return vec4f(0);}
    let ratio = wet/max(coat,1.e-6);
    let r = clamp(optics.y,0.10,1.0);
    let width = sqrt(sqrt(min(1.0,mix(r*r*r*r,0.00020736,ratio)+variance)));
    var code = amount | (u32(width*31.0+0.5)<<5u) | (stretch<<10u) | (u32(ratio*3.0+0.5)<<15u);
    if stretch>0u {
        // Use the *decoded* normal when selecting the reference axis. It
        // must agree with the lighting pass even at the pole switch.
        let q = unpackNormal(floor(packNormal(n)*255.0+0.5)/255.0);
        let x = layerBasis(q);
        let t = layerTangent(q,tangent);
        let turn = atan2(dot(t,cross(q,x)),dot(t,x))/3.14159265
            + fract(optics.w) + select(0.0,0.5,optics.z<0.0);
        code |= (u32(fract(turn)*128.0+0.5)&127u)<<17u;
    }
    return vec4f(vec3f(vec3u(code,code>>8u,code>>16u)&vec3u(255u)),1.0)/255.0;
}
// @if material_graph
fn graphLayer(optics: vec4f, water: f32, dirt: f32, pigment: vec3f,
        detail: vec2f, spread: f32, dx: vec3f, dy: vec3f, ux: vec2f, uy: vec2f,
        n: ptr<function,vec3f>, base: ptr<function,vec3f>,
        rough: ptr<function,f32>, metal: ptr<function,f32>) -> vec4f {
    if optics.x<=0.0 && optics.z==0.0 && water<=0.0 && dirt<=0.0 &&
       spread==0.0 && all(detail==vec2f(0)) {return vec4f(0);}
    let mask = clamp(dirt,0.0,1.0);
    let wet = clamp(water,0.0,1.0);
    *base = mix(*base,clamp(pigment,vec3f(0),vec3f(1)),mask);
    *metal *= 1.0-mask;
    *base *= 1.0-0.16*wet*(1.0-*metal);
    let r = mix(*rough,0.82,mask);
    *rough = sqrt(sqrt(min(1.0,r*r*r*r+spread)));
    let det = sign(ux.x*uy.y-uy.x*ux.y);
    let t = layerTangent(*n,(dx*uy.y-dy*ux.y)*det);
    let b = cross(*n,t);
    let handed = select(1.0,-1.0,dot(b,(dy*ux.x-dx*uy.x)*det)<0.0);
    let d = clamp(detail,vec2f(-1),vec2f(1));
    *n = safeUnit(*n+t*d.x+b*(handed*d.y));
    let clean = vec4f(1.0-mask,1.0,1.0-mask,1.0);
    return encodeLayer(*n,t,optics*clean,wet,spread);
}
// @end
