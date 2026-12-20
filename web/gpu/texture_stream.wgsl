// The page table and atlas are byte uploads. Their first row is v=0,
// independent of the framebuffer origin. A bilinear footprint stays in
// one slot because every 128-pixel tile has two texels of overlap.
@group(0) @binding(5) var tileTable: texture_2d<f32>;
@group(0) @binding(6) var tileAtlas: texture_2d_array<f32>;
@group(0) @binding(7) var tileSampler: sampler;

fn streamedColor(uv: vec2f, dx: vec2f, dy: vec2f) -> vec3f {
    let image = g.tiled.xy;
    let flags = u32(g.tiled.w);
    let footprint = max(length(dx * image), length(dy * image));
    let mip = u32(min(g.tiled.z, log2(max(footprint, 1.0))));
    let base = vec2u(image) / 128u;
    let grid = max(vec2u(1), base >> vec2u(mip));
    let repeatUV = (flags & 1u) != 0u;
    // Keep an exact clamped UV of 1 in the last tile. Take derivatives
    // before wrapping so a repeat seam does not choose the coarsest mip.
    let coord = clamp(select(uv, fract(uv), repeatUV), vec2f(0), vec2f(0.99999994));
    let index = vec2u(coord * vec2f(grid)) + vec2u(0, mip * base.y);
    let page = vec4u(textureLoad(tileTable, vec2i(index), 0) * 255.0 + 0.5);
    let slot = page.x + 256u * page.y;
    let size = textureDimensions(tileAtlas, 0);
    let packing = max(vec2u(1), size / 132u);
    let cell = vec2u(slot % packing.x, (slot / packing.x) % packing.y);
    let layer = slot / (packing.x * packing.y);

    // Every unresolved address names an available ancestor. Reusing the
    // requested local UV here would repeat that ancestor in each child.
    let resident = max(vec2u(1), base >> vec2u(page.z));
    let local = fract(coord * vec2f(resident));
    let at = (vec2f(cell * 132u) + 2.0 + 128.0 * local) / vec2f(size);
    let rgb = textureSampleLevel(tileAtlas, tileSampler, at, i32(layer), 0).rgb;
    if (flags & 2u) != 0u { return rgb; }
    // Linear sources need an sRGB transfer before the base-color attachment.
    let encoded = 1.055 * pow(rgb, vec3f(1.0 / 2.4)) - 0.055;
    return select(12.92 * rgb, encoded, rgb >= vec3f(0.0031308));
}
// @if material_tiles
// One page-table fetch determines all four channels. The four quadrants of
// each physical atlas layer contain base colour, tangent normal, ORM and glow.
fn streamedMaterial(id: u32, uv: vec2f, stx: vec2f, sty: vec2f, dx: vec3f, dy: vec3f,
        base: ptr<function,vec3f>, n: ptr<function,vec3f>, rough: ptr<function,f32>,
        metal: ptr<function,f32>, glow: ptr<function,f32>, ao: ptr<function,f32>) {
    let flags = u32(g.tiled.w);
    if id >= (flags >> 6u) { return; }
    let grid = (flags >> 2u) & 15u;
    let origin = vec2f(vec2u(id % grid,id / grid));
    let image = g.tiled.xy / f32(grid);
    let rho = max(length(stx * image),length(sty * image));
    let mip = u32(min(g.tiled.z,log2(max(rho,1.0))));
    let tiles = vec2u(g.tiled.xy) / 128u;
    let coord = (origin + clamp(uv,vec2f(0),vec2f(0.999999))) / f32(grid);
    let index = vec2u(coord * vec2f(tiles >> vec2u(mip))) + vec2u(0, mip * tiles.y);
    let page = vec4u(textureLoad(tileTable,vec2i(index),0)*255.0 + 0.5);
    let slot = page.x + 256u * page.y;
    let size = textureDimensions(tileAtlas,0) / 2u;
    let packing = size / 132u;
    let cell = vec2u(slot % packing.x,(slot / packing.x) % packing.y);
    let layer = i32(slot / (packing.x * packing.y));
    let resident = vec2f(tiles >> vec2u(page.z));
    // At material boundaries skip the BC3 block that straddles both sets.
    // Tile boundaries inside a set retain the full overlapping gutters.
    let inset = vec2f(2.5 * f32(grid)) / (128.0 * resident);
    let safeUV = (origin + clamp(uv,inset,vec2f(1)-inset)) / f32(grid);
    let local = fract(safeUV * resident);
    let at = (vec2f(cell * 132u) + 2.0 + 128.0*local) / (vec2f(size) * 2.0);
    let color = textureSampleLevel(tileAtlas,tileSampler,at,layer,0).rgb;
    let bump = textureSampleLevel(tileAtlas,tileSampler,at+vec2f(0.5,0),layer,0).ag*2.0-1.0;
    let mask = textureSampleLevel(tileAtlas,tileSampler,at+vec2f(0,0.5),layer,0);
    let emit = textureSampleLevel(tileAtlas,tileSampler,at+vec2f(0.5),layer,0);
    // Current G-buffer stores emissive radiance as a scalar × surface colour.
    *base = (*base) * mix(color,emit.rgb,emit.a);
    *glow += emit.a*8.0;
    *ao *= mask.r;
    *rough = max(0.025,mask.a);
    *metal = mask.b;
    let det = stx.x*sty.y - stx.y*sty.x;
    if abs(det)>1e-14 {
        let t = sign(det) * (dx*sty.y - dy*stx.y);
        let b = sign(det) * (dy*stx.x - dx*sty.x);
        let tangent = safeUnit(t - (*n)*dot(*n,t));
        let bitangent = cross(*n,tangent) * sign(dot(cross(*n,tangent),b));
        *n = safeUnit(tangent*bump.x + bitangent*bump.y + (*n)*sqrt(max(0.0,1.0-dot(bump,bump))));
    }
}
// @end
