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
