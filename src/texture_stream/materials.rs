//! Synchronized BC3 base, tangent normal, ORM and emissive maps in the
//! original single-plane page footprint. Every mip has independent gutters.
use super::{checksum, copy_tile, reduce, Catalog, Colors, Options, PAGE_BYTES, TILE};
use crate::texture_stream::bc3::{encode_plane, PLANE_BYTES};

/// 8×8 material regions leave at least 16×16 texels per region in the root.
pub const MAX_MATERIALS: u32 = 64;

/// All maps are equally sized RGBA8 squares. Row zero corresponds to v=0.
pub struct Material<'a> {
    /// sRGB albedo.
    pub color: &'a [u8],
    /// Linear tangent-space XYZ mapped from [-1,1] to [0,255], positive Z.
    pub normal: &'a [u8],
    /// Linear ambient occlusion, roughness and metallic in RGB.
    pub mask: &'a [u8],
    /// sRGB emission colour and linear intensity in A.
    pub emissive: &'a [u8],
}

/// Cook one square, power-of-two grid of material sets. All four planes
/// share one range, CRC, eviction ticket, resident mip and GPU slot.
pub fn cook_materials(edge: u32, materials: &[Material<'_>]) -> Result<Vec<u8>, String> {
    if !(1..=MAX_MATERIALS as usize).contains(&materials.len()) {
        return Err("Expected 1..64 streamed materials".into());
    }
    if !edge.is_power_of_two() || !(TILE..=16384).contains(&edge) {
        return Err("Material edge must be a power of two from 128 to 16384".into());
    }
    let count = materials.len() as u32;
    let grid = 1 << count.next_power_of_two().ilog2().div_ceil(2);
    let width = edge * grid;
    let mut c = Catalog::layout(
        width,
        width,
        Options {
            repeat: false,
            srgb: true,
        },
    )?;
    c.materials = count;
    let pitch = 4 * edge as usize;
    for m in materials {
        if [m.color, m.normal, m.mask, m.emissive]
            .iter()
            .any(|map| map.len() != pitch * edge as usize)
        {
            return Err("Material maps must be equally sized RGBA8 images".into());
        }
    }
    let mut out = Vec::new();
    out.try_reserve_exact(c.file_len)
        .map_err(|_| "Cannot allocate SCTILE archive")?;
    out.resize(c.file_len, 0);
    let mut tile = vec![0; PAGE_BYTES];
    let colors = Colors::new();
    for plane in 0..4 {
        let mut src = vec![0; (width * width * 4) as usize];
        for (index, m) in materials.iter().enumerate() {
            let map = [m.color, m.normal, m.mask, m.emissive][plane];
            let x = (index % grid as usize) * pitch;
            let y = (index / grid as usize) * edge as usize;
            for (row, data) in map.chunks_exact(pitch).enumerate() {
                let start = (y + row) * width as usize * 4 + x;
                src[start..start + pitch].copy_from_slice(data);
            }
        }
        for mip in 0..=c.max_mip {
            let level = c.levels[mip as usize];
            let dims = [level.w * TILE; 2];
            for y in 0..level.h {
                for x in 0..level.w {
                    let page = level.first + y * level.w + x;
                    let dst = &mut out[c.range(page).unwrap()];
                    copy_tile(&src, dims, [x * TILE, y * TILE], false, &mut tile);
                    if plane == 1 {
                        // DXT5nm. Preserve X in the independent alpha palette
                        // and Y in green. Normalize after filtering the XYZs.
                        for p in tile.as_chunks_mut::<4>().0 {
                            let [x, y, z, _] = p.map(|n| n as f32 - 127.5);
                            let scale = 127.5 / (x * x + y * y + z * z).sqrt().max(1.);
                            let q = |a: f32| (a * scale + 128.) as u8;
                            *p = [q(y), q(y), q(y), q(x)];
                        }
                    } else if plane == 2 {
                        // Roughness needs a separate palette from metal and AO.
                        for p in tile.as_chunks_mut::<4>().0 {
                            *p = [p[0], 0, p[2], p[1]];
                        }
                    }
                    encode_plane(
                        &tile,
                        &mut dst[plane * PLANE_BYTES..(plane + 1) * PLANE_BYTES],
                    );
                }
            }
            if mip < c.max_mip {
                // All material edges align with even texel boundaries, down
                // to the coarsest level, so no reduction mixes neighbours.
                src = reduce(&src, dims, (plane == 0 || plane == 3).then_some(&colors));
            }
        }
    }
    c.checks = out[c.directory_bytes..]
        .as_chunks::<PAGE_BYTES>()
        .0
        .iter()
        .map(|page| checksum(page))
        .collect();
    c.write_directory(&mut out);
    Ok(out)
}
