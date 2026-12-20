// The ordinary grid occupies the left columns of every image. Additional
// columns hold at most one sample per selected tile. Spread a reduced quota
// across X with integer bin centres, then rotate the pattern between rows.
fn extraCell(slot: vec2i) -> vec2i {
    let count = vec4i(g.adaptive);
    let col = slot.x - count.x;
    if col * count.w + slot.y >= count.z { return vec2i(-1); }
    if count.y == count.x { return vec2i(col, slot.y); }
    let x = (2 * col + 1) * count.x / (2 * count.y);
    return vec2i((x + 11 * slot.y) % count.x, slot.y);
}
fn extraSlot(cell: vec2i) -> vec2i {
    let count = vec4i(g.adaptive);
    if any(cell < vec2i(0)) || any(cell >= count.xw) { return vec2i(-1); }
    if count.y == count.x { return cell + vec2i(count.x, 0); }
    let x = (cell.x + count.x - (11 * cell.y) % count.x) % count.x;
    let col = (2 * x + 1) * count.y / (2 * count.x);
    let slot = vec2i(count.x + col, cell.y);
    return select(vec2i(-1), slot, extraCell(slot).x == cell.x);
}
fn extraPixel(cell: vec2i, code: f32) -> vec2i {
    // Alpha holds a nonzero 8-bit local address on an adaptive raw probe.
    // Store positions in bottom-up order, like the regular probe grid.
    let key = i32(round(code * 255.0)) - 1;
    let p = cell * i32(g.cardFlags.z) + vec2i(key % 16, key / 16);
    return vec2i(p.x, i32(g.size.y) - 1 - p.y);
}
fn extraMetadata(slot: vec2i) -> vec4f {
    return textureLoad(probeHistory, slot + vec2i(i32(g.adaptive.y), 0), 0);
}
// Both tangent planes must agree. A grazing face lying close to the query
// plane alone is poor evidence of a shared receiver at a crease.
fn probeAgreement(n: vec3f, m: vec3f, delta: vec3f, z: f32) -> f32 {
    let gap = max(abs(dot(n, delta)), abs(dot(m, delta))) / (0.020 + 0.0035 * z);
    return square(square(saturate(dot(n,m)))) / (1.0 + square(square(gap)));
}
fn chooseProbe(cell: vec2i) -> f32 {
    let mid = probePixel(cell);
    let d0 = textureLoad(depthTex, mid, 0);
    let p0 = probePoint(mid);
    let n0 = unpackNormal(textureLoad(normalTex, mid, 0).xy);
    let span = i32(g.cardFlags.z);
    let stride = select(3, 5, span == 12);
    var score = 0.0;
    var best = 0.0;
    // Two short, interleaved sweeps visit each row and column twice.
    // They pick up narrow rails even when all regular centres miss them.
    for (var i = 0; i < span * 2; i++) {
        let x = i % span;
        let y = (x * stride + (i / span) * (span / 2)) % span;
        let q = cell * span + vec2i(x, y);
        if any(q >= vec2i(g.size.xy)) { continue; }
        let px = vec2i(q.x, i32(g.size.y) - 1 - q.y);
        let d = textureLoad(depthTex, px, 0);
        if d >= 0.999999 { continue; }
        let t = (vec2f(px) + 0.5) * g.size.zw;
        let p = reconstruct(t, d);
        let n = unpackNormal(textureLoad(normalTex, px, 0).xy);
        let agreement = probeAgreement(n, n0, p - p0, probeDepth(min(d, d0)));
        if d0 < 0.999999 && agreement >= 0.55 { continue; }
        if !insideCards((p - g.cardOrigin.xyz) * g.cardOrigin.w) { continue; }
        let offset = vec2f(px - mid) / g.cardFlags.z;
        let rank = (1.0 - agreement) * select(1.0, 1.65, d < d0) / (1.0 + dot(offset,offset));
        if rank > score {
            score = rank;
            best = f32(1 + x + 16 * y) / 255.0;
        }
    }
    if best <= 0.0 { return 0.0; }

    // A neighbouring centre can already see the winning surface. Check
    // confidence using the same four donors as half-resolution gathering.
    let px = extraPixel(cell, best);
    let p = probePoint(px);
    let n = unpackNormal(textureLoad(normalTex, px, 0).xy);
    let z = distance(p, g.eye.xyz);
    let grid = probeUV((vec2f(px) + 0.5) * g.size.zw) - 0.5;
    let frac = fract(grid);
    var support = 0.0;
    for (var i = 0; i < 4; i++) {
        let offset = vec2i(i & 1, i >> 1u);
        let other = vec2i(floor(grid)) + offset;
        if any(other < vec2i(0)) || any(other >= vec2i(g.adaptive.xw)) { continue; }
        let at = probePixel(other);
        let m = unpackNormal(textureLoad(normalTex, at, 0).xy);
        let w = mix(1.0-frac, frac, vec2f(offset));
        support += w.x * w.y * probeAgreement(n, m, probePoint(at) - p, z);
    }
    return select(best, 0.0, support >= 0.48);
}

// A moving surface may switch from a regular centre to an extra sample
// or back again. Retain the same receiver's history across both cases.
// A spare byte stores the regular centre's coarse octahedral normal.
fn adaptiveHistory(p: vec3f, n: vec3f, color: vec3f, lo: vec3f, hi: vec3f) -> vec3f {
    let old = g.previous * vec4f(p, 1);
    if g.cardFlags.w <= 0.0 || old.w <= 0.01 || any(abs(old.xy) >= vec2f(old.w)) { return color; }
    let projected = (old.xy * (0.5 / old.w) + 0.5) * g.size.xy;
    let grid = (projected - 0.5) / g.cardFlags.z - 0.5;
    let f = fract(grid);
    let limit = 0.034 + 0.015 * old.w;
    var prev = vec3f(0);
    var accepted = 0.0;
    for (var i = 0; i < 4; i++) {
        let d = vec2i(i & 1, i >> 1u);
        let q = vec2i(floor(grid)) + d;
        if any(q < vec2i(0)) || any(q >= vec2i(g.adaptive.xw)) { continue; }
        let value = textureLoad(probeHistory, q, 0);
        let dz = abs(exp2(12.0 * value.a) - 1.0 - old.w);
        if value.a <= 0.0 || dz > limit { continue; }
        let slot = extraSlot(q);
        if slot.x >= 0 {
            let code = i32(round(extraMetadata(slot).w * 255.0));
            let m = unpackNormal(vec2f(vec2i(code%16,code/16)) / 15.0);
            if dot(n,m) < 0.80 { continue; }
        }
        let w = mix(1.0 - f, f, vec2f(d));
        prev += value.rgb * (w.x * w.y);
        accepted += w.x * w.y;
    }
    if accepted < 0.85 {
        let tile = vec2i(floor(projected / g.cardFlags.z));
        let slot = extraSlot(tile);
        if slot.x >= 0 {
            let info = extraMetadata(slot);
            let tap = textureLoad(probeHistory, slot, 0);
            let dz = abs(exp2(12.0 * tap.a) - 1.0 - old.w);
            if info.x > 0.0 && dz < limit && dot(n,unpackNormal(info.yz)) > 0.86 {
                let pixel = extraPixel(tile,info.x);
                let centre = vec2f(vec2i(pixel.x,i32(g.size.y)-1-pixel.y)) + 0.5;
                let drift = distance(projected,centre) / g.cardFlags.z;
                let weight = 1.0 - smoothstep(0.5, 1.0, drift);
                prev += tap.rgb * weight;
                accepted += weight;
            }
        }
    }
    if accepted < 0.025 { return color; }
    let prior = clamp(prev / accepted, lo - 0.024, hi + 0.024);
    return mix(color, prior, g.cardFlags.w * smoothstep(0.025, 0.6, accepted));
}

fn filterExtra(pos: vec2i) -> vec4f {
    let isMeta = pos.x >= i32(g.adaptive.x + g.adaptive.y);
    let slot = pos - vec2i(select(0, i32(g.adaptive.y), isMeta), 0);
    let raw = textureLoad(probeRaw, slot, 0);
    let cell = extraCell(slot);
    if cell.x < 0 { return vec4f(0); }
    if isMeta {
        let mid = round(textureLoad(normalTex, probePixel(cell), 0).xy * 15.0);
        let code = dot(mid,vec2f(1,16)) / 255.0;
        var normal = vec2f(0);
        if raw.a > 0.0 { normal = textureLoad(normalTex, extraPixel(cell,raw.a), 0).xy; }
        return vec4f(raw.a, normal, code);
    }
    if raw.a <= 0.0 { return vec4f(0); }
    let at = extraPixel(cell, raw.a);
    let n = unpackNormal(textureLoad(normalTex, at, 0).xy);
    let p = probePoint(at);
    let z = probeDepth(textureLoad(depthTex, at, 0));
    var sum = raw.rgb;
    var lo = sum;
    var hi = sum;
    var total = 1.0;
    for (var i = 0; i < 9; i++) {
        if i == 4 { continue; }
        let neighbor = cell + vec2i(i%3, i/3) - 1;
        let tap = extraSlot(neighbor);
        if tap.x < 0 { continue; }
        let v = textureLoad(probeRaw, tap, 0);
        if v.a <= 0.0 { continue; }
        let pixel = extraPixel(neighbor, v.a);
        let m = unpackNormal(textureLoad(normalTex, pixel, 0).xy);
        let delta = probePoint(pixel) - p;
        let radius = vec2f(pixel - at) / g.cardFlags.z;
        let weight = probeAgreement(n, m, delta, z) * 0.84 / (1.0 + 0.55 * dot(radius,radius));
        if weight < 0.019 { continue; }
        sum += v.rgb * weight;
        total += weight;
        lo = min(lo, v.rgb);
        hi = max(hi, v.rgb);
    }
    let color = adaptiveHistory(p,n,sum/total,lo,hi);
    return vec4f(color, log2(1.0 + z) / 12.0);
}

fn gatherExtra(uv: vec2f, p: vec3f, n: vec3f, dist: f32, base: vec2i) -> vec4f {
    var sum = vec4f(0);
    if !insideCards((p - g.cardOrigin.xyz) * g.cardOrigin.w) { return sum; }
    for (var i = 0; i < 4; i++) {
        let cell = base + vec2i(i & 1, i >> 1u);
        let slot = extraSlot(cell);
        if slot.x < 0 { continue; }
        let info = extraMetadata(slot);
        if info.x <= 0.0 { continue; }
        let at = extraPixel(cell, info.x);
        let offset = (vec2f(at) + 0.5 - uv * g.size.xy) / g.cardFlags.z;
        let radius = saturate(1.0 - 0.62 * dot(offset,offset));
        let weight = square(radius) * probeAgreement(n, unpackNormal(info.yz), probePoint(at)-p, dist);
        if weight < 0.01 { continue; }
        // Avoid bridging an intervening silhouette between similar surfaces.
        let mid = vec2i(floor((vec2f(at) + 0.5 + uv * g.size.xy) * 0.5));
        if abs(dot(n, probePoint(mid)-p)) > 0.025 + 0.005 * dist { continue; }
        let v = textureLoad(probeHistory, slot, 0);
        sum += vec4f(exp2(v.rgb * 4.0) - 1.0, 1.0) * weight;
    }
    return sum;
}
