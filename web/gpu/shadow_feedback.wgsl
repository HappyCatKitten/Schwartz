// Count actual receivers from the primary opaque pass. The normal bias,
// light-space address and shared edge blend are the same as pageShadow().
// Each cell stores the sample count and the sum of (1 + 255 * weight).
// The second component stays zero for unmapped pages.
@group(0) @binding(91) var<storage,read_write> receiverBins: array<atomic<u32>,512>;

// One packed counter per page in each 8x8 workgroup. Sixty-four receivers
// can contribute at most 16384 in the upper half, so halves never overflow.
var<workgroup> tileCounts: array<atomic<u32>,256>;

fn observeReceiver(p: vec2u, size: vec2u) {
    if any(p>=size) {return;}
    let pixel = vec2i(p);
    let depth = textureLoad(depthTex,pixel,0);
    if depth>=0.9999999 {return;}
    let point = reconstruct((vec2f(p)+0.5)/vec2f(size),depth);
    var n = unpackNormal(textureLoad(normalTex,pixel,0).rg);
// @if surfaces
// @if material_layers
    let record = textureLoad(irradianceTex,pixel,0);
    let baked = select(record,vec4f(0),isOptical(record));
// @else
    let baked = textureLoad(irradianceTex,pixel,0);
// @end
    // Daytime lightmaps already provide solar visibility on these surfaces.
    if g.debug.x==0.0 && baked.a>0.0 && baked.a<0.5 {return;}
// @if canopy
    if baked.a==0.0 && any(baked.rgb*g.canopy.x>vec3f(0)) && dot(n,g.sun.xyz)<0.0 {n = -n;}
// @end
// @end
    let slope = 1.0-saturate(dot(n,g.sun.xyz));
// @if stable_sun
    let address=levelAddress(point,n,slope);
    let index=levelIndex(address);
    if index>=256u { return; }
    let entry=g.pageTable[index>>2u][index&3u];
    var opacity=1.0;
    if g.pageTable[63].w!=1u {
        let texel=1.0/max(1.0,g.debug.w);
        let offset=0.004+(0.36+slope)*texel*78.0;
        let near=shadowCoord(g.shadow0,point+n*offset,(0.007+0.014*slope+texel*5.0)/320.0);
        opacity=1.0-edgeFade(near);
        if opacity<=0.0 {return;}
    }
// @else
    // The far cascade never reads fine pages. Apply the near-cascade
    // envelope to the diagnostic weight and skip fully faded receivers.
    let texel = 1.0/max(1.0,g.debug.w);
    let offset = 0.004+(0.36+slope)*texel*78.0;
    let near = shadowCoord(g.shadow0,point+n*offset,(0.007+0.014*slope+texel*5.0)/320.0);
    let opacity = 1.0-edgeFade(near);
    if opacity<=0.0 {return;}
    let normalBias = 0.002+(0.50+slope*1.15)*g.pageParams.y;
    let address = (g.pageClip*vec4f(point+n*normalBias,1)).xyz;
    if !insidePages(address) {return;}
    let tile = vec2u(address.xy);
    let index = 16u*tile.y+tile.x;
    let entry = pageEntry(address.xy);
// @end
    var encoded = 0u;
    if entry!=0u {encoded = 1u+u32(round(255.0*opacity*pageWeight(entry,fract(address.xy))));}
    atomicAdd(&tileCounts[index],(encoded<<16u)|1u);
}

@compute @workgroup_size(8,8)
fn shadowReceivers(@builtin(global_invocation_id) id: vec3u, @builtin(local_invocation_index) lane: u32) {
    if g.pageParams.x<=0.0 {return;}
    let size = textureDimensions(depthTex);
    let stride = (max(size.x,size.y)+511u)/512u;
    let start = id.xy*stride;
    if all(start<size) {observeReceiver(min(start+stride/2u,size-1u),size);}
    workgroupBarrier();
    for(var i=lane;i<256u;i+=64u){
        let value = atomicLoad(&tileCounts[i]);
        if value!=0u {
            atomicAdd(&receiverBins[2u*i],value&65535u);
            if value>=65536u {atomicAdd(&receiverBins[2u*i+1u],value>>16u);}
        }
    }
}
