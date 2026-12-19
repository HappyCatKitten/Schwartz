// Primary virtual geometry. The planner supplies a complete resident cover
// and its ancestors. Classification never requests or dereferences a mesh.
struct Placement {
    eyeFocal: vec4f,
    ids: vec4u, // original instance, object, mount generation, debug colors
}
struct Page {
    centerError: vec4f,
    extentThreshold: vec4f, // negative threshold indicates a terminal page
    links: vec4u, // parent, placement, (slot << 18) | page, depth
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
                (u32(prior) << 3u) | (page.links.w << 4u) | ((page.links.x + 1u) << 10u);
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
    let light = 0.74 + 0.021 * f32(min(page.links.w, 12u));
    return Transform(t.r0, t.r1, t.r2, vec4f((0.24 + color * 0.00296) * light, t.colorID.w),
                     vec4f(0.6, 0, 0.12, -1));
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
        let page = pages[i];
        let place = placements[page.links.y];
        var transform = transforms[place.ids.x];
        if place.ids.w != 0u { transform = tintPage(transform, page); }
        compacted[batch.z + emitted] = transform;
        mask |= 1u << j;
        emitted++;
    }
    // firstInstance stays zero. The host binds the span as vertex slot 1,
    // so the optional indirect-first-instance feature is unnecessary.
    commands[batchIndex] = Indirect(batch.y, emitted, 0u, 0, 0u, mask);
}
