// A card is a small patch of the surface, not a fully solid voxel. An
// accepted hit crosses its tangent plane inside the current ray interval.
@group(0) @binding(54) var litCards: texture_2d<f32>;
// @if radiosity
@group(0) @binding(59) var bouncedCards: texture_2d<f32>;
fn cardIndirect(card:vec2i) -> vec3f {
    if g.cardBounce.x<0.5 {return vec3f(0);}
    let light=textureLoad(bouncedCards,card,0);
    return light.rgb*exp2(floor(255.0*light.w+0.5)-32.0);
}
// @end
struct CardHit {
    light: vec4f,  // Outgoing radiance and fractional coverage
    travel: f32,   // Metres
// @if transport_links
    address: u32,  // One-based lit texel. Misses, backs and live boxes are zero.
// @end
}

fn cardRadiance(card: vec2i, lit: vec4f, width: f32) -> vec3f {
    let fine = decodeCardLight(lit);
    if width <= 0.08 { return fine; }
    // A hardware bilinear lookup can straddle unrelated cards. Restrict
    // the cone filter to the four texels of this projected patch.
    var sum = vec4f(0);
    for (var i = 0; i < 4; i++) {
        let at = card * 2 + vec2i(i & 1, i >> 1u);
        let v = textureLoad(litCards, at, 0);
        let area = select(0.0, textureLoad(cardNormal, at, 0).b, v.a > 0.0);
        sum += vec4f(decodeCardLight(v), 1) * area;
    }
    return mix(fine, sum.rgb / max(0.0001, sum.a), smoothstep(0.08, 0.75, width));
}
fn traceCards(p: vec3f, n: vec3f, ray: vec3f, limit: f32, cone: f32, transfer: bool) -> CardHit {
    let origin = (p - g.cardOrigin.xyz) * g.cardOrigin.w + n * 0.19;
    let inv = 1.0 / max(abs(ray), vec3f(0.000001));
// @if card_occluders
    let p0 = p + n * (0.19 / g.cardOrigin.w);
    let hit = firstBox(p0, ray, limit, false);
    let range = hit.travel;
// @else
    let range = limit;
// @end
// @if triangle_trace
    let startPoint=p+n*0.0004;
    let contact=meshCast(startPoint,ray,0.0002,range,false);
    let end=contact.distance*g.cardOrigin.w;
// @else
    let end=range*g.cardOrigin.w;
// @end
    let steps = select(select(28, 43, g.options.x >= 2.0), 62, g.options.x >= 3.0);
    var t = 0.085;
    for (var k = 0; k < steps; k++) {
        let point = origin + ray * t;
        if t > end || !insideCards(point) { break; }
        let record = cardRecord(vec3i(point));
        let local = fract(point);
        let leave = cardExit(local, ray, inv);
        if record.w == 0 {
// @if layered_cards
            let plane = rayCard(record, local, ray, leave, t, end);
            if plane.area > 0.0 {
                let at = plane.at;
                let card = at / 2;
                let h = plane.h;
                let slope = plane.slope;
                let coverage = smoothstep(0.03, 0.7, plane.area) * smoothstep(0.004, 0.19, abs(slope));
// @else
            let card = cardAddress(record);
            let axis = cardAxis(card);
            var quadrant = cardQuadrant(local + 0.5 * leave * ray, axis);
            for (var j = 0; j < 2; j++) {
                let at = 2 * card + quadrant;
                let surface = textureLoad(cardNormal, at, 0);
                let alpha = textureLoad(cardBase, at, 0).a;
                if surface.b <= 0.0 || alpha <= 0.0 { break; }
                let normal = unpackNormal(surface.xy);
                let slope = dot(normal, ray);
                if abs(slope) < 0.009 { break; }
                let center = cardPoint(quadrant, alpha, axis);
                let h = dot(normal, center - local) / slope;
                if h < -0.048 || h > leave + 0.048 || t + h < 0.16 || t + h > end { break; }
                // Refine once if the plane hit falls in another quadrant.
                let q = cardQuadrant(local + h * ray, axis);
                if j == 0 && any(q != quadrant) { quadrant = q; continue; }
                let coverage = smoothstep(0.03, 0.7, surface.b) * smoothstep(0.004, 0.19, abs(slope));
// @end
                var light = cardRadiance(card, textureLoad(litCards, at, 0), cone * (t + h));
// @if radiosity
                if slope<0.0 {light+=cardIndirect(card);}
                else if transfer {light=vec3f(0);}
// @end
// @if transport_links
                let address = select(0u, u32(1 + at.x + 1024 * at.y), slope < 0.0);
                return CardHit(vec4f(light, coverage), (t + h) / g.cardOrigin.w, address);
// @else
                return CardHit(vec4f(light, coverage), (t + h) / g.cardOrigin.w);
// @end
            }
        }
        t += cardStep(record, leave);
    }
// @if triangle_trace
    if contact.index>=0 {
        let k=meshRecord(u32(contact.index));
        let surface=meshTree[k+3u];
        let q=startPoint+contact.distance*ray;
        let winding=meshWinding(k);
        let normal=select(winding,-winding,dot(winding,ray)>0.);
        let grid=(q-g.cardOrigin.xyz)*g.cardOrigin.w;
        let direct=cardIrradiance(grid,q,normal);
        let rgb=surface.rgb*(surface.w*g.cardLo.w+direct);
        let value=vec4f(min(vec3f(255),rgb),1);
// @if transport_links
        return CardHit(value,contact.distance,0u);
// @else
        return CardHit(value,contact.distance);
// @end
    }
// @end
// @if card_occluders
    if hit.index >= 0 {
        let item = boxes.objects[hit.index];
        var light = item.base.rgb * (item.center.w * g.cardLo.w);
        let reflectance = item.base.rgb * item.base.w;
        if any(reflectance > vec3f(0)) {
            let q = p0 + ray * hit.travel;
            light += reflectance * cardIrradiance(origin + ray * end, q, hit.normal);
        }
// @if transport_links
        return CardHit(vec4f(min(vec3f(255), light), 1), hit.travel, 0u);
// @else
        return CardHit(vec4f(min(vec3f(255), light), 1), hit.travel);
// @end
    }
// @end
    return CardHit();
}
