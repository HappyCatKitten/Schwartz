
// Descriptor-only traversal of the complete mounted hierarchy, including
// nonresident nodes. Each placement owns a disjoint, bounded priority queue.
// Its result lists requested split parents in ancestor-first order.
struct Walk {
    range: vec4u, // catalog base, queue/output offset, max splits, extra triangles
    limits: vec4u, // extra bytes, pixel target bits, slot, object
}
struct Frontier {
    count: u32,
    tested: u32,
    culled: u32,
    limited: u32,
    error: f32,
}
@group(0) @binding(109) var<storage, read> catalog: array<Page>;
@group(0) @binding(110) var<storage, read> walks: array<Walk>;
@group(0) @binding(111) var<storage, read_write> heap: array<vec2u>;
@group(0) @binding(112) var<storage, read_write> proposals: array<vec2u>;

// Positive squared or linear error preserves its sort order in unsigned
// form. Use the same tie break on the local node index for every frame.
fn higher(a: vec2u, b: vec2u) -> bool {
    return a.y > b.y || (a.y == b.y && a.x < b.x);
}
fn enqueue(start: u32, length: u32, next: vec2u) {
    var i = length;
    while i != 0u {
        let parent = (i - 1u) / 2u;
        let old = heap[start + parent];
        if !higher(next, old) { break; }
        heap[start + i] = old;
        i = parent;
    }
    heap[start + i] = next;
}
fn dequeue(start: u32, remaining: u32) -> vec2u {
    let next = heap[start];
    let last = heap[start + remaining];
    var i = 0u;
    loop {
        var child = 2u * i + 1u;
        if child >= remaining { break; }
        if child + 1u < remaining && higher(heap[start + child + 1u],heap[start + child]) {
            child++;
        }
        let old = heap[start + child];
        if !higher(old, last) { break; }
        heap[start + i] = old;
        i = child;
    }
    heap[start + i] = last;
    return next;
}

// 0 outside, 1 depth-hidden, 2 potentially visible. A stale depth sample
// must never let a missing sibling punch a hole in the next frame.
fn consider(w: Walk, view: Placement, model: Transform, id: u32, q: ptr<function, Frontier>) -> u32 {
    let page = catalog[w.range.x + id];
    (*q).tested++;
    if !intersects(page, model) {
        (*q).culled++;
        return 0u;
    }
    if arrayLength(&maxDepth) > 1u && hidden(page, model) {
        (*q).culled++;
        return 1u;
    }
    if page.links.x == 0xffffffffu { return 2u; }
    let nearest = max(abs(view.eyeFocal.xyz - page.centerError.xyz) - page.extentThreshold.xyz,vec3f(0));
    let error = min(1e30, page.centerError.w * view.eyeFocal.w / max(length(nearest),0.000001));
    let threshold = bitcast<f32>(w.limits.y);
    let key = vec3u((w.limits.z << 18u) | id, view.ids.yz);
    if threshold > 0.0 && error <= threshold &&
       (error <= threshold * 0.85 || !expanded(0xffffffffu,key)) {
        (*q).error = max((*q).error,error);
        return 2u;
    }
    enqueue(w.range.y,(*q).count,vec2u(id,bitcast<u32>(error)));
    (*q).count++;
    return 2u;
}

@compute @workgroup_size(32)
fn traversePages(@builtin(global_invocation_id) invocation: vec3u) {
    let index = invocation.x;
    if index >= arrayLength(&walks) { return; }
    let view = placements[index];
    let t = transforms[view.ids.x];
    let w = walks[index];
    let start = w.range.y;
    var triangles = w.range.w;
    var bytes = w.limits.x;
    var written = 0u;
    var q: Frontier;
    _ = consider(w,view,t,0u,&q);
    // After k accepted splits at most k+1 candidates remain. Failed
    // budget checks pop a candidate without appending either child.
    while q.count > 0u && written < w.range.z {
        q.count--;
        let next = dequeue(start,q.count);
        let node = catalog[w.range.x + next.x].links;
        let a = catalog[w.range.x + node.x].links;
        let b = catalog[w.range.x + node.y].links;
        let extra = max(node.z,a.z + b.z) - node.z;
        if extra > triangles || a.w + b.w > bytes {
            q.limited++;
            q.error = max(q.error,bitcast<f32>(next.y));
            continue;
        }
        let left = consider(w,view,t,node.x,&q);
        let right = consider(w,view,t,node.y,&q);
        if max(left,right) < 2u { continue; }
        triangles -= extra;
        bytes -= a.w + b.w;
        // Carry offscreen hints in spare index bits. Rust verifies every
        // exclusion in the current guarded frustum before using it.
        let outside = (u32(left == 0u) << 30u) | (u32(right == 0u) << 31u);
        proposals[start+2u+written] = vec2u(next.x | outside,next.y);
        written++;
    }
    if q.count > 0u {
        q.limited += q.count;
        q.error = max(q.error,bitcast<f32>(heap[start].y));
    }
    proposals[start] = vec2u(written,bitcast<u32>(q.error));
    proposals[start+1u] = vec2u(q.tested,q.culled | (q.limited << 16u));
}

// One lane per candidate for dense placement batches. The mask is shared
// only within this batch. The per-lane rank matches the scalar draw order,
// including lane 31, partial batches and batches with no surviving pages.
@compute @workgroup_size(32)
fn assembleGroups(@builtin(workgroup_id) id: vec3u, @builtin(local_invocation_index) lane: u32) {
    let batch = batches[id.x];
    let bit = 1u << lane;
    if lane < batch.w && chosen(batch.z + lane) {
        atomicOr(&survivors, bit);
    }
    workgroupBarrier();
    let mask = atomicLoad(&survivors);
    if (mask & bit) != 0u {
        writePage(batch.z + lane, batch.z + countOneBits(mask & (bit - 1u)));
    }
    if lane == 0u {
        commands[id.x] = Indirect(batch.y, countOneBits(mask), 0u, 0, 0u, mask);
    }
}

// A cover contains exactly one root per participating placement. Test
// only expanded roots. Every selected page has a root writer this dispatch,
// so an old bit cannot survive a camera cut or a reordered placement list.
// SCMESH checks that child bounds nest inside their parent at every level.
@group(0) @binding(113) var<storage, read_write> blockedRoots: array<u32>;

@compute @workgroup_size(64)
fn occludeInstances(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= arrayLength(&pages) { return; }
    let root = pages[id.x];
    if root.links.x != 0xffffffffu { return; }
    let index = root.links.y;
    let expandedRoot = (decisions[id.x].w & 3u) == 3u;
    blockedRoots[index] = u32(expandedRoot && hidden(root, transforms[placements[index].ids.x]));
}

@compute @workgroup_size(32)
fn occludeGroups(@builtin(workgroup_id) id: vec3u, @builtin(local_invocation_index) lane: u32) {
    let mask = commands[id.x].selectedMask;
    var blocked = false;
    if (mask & (1u << lane)) != 0u {
        let page = pages[batches[id.x].z + lane];
        blocked = blockedRoots[page.links.y] != 0u;
    }
    filterBatch(id, lane, mask, blocked);
}
