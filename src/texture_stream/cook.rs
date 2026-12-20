//! Filter complete levels before slicing them into pages. Gutters copy
//! neighbours from the same level, so bilinear samples agree across seams.
use super::{archive::checksum, Catalog, Options, GUTTER, PAGE_BYTES, STRIDE, TILE};
use std::borrow::Cow;
#[cfg(feature = "material_tiles")]
#[path = "materials.rs"]
pub(super) mod materials;

pub fn cook(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    cook_with(width, height, rgba, Options::default())
}

/// The source is tightly packed RGBA8. Row zero corresponds to v = 0.
/// Non-square images stop shrinking each axis independently at 128 texels.
pub fn cook_with(
    width: u32,
    height: u32,
    rgba: &[u8],
    options: Options,
) -> Result<Vec<u8>, String> {
    let mut c = Catalog::layout(width, height, options)?;
    if rgba.len() != (width * height * 4) as usize {
        return Err("Invalid RGBA8 source length".into());
    }
    let mut out = Vec::new();
    out.try_reserve_exact(c.file_len)
        .map_err(|_| "Cannot allocate SCTILE archive")?;
    out.resize(c.file_len, 0);
    c.checks.resize(c.pages as usize, 0);
    let mut src = Cow::Borrowed(rgba);
    let colors = (options.srgb && c.max_mip != 0).then(Colors::new);
    for mip in 0..=c.max_mip {
        let level = c.levels[mip as usize];
        let dims = [level.w * TILE, level.h * TILE];
        for y in 0..level.h {
            for x in 0..level.w {
                let page = level.first + y * level.w + x;
                let dst = &mut out[c.range(page).unwrap()];
                copy_tile(&src, dims, [x * TILE, y * TILE], options.repeat, dst);
                c.checks[page as usize] = checksum(dst);
            }
        }
        if mip < c.max_mip {
            src = Cow::Owned(reduce(&src, dims, colors.as_ref()));
        }
    }
    c.write_directory(&mut out);
    Ok(out)
}

fn copy_tile(src: &[u8], [w, h]: [u32; 2], [x, y]: [u32; 2], repeat: bool, dst: &mut [u8]) {
    const PITCH: usize = STRIDE as usize * 4;
    const BORDER: usize = GUTTER as usize * 4;
    const RIGHT: usize = PITCH - BORDER;
    debug_assert_eq!(dst.len(), PAGE_BYTES);
    let coord = |start: u32, i: u32, axis: u32| -> usize {
        if repeat {
            ((start + i).wrapping_sub(GUTTER) & (axis - 1)) as usize
        } else {
            (start + i).saturating_sub(GUTTER).min(axis - 1) as usize
        }
    };
    for (j, row) in dst.as_chunks_mut::<PITCH>().0.iter_mut().enumerate() {
        let iy = coord(y, j as u32, h);
        let source = &src[iy * w as usize * 4..];
        let start = x as usize * 4;
        if x > 0 && x + TILE < w {
            row.copy_from_slice(&source[start - BORDER..start + RIGHT]);
        } else {
            row[BORDER..RIGHT].copy_from_slice(&source[start..start + TILE as usize * 4]);
            for i in [0, 1, STRIDE - 2, STRIDE - 1] {
                let offset = coord(x, i, w) * 4;
                let col = i as usize * 4;
                row[col..col + 4].copy_from_slice(&source[offset..offset + 4]);
            }
        }
    }
}

// Quantize to 16-bit linear for filtering. Precompute the 255 sRGB
// half-code thresholds once so inner loops use only integer lookups.
struct Colors {
    linear: [u32; 256],
    encoded: Vec<u8>,
}
impl Colors {
    fn new() -> Self {
        let linear = |x: f64| {
            let t = x / 255.;
            let l = if t <= 0.04045 {
                t / 12.92
            } else {
                ((t + 0.055) / 1.055).powf(2.4)
            };
            (l * 65535.).round() as u32
        };
        let mut encoded = vec![0; 65536];
        let mut lo = 0;
        for i in 0..=255 {
            let hi = if i == 255 {
                65536
            } else {
                linear(f64::from(i) + 0.5) as usize
            };
            encoded[lo..hi].fill(i);
            lo = hi;
        }
        Self {
            linear: std::array::from_fn(|i| linear(i as f64)),
            encoded,
        }
    }
}
fn reduce(src: &[u8], [w, h]: [u32; 2], colors: Option<&Colors>) -> Vec<u8> {
    let ow = (w / 2).max(TILE);
    let oh = (h / 2).max(TILE);
    let sx = (w / ow) as usize;
    let sy = (h / oh) as usize;
    let src = src.as_chunks::<4>().0;
    let mut next = vec![0; (ow * oh * 4) as usize];
    for (y, row) in next
        .as_chunks_mut::<4>()
        .0
        .chunks_exact_mut(ow as usize)
        .enumerate()
    {
        let a = &src[y * sy * w as usize..];
        let b = &a[(sy - 1) * w as usize..];
        for (x, pixel) in row.iter_mut().enumerate() {
            let l = x * sx;
            let r = l + sx - 1;
            let (a, b, c, d) = (a[l], a[r], b[l], b[r]);
            let avg = |i: usize| {
                ((u32::from(a[i]) + u32::from(b[i]) + u32::from(c[i]) + u32::from(d[i]) + 2) / 4)
                    as u8
            };
            if let Some(colors) = colors {
                let f = |v: u8| colors.linear[v as usize];
                for i in 0..3 {
                    let sum = f(a[i]) + f(b[i]) + f(c[i]) + f(d[i]);
                    pixel[i] = colors.encoded[((sum + 2) / 4) as usize];
                }
                pixel[3] = avg(3);
            } else {
                *pixel = std::array::from_fn(avg);
            }
        }
    }
    next
}
