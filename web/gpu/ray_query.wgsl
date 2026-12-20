
@group(0) @binding(0) var<storage,read> meshRays:array<vec4f>;
@group(0) @binding(1) var<storage,read_write> meshHits:array<vec4f>;
@compute @workgroup_size(64)
fn meshQuery(@builtin(global_invocation_id) id:vec3u) {
    let j=2u*id.x;
    if j>=arrayLength(&meshRays) {return;}
    let origin=meshRays[j];
    let dir=meshRays[j+1u];
    let h=meshCast(origin.xyz,dir.xyz,origin.w,dir.w,false);
    let dst=3u*id.x;
    var primary=vec4f(0,0,0,-1);
    var orientation=vec4f(0);
    var ids=vec2f(0);
    if h.index>=0 {
        let k=meshRecord(u32(h.index));
        primary=vec4f(h.distance,h.uv,f32(h.index));
        orientation=vec4f(meshWinding(k),meshTree[k].w);
        ids=vec2f(meshTree[k+1u].w,meshTree[k+2u].w);
    }
    meshHits[dst]=primary;
    meshHits[dst+1u]=orientation;
    meshHits[dst+2u]=vec4f(ids,f32(h.visits),f32(h.tests));
}
