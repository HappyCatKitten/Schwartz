// Primary virtual geometry. The planner supplies a complete resident cover
// and its ancestors. Classification never dereferences nonresident data.
struct Placement {
    eyeFocal: vec4f,
    ids: vec4u, // original instance, object, mount generation, debug colors
}
struct Page {
    centerError: vec4f,
    extentThreshold: vec4f, // negative threshold indicates a terminal page
    links: vec4u, // parent, placement, (slot << 18) | page, (feedback row << 6) | depth
}
struct Transform {
    r0: vec4f,
    r1: vec4f,
    r2: vec4f,
    colorID: vec4f,
    surface: vec4f,
}
struct Indirect {
    indexCount: u32,
    instanceCount: u32,
    firstIndex: u32,
    baseVertex: i32,
    firstInstance: u32,
    // Outside the 20-byte draw arguments. Allows opt-in diagnostics to
    // identify which placements contributed without reading vertex data.
    selectedMask: u32,
}
@group(0) @binding(1) var<storage, read> placements: array<Placement>;
@group(0) @binding(2) var<storage, read> pages: array<Page>;
@group(0) @binding(3) var<storage, read> batches: array<vec4u>;
@group(0) @binding(4) var<storage, read> history: array<vec4u>;
@group(0) @binding(5) var<storage, read_write> decisions: array<vec4u>;
@group(0) @binding(6) var<storage, read> transforms: array<Transform>;
@group(0) @binding(7) var<storage, read_write> compacted: array<Transform>;
@group(0) @binding(8) var<storage, read_write> commands: array<Indirect>;

fn expanded(index: u32, key: vec3u) -> bool {
    // Sorted by logical node, then object ID. Most stationary frames hit
    // the same index. A replaced model must never inherit the old decision.
    let count = arrayLength(&history);
    if index < count && all(history[index].xyz == key) {
        return (history[index].w & 3u) == 3u;
    }
    var lo = 0u;
    var hi = count;
    while lo < hi {
        let mid = (lo + hi) / 2u;
        let old = history[mid];
        if all(old.xy == key.xy) {
            return old.z == key.z && (old.w & 3u) == 3u;
        }
        if old.x < key.x || (old.x == key.x && old.y < key.y) {
            lo = mid + 1u;
        } else {
            hi = mid;
        }
    }
    return false;
}

fn clipBound(center: vec4f, extent: vec3f, t: Transform) -> vec4f {
    // Include cancellation from large world translations, even when p is
    // close to zero. False positives are cheaper than losing an edge.
    let localMax = vec4f(abs(center.xyz) + extent, 1);
    let worldMax = vec4f(dot(abs(t.r0), localMax), dot(abs(t.r1), localMax),
                         dot(abs(t.r2), localMax), 1);
    return abs(g.clip[0]) * worldMax.x + abs(g.clip[1]) * worldMax.y
              + abs(g.clip[2]) * worldMax.z + abs(g.clip[3]);
}

fn intersects(page: Page, t: Transform) -> bool {
    // Exact AABB support along each of the six local-space clip planes.
    // Avoid dividing by w. A box straddling the eye may still be visible.
    let center = vec4f(page.centerError.xyz, 1);
    let extent = page.extentThreshold.xyz;
    let model = transpose(mat4x4f(t.r0, t.r1, t.r2, vec4f(0, 0, 0, 1)));
    let m = g.clip * model;
    let p = m * center;
    let r0 = abs(m[0].xyz + m[0].www) * extent.x
           + abs(m[1].xyz + m[1].www) * extent.y
           + abs(m[2].xyz + m[2].www) * extent.z;
    let r1 = abs(m[0].xyz - m[0].www) * extent.x
           + abs(m[1].xyz - m[1].www) * extent.y
           + abs(m[2].xyz - m[2].www) * extent.z;
    // Include cancellation from large world translations, even when p is
    // close to zero. False positives are cheaper than losing an edge.
    let localMax = vec4f(abs(center.xyz) + extent, 1);
    let worldMax = vec4f(dot(abs(t.r0), localMax), dot(abs(t.r1), localMax),
                         dot(abs(t.r2), localMax), 1);
    let bound = abs(g.clip[0]) * worldMax.x + abs(g.clip[1]) * worldMax.y
              + abs(g.clip[2]) * worldMax.z + abs(g.clip[3]);
    let epsilon = (bound.xyz + bound.www) * 0.000004 + 0.000001;
    return all(p.www + p.xyz + r0 >= -epsilon) && all(p.www - p.xyz + r1 >= -epsilon);
}

@compute @workgroup_size(64)
fn classifyPages(@builtin(global_invocation_id) id: vec3u) {
    let i = id.x;
    if i >= arrayLength(&pages) { return; }
    let page = pages[i];
    let place = placements[page.links.y];
    let key = vec3u(page.links.z, place.ids.yz);
    let visible = intersects(page, transforms[place.ids.x]);
    let threshold = page.extentThreshold.w;
    let terminal = threshold < 0.0;
    let prior = visible && !terminal && expanded(i, key);
    let nearest = max(abs(place.eyeFocal.xyz - page.centerError.xyz) - page.extentThreshold.xyz,
                      vec3f(0));
    let distanceToBox = max(length(nearest), 0.000001);
    let projected = page.centerError.w * place.eyeFocal.w / distanceToBox;
    let split = visible && !terminal &&
        (threshold == 0.0 || projected > threshold * select(1.0, 0.85, prior));
    let flags = u32(visible) | (u32(split) << 1u) | (u32(terminal) << 2u) |
                (u32(prior) << 3u) | ((page.links.w & 63u) << 4u) | ((page.links.x + 1u) << 10u);
    decisions[i] = vec4u(key, flags);
}

fn chosen(i: u32) -> bool {
    // Only the first visible unsplit page on each root-to-leaf path.
    // Check the whole path, even if a child's error slightly exceeds its
    // parent's due to precision loss. SCMESH validation bounds depth at 48.
    if (decisions[i].w & 3u) != 1u { return false; }
    var parent = pages[i].links.x;
    for (var depth = 0u; depth < 48u && parent != 0xffffffffu; depth++) {
        if (decisions[parent].w & 3u) != 3u { return false; }
        parent = pages[parent].links.x;
    }
    return parent == 0xffffffffu;
}

fn tintPage(t: Transform, page: Page) -> Transform {
    let hash = (page.links.z & 0x3ffffu) * 0x9e3779b9u + 0x7f4a7c15u;
    let color = vec3f((vec3u(hash) >> vec3u(0, 8, 16)) & vec3u(255));
    let light = 0.74 + 0.021 * f32(min(page.links.w & 63u, 12u));
    return Transform(t.r0, t.r1, t.r2, vec4f((0.24 + color * 0.00296) * light, t.colorID.w),
                     vec4f(0.6, 0, 0.12, -1));
}

fn writePage(i: u32, destination: u32) {
    let page = pages[i];
    let place = placements[page.links.y];
    var instance = transforms[place.ids.x];
    if place.ids.w != 0u { instance = tintPage(instance, page); }
    compacted[destination] = instance;
}

// One writer per unique page batch. Each owns a disjoint, bounded span of
// up to 32 transforms. This preserves order without atomics or a global scan.
@compute @workgroup_size(64)
fn assemblePages(@builtin(global_invocation_id) id: vec3u) {
    let batchIndex = id.x;
    if batchIndex >= arrayLength(&batches) { return; }
    let batch = batches[batchIndex]; // mesh, index count, first, capacity
    var emitted = 0u;
    var mask = 0u;
    for (var j = 0u; j < batch.w; j++) {
        let i = batch.z + j;
        if !chosen(i) { continue; }
        writePage(i, batch.z + emitted);
        mask |= 1u << j;
        emitted++;
    }
    // firstInstance stays zero. The host binds the span as vertex slot 1,
    // so the optional indirect-first-instance feature is unnecessary.
    commands[batchIndex] = Indirect(batch.y, emitted, 0u, 0, 0u, mask);
}

// Current-frame depth pyramid. An 8×8 workgroup reduces one 32×32 tile
// from real depth samples to 4, 8, 16 and 32 pixel blocks. The second
// dispatch takes 8×8 such tiles to 64, 128 and 256 pixel blocks. The packed
// layout avoids mip rounding at odd edges and a pass per texture level.
struct MaxTile {
    z: array<f32, 85>,
}
@group(0) @binding(9) var earlyDepth: texture_depth_2d;
@group(0) @binding(10) var<storage, read_write> maxDepth: array<MaxTile>;
var<workgroup> tile: array<f32, 84>;

fn reduceQuad(i: u32, pitch: u32) -> f32 {
    return max(max(tile[i], tile[i + 1u]), max(tile[i + pitch], tile[i + pitch + 1u]));
}

fn writeTile(index: u32, lane: u32, z: f32) {
    tile[lane] = z;
    maxDepth[index].z[lane] = z;
    workgroupBarrier();
    if lane < 16u {
        let v = reduceQuad((lane / 4u) * 16u + (lane % 4u) * 2u, 8u);
        tile[64u + lane] = v;
        maxDepth[index].z[64u + lane] = v;
    }
    workgroupBarrier();
    if lane < 4u {
        let v = reduceQuad(64u + (lane / 2u) * 8u + (lane % 2u) * 2u, 4u);
        tile[80u + lane] = v;
        maxDepth[index].z[80u + lane] = v;
    }
    workgroupBarrier();
    if lane == 0u {
        maxDepth[index].z[84] = reduceQuad(80u, 2u);
    }
}

@compute @workgroup_size(8, 8)
fn depthTiles(@builtin(workgroup_id) block: vec3u, @builtin(global_invocation_id) id: vec3u,
              @builtin(local_invocation_index) lane: u32) {
    let size = textureDimensions(earlyDepth);
    let base = id.xy * 4u;
    var z = 0.0;
    for (var y = 0u; y < 4u; y++) {
        for (var x = 0u; x < 4u; x++) {
            // Replicate the last in-range texel. An uncovered sample in a
            // partial tile still contributes clear depth (1) at every level.
            let p = min(base + vec2u(x, y), size - 1u);
            z = max(z, textureLoad(earlyDepth, vec2i(p), 0));
        }
    }
    writeTile(block.y * ((size.x + 31u) / 32u) + block.x, lane, z);
}

@compute @workgroup_size(8, 8)
fn depthSectors(@builtin(workgroup_id) block: vec3u, @builtin(global_invocation_id) id: vec3u,
                @builtin(local_invocation_index) lane: u32) {
    let grid = (textureDimensions(earlyDepth) + 31u) / 32u;
    let p = min(id.xy, grid - 1u);
    let index = grid.x * grid.y + block.y * ((grid.x + 7u) / 8u) + block.x;
    writeTile(index, lane, maxDepth[p.y * grid.x + p.x].z[84]);
}

// Bound the projected box with all eight homogeneous corners. Division is
// monotone on a segment with positive w. A near-plane crossing, cancellation,
// missing depth or any ambiguity must leave the page in the indirect list.
fn hidden(page: Page, t: Transform) -> bool {
    let center = vec4f(page.centerError.xyz, 1);
    let extent = page.extentThreshold.xyz;
    let m = g.clip * transpose(mat4x4f(t.r0, t.r1, t.r2, vec4f(0, 0, 0, 1)));
    let p = m * center;
    let x = m[0] * extent.x;
    let y = m[1] * extent.y;
    let z = m[2] * extent.z;
    let err = clipBound(center, extent, t) * 0.000004 + 0.000001;
    if !all(err < vec4f(1.e20)) { return false; }
    var lower = vec3f(1);
    var upper = vec2f(-1);
    for (var i = 0u; i < 8u; i++) {
        let v = p + select(-x, x, (i & 1u) != 0u) + select(-y, y, (i & 2u) != 0u)
                  + select(-z, z, (i & 4u) != 0u);
        if !(v.w > err.w && v.w + v.z > err.w + err.z) { return false; }
        let ndc = v.xyz / v.w;
        let delta = (err.xyz + abs(ndc) * err.w) / (v.w - err.w) + 0.000001;
        lower = min(lower, ndc - delta);
        upper = max(upper, ndc.xy + delta.xy);
    }
    let size = vec2u(g.size.xy);
    // Expand by a raster sample on all sides. Clamp only after the y flip.
    let lo = (vec2f(lower.x, -upper.y) * 0.5 + 0.5) * g.size.xy - 1.0;
    let hi = (vec2f(upper.x, -lower.y) * 0.5 + 0.5) * g.size.xy + 1.0;
    if any(hi < vec2f(0)) || any(lo >= g.size.xy) || any(lo > hi) { return false; }
    let first = vec2u(max(lo, vec2f(0)));
    let last = min(vec2u(hi), size - 1u);
    let span = max(last.x - first.x, last.y - first.y);
    // Prefer a finer test until its footprint could exceed 4×4 samples.
    var level = 0u;
    while level < 6u && span >= (12u << level) { level++; }
    let step = vec2u(level + 2u);
    let a = first >> step;
    let b = last >> step;
    if any(b - a >= vec2u(4)) { return false; }
    let grid = (size + 31u) / 32u;
    let coarse = level > 3u;
    let start = select(0u, grid.x * grid.y, coarse);
    let pitch = select(grid.x, (grid.x + 7u) / 8u, coarse);
    let n = 8u >> select(level, level - 3u, coarse);
    let offset = array<u32, 7>(0u, 64u, 80u, 84u, 64u, 80u, 84u)[level];
    // depth24plus is ordinary, non-reversed depth. Every sample in every
    // touched block must be strictly nearer, including a depth precision pad.
    let nearest = lower.z * 0.5 + 0.5 - 0.000004;
    for (var row = a.y; row <= b.y; row++) {
        for (var col = a.x; col <= b.x; col++) {
            let index = start + (row / n) * pitch + col / n;
            let element = offset + (row % n) * n + col % n;
            if index >= arrayLength(&maxDepth) || !(nearest > maxDepth[index].z[element]) {
                return false;
            }
        }
    }
    return true;
}

// The cut is already complete and immutable. Assign each batch to a single
// workgroup. Each lane captures its input before any survivors are repacked
// in place. The bitmask rank preserves the order of transforms and motion IDs.
// Bit 31 is separate from the 14-bit parent and LOD history fields.
var<workgroup> survivors: atomic<u32>;

fn filterBatch(id: vec3u, lane: u32, mask: u32, whole: bool) {
    let batch = batches[id.x];
    let bit = 1u << lane;
    let rank = countOneBits(mask & (bit - 1u));
    var t: Transform;
    if (mask & bit) != 0u {
        let index = batch.z + lane;
        t = compacted[batch.z + rank];
        if whole || hidden(pages[index], t) {
            decisions[index].w |= select(0x80000000u, 0xc0000000u, whole);
        } else {
            atomicOr(&survivors, bit);
        }
    }
    storageBarrier();
    workgroupBarrier();
    let keep = atomicLoad(&survivors);
    if (keep & bit) != 0u {
        let dest = countOneBits(keep & (bit - 1u));
        if dest != rank { compacted[batch.z + dest] = t; }
    }
    if lane == 0u {
        commands[id.x].instanceCount = countOneBits(keep);
        commands[id.x].selectedMask = keep;
    }
}

@compute @workgroup_size(32)
fn occludePages(@builtin(workgroup_id) id: vec3u, @builtin(local_invocation_index) lane: u32) {
    filterBatch(id, lane, commands[id.x].selectedMask, false);
}

// @if geometry_feedback
// One word per budget-admissible but incomplete child set. A parent is
// always drawable while waiting for its children. Only its final winning
// placements may promote a request, after frustum, LOD and depth decisions.
@group(0) @binding(96) var<storage, read_write> refinements: array<atomic<u32>>;
@compute @workgroup_size(64)
fn requestPages(@builtin(global_invocation_id) id: vec3u) {
    let i = id.x;
    if i >= arrayLength(&pages) { return; }
    let page = pages[i];
    let row = page.links.w >> 6u;
    if row == 0u || (decisions[i].w & 0x80000000u) != 0u || !chosen(i) { return; }
    let eyeFocal = placements[page.links.y].eyeFocal;
    let extent = page.extentThreshold.xyz;
    let nearest = max(abs(eyeFocal.xyz - page.centerError.xyz) - extent, vec3f(0));
    let px = eyeFocal.w / max(length(nearest), 0.000001);
    let error = page.centerError.w * px;
    let threshold = -1.0 - page.extentThreshold.w;
    if threshold > 0.0 && error <= threshold { return; }
    // Linear error, weighted by apparent size. Keep zero-error leaves
    // requestable at an explicit full-detail threshold. Positive floats
    // have the same ordering as their unsigned bit patterns.
    let footprint = clamp(length(extent) * px, 1.0, 4096.0);
    let priority = (0.001 + min(error, 1e9)) * sqrt(footprint);
    atomicMax(&refinements[row - 1u], bitcast<u32>(priority));
}
// @end
