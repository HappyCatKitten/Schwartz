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
    var r = vec4i(textureLoad(cardField, at, 0) * 255.0 + 0.5);
// @if layered_cards
    if r.z >= 128 { r.z |= r.w << 8u; r.w = 0; }
// @end
    return r;
}
fn cardAddress(record: vec4i) -> vec2i {
// @if layered_cards
    let id = record.x + 256 * record.y + 65536 * (record.z & 15) - 1;
// @else
    let id = record.x + 256 * record.y + 65536 * record.z - 1;
// @end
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

// @if layered_cards
// See card_grid.glsl. Secondary records are appended in reverse rank order.
fn pairedCard(record: vec4i, axisCode: i32) -> vec2i {
    let rank = (axisCode >> 2u) * 2048 + ((record.z >> 4u) & 7) * 256 + (record.z >> 8u);
    let id = i32(g.cardShape.w) - 1 - rank;
    return vec2i(id & 511, id >> 9u);
}
struct CardPlane {
    at: vec2i,
    h: f32,
    slope: f32,
    area: f32,
}
// Never blend across opposed sides. Select the nearer valid plane along
// the ray, preferring the front face within depth quantization error.
fn rayCard(record: vec4i, local: vec3f, ray: vec3f, leave: f32, t: f32, end: f32) -> CardPlane {
    var best = CardPlane();
    var card = cardAddress(record);
    let code = cardAxis(card);
    var axis = code & 3;
    for (var layer = 0; layer < 2; layer++) {
        if layer > 0 {
            if record.z < 128 { break; }
            card = pairedCard(record, code);
            axis = cardAxis(card);
        }
        var q = cardQuadrant(local + 0.5 * leave * ray, axis);
        for (var j = 0; j < 2; j++) {
            let at = 2 * card + q;
            let surface = textureLoad(cardNormal, at, 0);
            let alpha = textureLoad(cardBase, at, 0).a;
            if surface.b <= 0.0 || alpha <= 0.0 { break; }
            let normal = unpackNormal(surface.xy);
            let slope = dot(normal, ray);
            if abs(slope) < 0.009 { break; }
            let center = cardPoint(q, alpha, axis);
            let h = dot(normal, center - local) / slope;
            if h < -0.048 || h > leave + 0.048 || t + h < 0.16 || t + h > end { break; }
            let nextQ = cardQuadrant(local + h * ray, axis);
            if j == 0 && any(q != nextQ) { q = nextQ; continue; }
            if record.z >= 128 && surface.b <= 0.03 { break; }
            let tie = abs(h - best.h) < 0.006 && slope * best.slope < 0.0;
            if best.area == 0.0 || select(h < best.h, slope < 0.0, tie) {
                best = CardPlane(at, h, slope, surface.b);
            }
            break;
        }
    }
    return best;
}
fn pointCard(record: vec4i, local: vec3f, direction: vec3f, screenHit: bool) -> vec3i {
    var card = cardAddress(record);
    let code = cardAxis(card);
    var axis = code & 3;
    var best = vec3i(card, axis);
    if record.z < 128 { return best; }
    var error = 1e6;
    for (var i = 0; i < 2; i++) {
        if i > 0 {
            card = pairedCard(record, code);
            axis = cardAxis(card);
        }
        let q = cardQuadrant(local, axis);
        let surface = textureLoad(cardNormal, 2 * card + q, 0);
        let alpha = textureLoad(cardBase, 2 * card + q, 0).a;
        let n = unpackNormal(surface.xy);
        let facing = dot(direction, n);
        if alpha <= 0.0 || surface.b <= 0.0 || (screenHit && facing < 0.65) { continue; }
        let center = cardPoint(q, alpha, axis);
        let d = abs(dot(n, center - local)) + select(0.0, 0.006, !screenHit && facing < 0.0);
        if d < error { best = vec3i(card, axis); error = d; }
    }
    return best;
}
// @end
