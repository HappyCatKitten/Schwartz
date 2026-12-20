// Each entry point uses one storage binding. A pass boundary separates the
// last write from the first read, even when both are in the same submission.
@group(0) @binding(113) var<storage,read_write> linkOutput: array<vec2u>;
@group(0) @binding(114) var<storage,read> linkInput: array<vec2u>;

// Transpose a row of cards for contiguous accesses by adjacent fragments.
// Two header words (linear RGB and valid count), then at most 'rays' hits.
// Each hit is a direct-atlas address and the unquantized estimator weight.
fn linkBase(card:vec2u, rays:u32) -> u32 {
    return card.x+card.y*512u*(2u+rays);
}

@fragment fn recordLinks(@builtin(position) pos:vec4f) -> @location(0) vec4f {
    let site=diffusePatch(vec2i(pos.xy));
    let rays=u32(g.cardBounce.y);
    let base=linkBase(vec2u(pos.xy),rays);
    var count=0u;
    if any(site.reflectance>vec3f(0)) {
        for(var i=0u;i<rays;i++){
            let hit=diffuseSample(site,i32(i),i32(rays));
            if hit.address!=0u && hit.light.a>0.0 {
                linkOutput[base+(count+2u)*512u]=vec2u(hit.address-1u,bitcast<u32>(hit.light.a));
                count++;
            }
        }
    }
    linkOutput[base]=bitcast<vec2u>(site.reflectance.xy);
    linkOutput[base+512u]=vec2u(bitcast<u32>(site.reflectance.z),count);
    // This attachment is unpublished until the first complete replay.
    return vec4f(0);
}

fn replayLinks(card:vec2u, indirect:bool) -> vec4f {
    let rays=u32(g.cardBounce.y);
    let base=linkBase(card,rays);
    let header=linkInput[base+512u];
    let reflectance=bitcast<vec3f>(vec3u(linkInput[base],header.x));
    if all(reflectance==vec3f(0)) {return vec4f(0);}
    var sum=vec3f(0);
    for(var i=0u;i<header.y;i++){
        let link=linkInput[base+(i+2u)*512u];
        let at=vec2i(i32(link.x & 1023u),i32(link.x >> 10u));
        var light=exp2(textureLoad(litCards,at,0).rgb*8.0)-1.0;
        if indirect {light+=cardIndirect(at/2);}
        sum+=light*bitcast<f32>(link.y);
    }
    // Misses have zero weight but are included in the sampling density.
    return diffuseResult(reflectance,sum,i32(rays));
}

@fragment fn replayDirect(@builtin(position) pos:vec4f) -> @location(0) vec4f {
    return replayLinks(vec2u(pos.xy),false);
}
@fragment fn replayIndirect(@builtin(position) pos:vec4f) -> @location(0) vec4f {
    return replayLinks(vec2u(pos.xy),true);
}
