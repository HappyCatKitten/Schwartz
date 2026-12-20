// Six half-resolution reductions packed in a single buffer. Align to a
// 64-pixel tile so each entry has exactly four children, even on odd targets.
// Two independent dispatches produce 2/4/8 and 16/32/64-pixel levels.
@group(0) @binding(4) var currentDepth: texture_depth_2d;
@group(0) @binding(102) var<storage,read_write> minima: array<f32>;
var<workgroup> patchDepth: array<f32,64>;

fn cellAddress(size: vec2u, cell: vec2u, level: u32) -> u32 {
    let area = size.x*size.y;
    let offset = (area-(area>>(2u*(level-1u))))/3u;
    return offset+cell.y*(size.x>>level)+cell.x;
}

fn depthQuad(base: u32, pitch: u32) -> f32 {
    return min(min(patchDepth[base],patchDepth[base+pitch]),
               min(patchDepth[base+8u*pitch],patchDepth[base+9u*pitch]));
}

fn writePatch(size: vec2u, cell: vec2u, lane: vec2u, level: u32, value: f32) {
    let i = lane.y*8u+lane.x;
    patchDepth[i] = value;
    minima[cellAddress(size,cell,level)] = value;
    workgroupBarrier();

    // Reduce in place. Each active lane reads a disjoint square and
    // replaces only its own top-left corner, then all lanes synchronize.
    let bits = lane.x|lane.y;
    if (bits&1u)==0u {
        let d = depthQuad(i,1u);
        patchDepth[i] = d;
        minima[cellAddress(size,cell/2u,level+1u)] = d;
    }
    workgroupBarrier();
    if (bits&3u)==0u {
        minima[cellAddress(size,cell/4u,level+2u)] = depthQuad(i,2u);
    }
}

@compute @workgroup_size(8,8)
fn reflectionFine(@builtin(global_invocation_id) id: vec3u, @builtin(local_invocation_id) lane: vec3u) {
    let dim = textureDimensions(currentDepth);
    let at = id.xy*2u;
    var d = 1.0;
    if all(at<dim) {
        let end = min(at+1u,dim-1u);
        d = min(min(textureLoad(currentDepth,at,0),textureLoad(currentDepth,end,0)),
                min(textureLoad(currentDepth,vec2u(at.x,end.y),0),textureLoad(currentDepth,vec2u(end.x,at.y),0)));
    }
    let size = (dim+63u)/64u*64u;
    writePatch(size,id.xy,lane.xy,1u,d);
}

@compute @workgroup_size(4,4)
fn reflectionCoarse(@builtin(global_invocation_id) id: vec3u, @builtin(local_invocation_id) lane: vec3u) {
    let size = (textureDimensions(currentDepth)+63u)/64u*64u;
    let at = cellAddress(size,id.xy*2u,3u);
    let next = at+size.x/8u;
    let d = min(min(minima[at],minima[at+1u]),min(minima[next],minima[next+1u]));
    writePatch(size,id.xy,lane.xy,4u,d);
}
