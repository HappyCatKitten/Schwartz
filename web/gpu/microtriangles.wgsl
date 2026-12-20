// Hybrid rasterizer for a single-sample, non-reversed depth target.
// The same post-occlusion indirect arguments drive both paths. No CPU
// triangle scan or GPU readback participates in choosing a path.
@group(0) @binding(12) var<storage,read> microBatches: array<vec4u>;
@group(0) @binding(13) var<storage,read> microCommands: array<u32>;
@group(0) @binding(14) var<storage,read_write> microWork: vec4u;
@group(0) @binding(15) var<storage,read_write> microSpans: array<vec4u>;
// Three indirect draws, then eight diagnostic words.
@group(0) @binding(16) var<storage,read_write> microArgs: array<atomic<u32>>;
@group(0) @binding(17) var<storage,read_write> microFragments: array<vec2u>;
struct MicroDepths { first: atomic<u32>, second: atomic<u32> }
@group(0) @binding(18) var<storage,read_write> microDepths: array<MicroDepths>;
@group(0) @binding(19) var<storage,read_write> conventional: array<u32>;
@group(0) @binding(20) var microEarly: texture_depth_2d;
@group(0) @binding(21) var<storage,read_write> microPixels: array<vec4u>;
@group(0) @binding(22) var<storage,read> triangleKeys: array<u32>;

// One workgroup performs a bounded prefix scan of contiguous ranges. Each
// range can expand independently and still preserve original primitive order.
var<workgroup> prefixScratch: array<vec2u,128>;
fn inclusiveSum(lane: u32, pair: vec2u) -> vec2u {
    var value = pair;
    for (var stride=1u; stride<128u; stride*=2u) {
        prefixScratch[lane] = value;
        workgroupBarrier();
        if lane>=stride {value += prefixScratch[lane-stride];}
        workgroupBarrier();
    }
    return value;
}

@compute @workgroup_size(128)
fn planMicroTriangles(@builtin(local_invocation_index) lane: u32) {
    let count = arrayLength(&microBatches);
    let stride = (count+127u)/128u;
    let lo = lane*stride;
    let hi = min(lo+stride,count);
    var size = vec2u(0);
    for (var i=lo; i<hi; i++) {
        let n = microCommands[i*6u]/3u;
        let copies = microCommands[i*6u+1u];
        size += copies*vec2u(n,(n+63u)/64u);
    }
    let end = inclusiveSum(lane,size);
    if lane==127u {
        microWork = vec4u(end.y,1,1,end.x);
        atomicStore(&microArgs[12],end.x);
        atomicStore(&microArgs[13],end.y);
    }
    var cursor = end-size;
    for (var i=lo; i<hi; i++) {
        let first = microBatches[i].z;
        let n = microCommands[i*6u]/3u;
        let copies = microCommands[i*6u+1u];
        for (var j=0u; j<copies; j++) {
            for (var k=0u; k<n; k+=64u) {
                let key = ((first+j)<<16u) | k;
                microSpans[cursor.y] = vec4u(cursor.x+k,key,min(64u,n-k),0);
                cursor.y++;
            }
            cursor.x += n;
        }
    }
}

fn insideMicroFrustum(v: vec4f) -> bool {
    return v.w>0.05 && all(abs(v.xy)<vec2f(v.w)) && v.z>0.0 && v.z<v.w;
}
fn crossScreen(a: vec2f, b: vec2f) -> f32 {
    return a.x*b.y-a.y*b.x;
}
fn oneNorm(a: vec2f) -> f32 {
    return abs(a.x)+abs(a.y);
}
// Results 0..3 retain the original hardware triangle for clipping, extent,
// uncertain edge coverage, or multiple samples. 4 certifies no coverage.
// A covered software sample encodes its pixel plus 8, and a depth bit pattern.
fn rasterCandidate(a: vec4f, b: vec4f, c: vec4f) -> vec2u {
    if !insideMicroFrustum(a) || !insideMicroFrustum(b) || !insideMicroFrustum(c) {
        return vec2u(0);
    }
    let size = g.size.xy;
    let halfSize = size*0.5;
    let scale = halfSize*vec2f(1,-1);
    let pa = (a.xy/a.w)*scale+halfSize;
    let pb = (b.xy/b.w)*scale+halfSize;
    let pc = (c.xy/c.w)*scale+halfSize;
    let low = min(pa,min(pb,pc));
    let high = max(pa,max(pb,pc));
    if any(high-low>vec2f(2.5)) {return vec2u(1,0);}
    // Allow each projected coordinate to move by a whole sixteenth of a
    // pixel plus a scale-dependent projection margin. A sample on a shared
    // edge goes back through the device's own top-left coverage convention.
    let guard = 0.0625+0.000002*max(size.x,size.y);
    let lo = ceil(low-vec2f(0.5+guard));
    let hi = floor(high-vec2f(0.5-guard));
    if any(lo>hi) {return vec2u(4,0);}
    let z = vec3f(a.z/a.w,b.z/b.w,c.z/c.w);
    var result = vec2u(4,0);
    for (var y=u32(lo.y); y<=u32(hi.y); y++) {
        for (var x=u32(lo.x); x<=u32(hi.x); x++) {
            let at = vec2f(vec2u(x,y))+0.5;
            let da = pa-at;
            let db = pb-at;
            let dc = pc-at;
            let edge = vec3f(crossScreen(db,dc),crossScreen(dc,da),crossScreen(da,db));
            // Bound the determinant perturbation of both edge endpoints.
            let norm = vec3f(oneNorm(da),oneNorm(db),oneNorm(dc));
            let slack = guard*(norm.yzx+norm.zxy+2.0*guard);
            let positive = edge>slack;
            let negative = edge< -slack;
            if any(positive)&&any(negative) {continue;}
            if !all(positive)&&!all(negative) {return vec2u(2,0);}
            // The computed sample and its hardware equivalent must lie in
            // this interval. Larger depth variation returns to hardware.
            if max(z.x,max(z.y,z.z))-min(z.x,min(z.y,z.z))>0.00003 {return vec2u(2,0);}
            if result.x!=4u {return vec2u(3,0);}
            let w = edge.yz/dot(edge,vec3f(1));
            let depth = z.x+dot(z.yz-z.xx,w);
            result = vec2u(8u+y*u32(size.x)+x,bitcast<u32>(depth));
        }
    }
    return result;
}

fn cornerPosition(page: vec4u, k: u32, actor: VisibleInstance) -> vec4f {
    // The host excludes deformed and alpha-tested meshes. Only fetch the
    // position words needed for the identical rigid instance transform.
    let index = page.x+12u*pageWords[page.y+k];
    let position = bitcast<vec3f>(vec3u(pageWords[index],pageWords[index+1],pageWords[index+2]));
    let p = vec4f(position,1);
    let world = vec3f(dot(actor.r0,p),dot(actor.r1,p),dot(actor.r2,p));
    return project(g.clip,world);
}
// Aggregate the depth-draw append and diagnostics once per span.
var<workgroup> localCounts: array<atomic<u32>,6>;
var<workgroup> scratchOffset: u32;
@compute @workgroup_size(64)
fn rasterMicroTriangles(@builtin(workgroup_id) group: vec3u, @builtin(local_invocation_index) lane: u32) {
    if lane<6u {atomicStore(&localCounts[lane],0u);}
    workgroupBarrier();
    let span = microSpans[group.x];
    let packed = span.y+lane;
    var rank = 64u;
    if lane<span.z {
        let row = packed>>16u;
        let page = pageRows[row];
        let actor = visibleInstances[row];
        let k = 3u*(packed&65535u);
        let result = rasterCandidate(cornerPosition(page,k,actor),
            cornerPosition(page,k+1u,actor),cornerPosition(page,k+2u,actor));
        microFragments[span.x+lane] = result;
        if result.x<4u {
            // The scratch depth draw needs only the nearest depth, so this
            // temporary list may be unordered. The final draw is stable.
            rank = atomicAdd(&localCounts[0],1u);
            atomicAdd(&localCounts[2u+result.x],1u);
        } else if result.x>=8u {
            let sampleIndex = result.x-8u;
            // Each candidate that loses, or is displaced, competes for
            // second place. Reversed positive float bits put nearer first.
            let value = ~result.y;
            let old = atomicMax(&microDepths[sampleIndex].first,value);
            atomicMax(&microDepths[sampleIndex].second,min(value,old));
            atomicAdd(&localCounts[1],1u);
        }
    }
    workgroupBarrier();
    if lane<6u {
        let total = atomicLoad(&localCounts[lane]);
        if total!=0u {
            if lane==0u {scratchOffset = atomicAdd(&microArgs[0],total*3u)/3u;}
            else {atomicAdd(&microArgs[13u+lane],total);}
        }
    }
    workgroupBarrier();
    if rank<64u {conventional[scratchOffset+rank] = packed;}
}

// A single hardware depth pass with the ordinary solids and retained
// triangles protects close intersections. If the nearest two candidates
// might tie, every candidate there returns to the original hardware order.
fn testMicroSample(sampleIndex: u32, bits: u32, packed: u32) -> bool {
    let size = textureDimensions(microEarly);
    let at = vec2u(sampleIndex%size.x,sampleIndex/size.x);
    let hw = textureLoad(microEarly,at,0);
    let first = ~atomicLoad(&microDepths[sampleIndex].first);
    let next = atomicLoad(&microDepths[sampleIndex].second);
    let nearest = bitcast<f32>(first);
    if abs(hw-nearest)<=0.000035 {return true;}
    // An ordinary mesh can hide a tie between two streamed triangles.
    // Preserve the ID under that mesh even though it will be shaded later.
    if nearest>hw && atomicLoad(&microArgs[19])!=0u {return true;}
    if next!=0u && bitcast<f32>(~next)-nearest<=0.000070 {return true;}
    if first==bits && nearest<hw {
        let index = atomicAdd(&microArgs[8],1u);
        microPixels[index] = vec4u(sampleIndex,bits,pageRows[packed>>16u].w,packed);
    }
    return false;
}

var<workgroup> retained: array<atomic<u32>,2>;
@compute @workgroup_size(64)
fn resolveMicroTriangles(@builtin(workgroup_id) group: vec3u, @builtin(local_invocation_index) lane: u32) {
    if lane<2u {atomicStore(&retained[lane],0u);}
    workgroupBarrier();
    let span = microSpans[group.x];
    if lane<span.z {
        let value = microFragments[span.x+lane];
        var keep = value.x<4u;
        if value.x>=8u {keep = testMicroSample(value.x-8u,value.y,span.y+lane);}
        if keep {atomicOr(&retained[lane>>5u],1u<<(lane&31u));}
    }
    storageBarrier();
    workgroupBarrier();
    if lane==0u {
        microSpans[group.x] = vec4u(atomicLoad(&retained[0]),atomicLoad(&retained[1]),span.y,0);
    }
}

fn spanSize(span: vec4u) -> u32 {
    return countOneBits(span.x)+countOneBits(span.y);
}
@compute @workgroup_size(128)
fn prefixMicroTriangles(@builtin(local_invocation_index) lane: u32) {
    let count = atomicLoad(&microArgs[13]);
    let stride = (count+127u)/128u;
    let lo = lane*stride;
    let hi = min(lo+stride,count);
    var n = 0u;
    for (var i=lo; i<hi; i++) {n += spanSize(microSpans[i]);}
    let end = inclusiveSum(lane,vec2u(n,0)).x;
    if lane==127u {atomicStore(&microArgs[4],end*3u);}
    var cursor = end-n;
    for (var i=lo; i<hi; i++) {
        microSpans[i].w = cursor;
        cursor += spanSize(microSpans[i]);
    }
}
@compute @workgroup_size(64)
fn scatterMicroTriangles(@builtin(workgroup_id) group: vec3u, @builtin(local_invocation_index) lane: u32) {
    let span = microSpans[group.x];
    let mask = select(span.x,span.y,lane>=32u);
    let bit = 1u<<(lane&31u);
    if (mask&bit)==0u {return;}
    let rank = countOneBits(mask&(bit-1u))+select(0u,countOneBits(span.x),lane>=32u);
    conventional[span.w+rank] = span.z+lane;
}

// Only the hardware list invokes triangle rasterization. The software list
// contains one unique winning pixel per address. Point-list export copies
// that depth and key into the normal attachment without storage-image atomics.
@vertex fn retainedTriangle(@builtin(vertex_index) corner: u32) -> Identity {
    let packed = triangleKeys[corner/3u];
    let row = packed>>16u;
    let page = pageRows[row];
    let k = 3u*(packed&65535u)+corner%3u;
    let position = cornerPosition(page,k,visibleInstances[row]);
    return Identity(position,vec2u(page.w,packed));
}
@vertex fn exportMicroPixel(@location(0) pixel: vec4u) -> Identity {
    let width = u32(g.size.x);
    let uv = (vec2f(vec2u(pixel.x%width,pixel.x/width))+0.5)/g.size.xy;
    return Identity(vec4f(uv*vec2f(2,-2)+vec2f(-1,1),bitcast<f32>(pixel.y),1),pixel.zw);
}
