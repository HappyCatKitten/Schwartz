// Uniform records are identical to the std140 block used on WebGL.
struct CardBox {
    center: vec4f,
    extent: vec4f,
    rotation: vec4f,
    base: vec4f,
}
struct CardBoxes {
    lo: vec4f,
    hi: vec4f,
    objects: array<CardBox, 8>,
}
@group(0) @binding(101) var<uniform> boxes: CardBoxes;
struct BoxHit {
    travel: f32,
    index: i32,
    normal: vec3f,
}
fn boxRotate(q: vec4f, p: vec3f) -> vec3f {
    return p + 2.0 * cross(q.xyz, cross(q.xyz, p) + q.w * p);
}
// Object-space slab intersection. xyz identify the entering face and w
// gives the hit distance in metres, or the input limit on a miss.
fn boxEntry(origin: vec3f, ray: vec3f, extent: vec3f, limit: f32) -> vec4f {
    let signRay = select(vec3f(-1), vec3f(1), ray >= vec3f(0));
    let inv = signRay / max(abs(ray), vec3f(1e-8));
    let nearSide = (-origin - signRay * extent) * inv;
    let farSide = (-origin + signRay * extent) * inv;
    let entry = max(nearSide.x, max(nearSide.y, nearSide.z));
    let leave = min(farSide.x, min(farSide.y, farSide.z));
    if entry > leave || leave <= 0.00001 || entry >= limit { return vec4f(0,0,0,limit); }
    let axis = select(select(2, 1, nearSide.y == entry), 0, nearSide.x == entry);
    var normal = vec3f(0);
    normal[axis] = -signRay[axis];
    return vec4f(normal, max(0.0, entry));
}
fn firstBox(origin: vec3f, ray: vec3f, limit: f32, shadow: bool) -> BoxHit {
    var hit = BoxHit(limit, -1, vec3f(0));
    if select(boxes.lo.w, boxes.hi.w, shadow) < 0.5 || limit <= 0.0 { return hit; }
    if boxes.lo.w > 1.5 {
        let center = 0.5 * (boxes.lo.xyz + boxes.hi.xyz);
        let halfSize = 0.5 * (boxes.hi.xyz - boxes.lo.xyz);
        if boxEntry(origin - center, ray, halfSize, limit).w >= limit { return hit; }
    }
    for (var i = 0; i < i32(boxes.lo.w); i++) {
        let item = boxes.objects[i];
        if shadow && item.extent.w < 0.5 { continue; }
        let q = vec4f(-item.rotation.xyz, item.rotation.w);
        let p = boxRotate(q, origin - item.center.xyz);
        let h = boxEntry(p, boxRotate(q, ray), item.extent.xyz, hit.travel);
        if h.w < hit.travel {
            hit = BoxHit(h.w, i, boxRotate(item.rotation, h.xyz));
            if shadow { break; }
        }
    }
    return hit;
}
