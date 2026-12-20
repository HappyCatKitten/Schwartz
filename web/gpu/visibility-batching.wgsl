// A stable scan of the post-occlusion indirect commands produces the same
// row order, including for coincident surfaces with a strict depth test.
@group(0) @binding(23) var<storage,read> spanGroups: array<vec4u>;
@group(0) @binding(24) var<storage,read> spanCommands: array<u32>;
@group(0) @binding(25) var<storage,read_write> spanRows: array<vec4u>;
struct SpanPlan {
    args: vec4u,
    totals: array<u32,64>,
    offsets: array<u32>,
}
@group(0) @binding(26) var<storage,read_write> spanPlan: SpanPlan;
var<workgroup> spanScratch: array<u32,256>;

// Count 64-triangle spans in independent blocks. Ping-pong the scan so the
// next step never writes into the bank other lanes are still reading.
@compute @workgroup_size(128)
fn packVisibility(@builtin(global_invocation_id) index: vec3u, @builtin(local_invocation_index) lane: u32) {
    let count = arrayLength(&spanGroups);
    let i = index.x;
    var size = 0u;
    if i<count {
        let spans = (spanCommands[i*6u]+191u)/192u;
        size = spans*spanCommands[i*6u+1u];
    }
    var sum = size;
    var offset = 0u;
    for(var step=1u; step<128u; step*=2u){
        spanScratch[offset+lane] = sum;
        workgroupBarrier();
        if lane>=step {sum += spanScratch[offset+lane-step];}
        offset ^= 128u;
    }
    if lane==127u {spanPlan.totals[i/128u] = sum;}
    if i<count {spanPlan.offsets[i] = sum-size;}
}

// One workgroup per command writes disjoint ranges. The dispatch boundary
// makes all block totals visible. At most 63 earlier totals contribute.
// The final group writes the draw arguments even if every row was culled.
@compute @workgroup_size(32)
fn emitVisibility(@builtin(workgroup_id) wg: vec3u, @builtin(local_invocation_index) lane: u32) {
    let i = wg.x;
    let first = spanGroups[i].z;
    let length = spanCommands[i*6u]/3u;
    let copies = spanCommands[i*6u+1u];
    let packets = (length+63u)/64u;
    var base = spanPlan.offsets[i];
    for(var block=0u; block<i/128u; block++){base += spanPlan.totals[block];}
    if lane==0u && i+1u==arrayLength(&spanGroups) {
        spanPlan.args = vec4u(192u,base+packets*copies,0u,0u);
    }
    // Every 16-byte instance mirrors the ordinary page record. Its row
    // word holds a 13-bit row, 10-bit span number and a length from 1 to 64.
    for(var k=lane; k<packets*copies; k+=32u){
        let page = pageRows[first+k/packets];
        let packet = k%packets;
        let code = page.z | (packet<<13u) | (min(64u,length-packet*64u)<<23u);
        spanRows[base+k] = vec4u(page.xy,code,page.w);
    }
}
