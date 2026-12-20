// Uploaded atomically with the landscape images. The first three rows
// hold panorama orientation and ground layers. The remaining rows encode
// cosine-convolved RGB spherical harmonics, with sea parameters in W.
@group(0) @binding(44) var<uniform> land: array<vec4f,12>;

fn skySpace(n: vec3f) -> vec3f {
    let h = land[0].xy;
    return vec3f(h.x*n.x - h.y*n.z, n.y, h.y*n.x + h.x*n.z);
}
fn skyIrradiance(n: vec3f) -> vec3f {
    let d = skySpace(n);
    let c = land[3].rgb + land[4].rgb*d.x + land[5].rgb*d.y + land[6].rgb*d.z +
        land[7].rgb*(d.x*d.y) + land[8].rgb*(d.y*d.z) + land[9].rgb*(3.0*d.y*d.y-1.0) +
        land[10].rgb*(d.z*d.x) + land[11].rgb*(d.x*d.x-d.z*d.z);
    return max(vec3f(0.016), c*land[0].z);
}
