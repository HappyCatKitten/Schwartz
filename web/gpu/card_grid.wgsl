// SCCARDS1 is a linear buffer of cells followed by projected 2x2 tiles.
// Uploads have no screen orientation. A texel address is always literal.
@group(0) @binding(49) var cardField: texture_2d<f32>;
@group(0) @binding(50) var cardIndex: texture_2d<f32>;
@group(0) @binding(51) var cardBase: texture_2d<f32>;
@group(0) @binding(52) var cardNormal: texture_2d<f32>;

// Match card_grid.glsl. Eight scale codes per stop plus square-root RGB
// retain both low diffuse energy and chroma next to saturated lights.
fn encodeCardLight(light:vec3f) -> vec4f {
    let peak=max(light.r,max(light.g,light.b));
    let e=ceil(8.0*log2(max(0.0000152587890625,peak)));
    let scale=select(exp2(-e*0.125),1.0/255.0,e>=64.0);
    return vec4f(sqrt(light*scale),(e+160.0)/255.0);
}
fn decodeCardLight(v:vec4f) -> vec3f {
    return v.rgb*v.rgb*min(255.0,exp2((floor(255.0*v.a+0.5)-160.0)*0.125));
}

fn insideCards(p: vec3f) -> bool {
    return all(p >= vec3f(0)) && all(p < g.cardShape.xyz);
}
fn cardRecord(cell: vec3i) -> vec4i {
    let index = cell.x + i32(g.cardShape.x) * (cell.z + i32(g.cardShape.z) * cell.y);
    let at = vec2i(index & 2047, index >> 11u);
    return vec4i(textureLoad(cardField, at, 0) * 255.0 + 0.5);
}
fn cardAddress(record: vec4i) -> vec2i {
    let id = record.x + 256 * record.y + 65536 * record.z - 1;
    return vec2i(id & 511, id >> 9u);
}
fn cardAxis(card: vec2i) -> i32 {
    return i32(textureLoad(cardIndex, card, 0).w * 255.0 + 0.5);
}
fn cardPoint(quadrant: vec2i, alpha: f32, axis: i32) -> vec3f {
    let uvh = vec3f((vec2f(quadrant) + 0.5) * 0.5, (255.0 * alpha - 1.0) / 254.0);
    if axis == 0 { return uvh.zxy; }
    if axis == 1 { return uvh.yzx; }
    return uvh;
}
fn cardUV(local: vec3f, axis: i32) -> vec2f {
    if axis == 0 { return local.yz; }
    if axis == 1 { return local.zx; }
    return local.xy;
}
fn cardQuadrant(local: vec3f, axis: i32) -> vec2i {
    return select(vec2i(0), vec2i(1), cardUV(local, axis) >= vec2f(0.5));
}
fn cardExit(local: vec3f, ray: vec3f, inv: vec3f) -> f32 {
    let sides = select(local, 1.0 - local, ray > vec3f(0)) * inv;
    return min(sides.x, min(sides.y, sides.z));
}
fn cardStep(record: vec4i, leave: f32) -> f32 {
    // Conservative centre distances in eighths of a cell. Allow one
    // half-diagonal at each end, but always cross the next cell boundary.
    return max(leave + 0.001, f32(record.w) * 0.125 - 1.733);
}
