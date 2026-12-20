// One aligned record for each refreshed local shadow tile. Records are
// independent of the persistent directional shadow page table.
@group(0) @binding(73) var<uniform> panelParams: vec4f;

@vertex fn clearPanel(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let v = vec2f(f32((i<<1u)&2u),f32(i&2u));
    return vec4f(v*2.0-1.0,1,1);
}

fn projectPanel(p: vec3f) -> vec4f {
// @if local_shadows
    let code = u32(panelParams.x);
    let lamp = g.lights[code & 31u];
    let basis = localBasis(lamp,code >> 5u);
    let rel = p-lamp.posRadius.xyz;
    let z = dot(rel,basis.forward);
// @else
    let lamp = g.lights[u32(panelParams.x)];
    let rel = p-lamp.posRadius.xyz;
    let z = dot(rel,lamp.cone.xyz);
// @end
    let far = lamp.posRadius.w;
    let near = 0.0125;
    let depth = ((far+near)*z-2.0*near*far)/(far-near);
    // Keep the atlas in the same row order as the local-light sampler.
    // WebGPU's render-target origin would otherwise flip each tile.
// @if local_shadows
    let xy = vec2f(dot(rel,basis.right),-dot(rel,basis.up))/basis.slope;
    return vec4f(xy,(depth+z)*0.5,z);
// @else
    let x = dot(rel,normalize(lamp.rectU.xyz));
    let y = dot(rel,normalize(lamp.rectV.xyz));
    return vec4f(0.25*x,-0.25*y,(depth+z)*0.5,z);
// @end
}

// @if cutout
@vertex fn panelDepth(v: Vertex) -> SurfaceDepth {
    return SurfaceDepth(projectPanel(casterPosition(v)),v.uv,v.tint.w,panelParams.y);
}
// @else
@vertex fn panelDepth(v: Vertex) -> @builtin(position) vec4f {
    return projectPanel(worldPosition(v));
}
// @end
