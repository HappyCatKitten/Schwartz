// Fine directional shadows. The planner stores virtual addresses and slot
// rows bottom-up. Convert to WebGPU coordinates only at the physical sample.
@group(0) @binding(12) var shadowAtlas: texture_depth_2d;

// A render-pass clear ignores the scissor and would discard the entire cache.
// The host restricts this triangle to one slot and uses depthCompare: always.
@vertex fn clearPage(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let v = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4f(v * 2.0 - vec2f(1.0), 1.0, 1.0);
}

fn insidePages(address: vec3f) -> bool {
    return min(address.x, address.y) >= 0.0 && max(address.x, address.y) < 16.0
        && abs(address.z) <= 0.985;
}
fn pageEntry(address: vec2f) -> u32 {
    let tile = vec2u(address);
    let index = 16u * tile.y + tile.x;
    return g.pageTable[index >> 2u][index & 3u];
}
fn pageWeight(entry: u32, cell: vec2f) -> f32 {
    let interior = f32((entry >> 8u) & 255u) * (1.0 / 255.0);
    if ((entry >> 16u) == 65535u) { return interior; }
    // Neighbours share the same four-bit corner weights. Interpolate those
    // along the edge, then ease towards this slot's own fade in its interior.
    let values = (vec4u(entry) >> vec4u(16, 20, 24, 28)) & vec4u(15);
    let corners = vec4f(values) * (1.0 / 15.0);
    let row = mix(corners.xz, corners.yw, cell.x);
    let edge = min(cell, vec2f(1.0) - cell);
    return mix(mix(row.x, row.y, cell.y), interior, smoothstep(0.0, 0.16, min(edge.x, edge.y)));
}

// @if stable_sun
// Store scale in W. The same address function feeds lighting, diagnostics
// and the receiver histogram, including the coarse normal bias.
fn levelAddress(point:vec3f,n:vec3f,slope:f32)->vec4f {
    let header=g.pageTable[63];
    let bias=(0.50+slope*1.15)*g.pageParams.y;
    if header.w==1u {
        // Compare on the real receiver plane. Moving the sample along its
        // normal would translate narrow shadows sideways at low sun.
        let raw=(g.pageClip*vec4f(point,1)).xyz;
        let delta=point-g.eye.xyz;
        if dot(delta,delta)<784.0 && all(raw.xy>=vec2f(0)) && all(raw.xy<vec2f(12)) {
            return vec4f(raw,1);
        }
        let scale=bitcast<f32>(header.z);
        return vec4f((raw.xy+bitcast<vec2f>(header.xy))/scale,raw.z,scale);
    }
    let q=(g.pageClip*vec4f(point+n*(0.002+bias),1)).xyz;
    return vec4f(q,1);
}
fn levelIndex(q:vec4f)->u32 {
    let wide=g.pageTable[63].w==1u;
    let width=select(16u,select(12u,10u,q.w>1.0),wide);
    if any(q.xy<vec2f(0)) || any(q.xy>=vec2f(f32(width))) || abs(q.z)>0.985 {return 256u;}
    let cell=vec2u(q.xy);
    return select(0u,144u,q.w>1.0)+width*cell.y+cell.x;
}
// @end
fn pageShadow(point: vec3f, n: vec3f, fallback: f32) -> f32 {
    let params = g.pageParams;
    if (params.x <= 0.0) { return fallback; }
    let slope = 1.0 - saturate(dot(n, g.sun.xyz));
// @if stable_sun
    let address=levelAddress(point,n,slope);
    let index=levelIndex(address);
    if index>=256u {return fallback;}
    let entry=g.pageTable[index>>2u][index&3u];
    let pitch=address.w*params.y;
// @else
    let pitch=params.y;
    let normalBias = 0.002 + (0.50 + slope * 1.15) * params.y;
    let address = (g.pageClip * vec4f(point + n * normalBias, 1.0)).xyz;
    if (!insidePages(address)) { return fallback; }
    let entry = pageEntry(address.xy);
// @end
    if (entry == 0u) { return fallback; }

    let slot = (entry & 255u) - 1u;
    let cell = fract(address.xy);
    let center = vec2f(f32(slot & 7u), f32(slot >> 3u)) + vec2f(0.5);
    let atlas = (center + (cell - vec2f(0.5)) * params.x) * 0.125;
    let uv = vec2f(atlas.x, 1.0 - atlas.y);
    var depth = address.z * 0.5 + 0.5 - (0.002 + (0.21 + 0.60 * slope) * pitch) * params.w;
    var correction=vec2f(0);
    var radius=1.0;
// @if stable_sun
    if g.pageTable[63].w==1u {
        // Derive dz/du and dz/dv on the receiver plane in texel units.
        // The extra margin covers one bilinear footprint. WebGPU stores
        // the light-plane Y axis upside down.
        let gradient=(g.pageClip*vec4f(n,0)).xy*3.0/max(0.075,dot(n,g.sun.xyz));
        let footprint=abs(gradient.x)+abs(gradient.y);
        depth=address.z*0.5+0.5-(0.002+(0.21+1.02*footprint)*pitch)*params.w;
        correction=gradient*vec2f(1,-1)*pitch*params.w;
        radius=select(0.80,0.62,address.w>1.0);
    }
// @end

    // Four rotated bilinear depth comparisons. A four-pixel overlap keeps
    // every tap, including the hardware footprint, within the slot.
    let ax=vec2f(0.93,-0.39)*radius;
    let az=dot(ax,correction);
    let bz=dot(vec2f(ax.y,-ax.x),correction);
    let a=ax*params.z;
    let b = vec2f(a.y, -a.x);
    let visibility = 0.25 * (
        textureSampleCompareLevel(shadowAtlas, compareSampler, uv + a, depth + az) +
        textureSampleCompareLevel(shadowAtlas, compareSampler, uv - a, depth - az) +
        textureSampleCompareLevel(shadowAtlas, compareSampler, uv + b, depth + bz) +
        textureSampleCompareLevel(shadowAtlas, compareSampler, uv - b, depth - bz));
    return mix(fallback, visibility, pageWeight(entry, cell));
}

fn pageDebug(point: vec3f, shade: f32) -> vec3f {
    let fallback = vec3f(0.82, 0.31, 0.056);
    let value = 0.16 + shade * 0.84;
// @if stable_sun
    let address=levelAddress(point,vec3f(0),0.0);
    let index=levelIndex(address);
    if g.pageParams.x<=0.0 || index>=256u {return fallback*value;}
    let entry=g.pageTable[index>>2u][index&3u];
// @else
    let address = (g.pageClip * vec4f(point, 1.0)).xyz;
    if (g.pageParams.x <= 0.0 || !insidePages(address)) { return fallback * value; }
    let entry = pageEntry(address.xy);
// @end
    let cell = fract(address.xy);
    let edge = min(cell, vec2f(1.0) - cell);
    let grid = smoothstep(0.001, 0.009, min(edge.x, edge.y));
    let layer = f32((entry >> 8u) & 255u) / 255.0;
    let tint = mix(vec3f(0.026, 0.38, 0.55), vec3f(0.21, 0.89, 0.64),
                   fract(f32(entry & 255u) * 0.618));
    return mix(fallback, tint, layer) * mix(0.25, 1.0, grid) * value;
}
