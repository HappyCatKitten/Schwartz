//! Small BC3 codec for SCTILE v2. Each 4×4 block stores an independent
//! eight-entry alpha palette and four RGB565 colours, both little endian.
use super::{PAGE_BYTES, STRIDE};

/// Compressed bytes for one map of one tile, including gutters.
pub const PLANE_BYTES: usize = PAGE_BYTES / 4;
const PITCH: usize = STRIDE as usize;
type Pixel = [u8; 4];

fn alphas(a: u8, b: u8) -> [u8; 8] {
    let count = if a > b { 7 } else { 5 };
    let mut result = [a, b, 0, 0, 0, 0, 0, 255];
    for i in 1..count {
        result[i + 1] = (((count - i) * a as usize + i * b as usize) / count) as u8;
    }
    result
}

fn pack([r, g, b, _]: Pixel) -> u16 {
    let q = |v: u8, m: u16| (v as u16 * m + 127) / 255;
    q(r, 31) << 11 | q(g, 63) << 5 | q(b, 31)
}

fn colors(a: u16, b: u16) -> [[u8; 3]; 4] {
    let expand = |v: u16| {
        let (r, g, b) = ((v >> 11) as u8, ((v >> 5) & 63) as u8, (v & 31) as u8);
        [r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2]
    };
    let (a, b) = (expand(a), expand(b));
    let mix = |x: [u8; 3], y: [u8; 3]| {
        std::array::from_fn(|i| ((2 * x[i] as u16 + y[i] as u16) / 3) as u8)
    };
    [a, b, mix(a, b), mix(b, a)]
}

fn encode(pixels: [Pixel; 16], dst: &mut [u8; 16]) {
    let mut lo = [255; 4];
    let mut hi = [0; 4];
    let mut sum = [0i32; 3];
    for p in &pixels {
        for c in 0..4 {
            lo[c] = lo[c].min(p[c]);
            hi[c] = hi[c].max(p[c]);
        }
        for c in 0..3 {
            sum[c] += p[c] as i32;
        }
    }
    // Project on the covariance direction associated with the widest
    // colour channel. A red/cyan edge needs opposite endpoint directions.
    let axis = (0..3).max_by_key(|&i| hi[i] - lo[i]).unwrap();
    let mut dir = [0i32; 3];
    for p in &pixels {
        let delta = 16 * p[axis] as i32 - sum[axis];
        for i in 0..3 {
            dir[i] += delta * p[i] as i32;
        }
    }
    // Scale before projection so the dot product fits even on white blocks.
    let dir = dir.map(|n| n / 8);
    let dot = |p: &&Pixel| (0..3).map(|i| p[i] as i32 * dir[i]).sum::<i32>();
    let a = pack(*pixels.iter().max_by_key(dot).unwrap());
    let b = pack(*pixels.iter().min_by_key(dot).unwrap());
    let rgb = colors(a, b);
    let alpha = alphas(hi[3], lo[3]);
    let mut ac = hi[3] as u64 | (lo[3] as u64) << 8;
    let mut cc = 0u32;
    for (i, p) in pixels.iter().enumerate() {
        let ai = (0..8).min_by_key(|&j| p[3].abs_diff(alpha[j])).unwrap();
        let ci = (0..4)
            .min_by_key(|&j| {
                (0..3)
                    .map(|k| (rgb[j][k] as i32 - p[k] as i32).pow(2))
                    .sum::<i32>()
            })
            .unwrap();
        ac |= (ai as u64) << (16 + i * 3);
        cc |= (ci as u32) << (i * 2);
    }
    dst[..8].copy_from_slice(&ac.to_le_bytes());
    dst[8..10].copy_from_slice(&a.to_le_bytes());
    dst[10..12].copy_from_slice(&b.to_le_bytes());
    dst[12..].copy_from_slice(&cc.to_le_bytes());
}

fn origin(block: usize) -> usize {
    let stride = PITCH / 4;
    4 * ((block / stride) * PITCH + block % stride)
}

pub(super) fn encode_plane(src: &[u8], dst: &mut [u8]) {
    debug_assert_eq!((src.len(), dst.len()), (PAGE_BYTES, PLANE_BYTES));
    let pixels = src.as_chunks::<4>().0;
    for (i, block) in dst.as_chunks_mut::<16>().0.iter_mut().enumerate() {
        let start = origin(i);
        encode(
            std::array::from_fn(|p| pixels[start + p / 4 * PITCH + p % 4]),
            block,
        );
    }
}

/// Expand a single compressed plane into caller-owned RGBA8 storage for
/// hosts without BC texture support. No temporary full-image allocation.
pub fn decode_plane(src: &[u8], dst: &mut [u8]) -> Result<(), &'static str> {
    if src.len() != PLANE_BYTES || dst.len() != PAGE_BYTES {
        return Err("Invalid BC3 tile length");
    }
    let pixels = dst.as_chunks_mut::<4>().0;
    for (i, block) in src.as_chunks::<16>().0.iter().enumerate() {
        let start = origin(i);
        let alpha = alphas(block[0], block[1]);
        let rgb = colors(
            u16::from_le_bytes([block[8], block[9]]),
            u16::from_le_bytes([block[10], block[11]]),
        );
        let ac = u64::from_le_bytes(block[..8].try_into().unwrap()) >> 16;
        let cc = u32::from_le_bytes(block[12..].try_into().unwrap());
        for p in 0..16 {
            let [r, g, b] = rgb[((cc >> (2 * p)) & 3) as usize];
            pixels[start + p / 4 * PITCH + p % 4] =
                [r, g, b, alpha[((ac >> (3 * p)) & 7) as usize]];
        }
    }
    Ok(())
}
