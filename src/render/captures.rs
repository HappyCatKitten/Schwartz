//! Static, box-projected reflection maps. The packed atlas is uploaded once,
//! leaving only the projection data in the engine's frame state.
use crate::{engine::Engine, gpu, scene::PARTITION_LIMIT};

const SLOT: u32 = 44;
const MAX_MAPS: usize = 8;
const HEADER: usize = 16;
const RECORD: usize = 32;
/// Largest SCRE v1 input, including its header and all eight box records.
pub const MAX_BYTES: usize = HEADER + MAX_MAPS * (RECORD + 6 * 2 * 260 * 260 * 4);

/// Keep the two arrays contiguous and separate, as in shaders/frame.glsl.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
#[repr(C)]
pub struct Uniforms {
    info: [f32; 4],
    boxes: [[f32; 4]; MAX_MAPS],
    extents: [[f32; 4]; MAX_MAPS],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stats {
    pub count: u32,
    pub edge: u32,
    pub gain: f32,
    pub width: u32,
    pub height: u32,
    /// Actual RGBA8 allocation, including the 1×1 fallback when disabled.
    pub allocated_bytes: u32,
}

impl Uniforms {
    pub(crate) fn empty() -> Self {
        // Active GLSL samplers need complete textures even with zero captures.
        gpu::upload_rgba8(SLOT, 1, 1, &[0; 4]);
        Self::default()
    }

    fn stats(&self) -> Stats {
        let count = self.info[0] as u32;
        let edge = self.info[1] as u32;
        let (width, height) = if count == 0 {
            (1, 1)
        } else {
            (6 * (edge + 4), 2 * (edge + 4) * count)
        };
        Stats {
            count,
            edge,
            gain: self.info[2],
            width,
            height,
            allocated_bytes: width * height * 4,
        }
    }
}

// All byte counts are bounded before multiplication. Decode unaligned input
// explicitly so a file slice or an offset JS typed array works on every host.
fn decode(bytes: &[u8], gain: f32, limit: u32) -> Result<(Uniforms, &[u8]), &'static str> {
    if bytes.len() < HEADER || bytes[..4] != *b"SCRE" {
        return Err("Missing SCRE reflection atlas header");
    }
    let word = |at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    if word(4) != 1 {
        return Err("Unsupported SCRE version");
    }
    let (count, edge) = (word(8) as usize, word(12));
    if !(1..=MAX_MAPS).contains(&count) || !matches!(edge, 128 | 192 | 256) {
        return Err("Invalid SCRE capture count or face size");
    }
    if !(0.0..=16.0).contains(&gain) {
        return Err("Reflection gain must be from 0 to 16");
    }
    let mut uniforms = Uniforms {
        info: [count as f32, edge as f32, gain, 0.],
        ..Uniforms::default()
    };
    let atlas = uniforms.stats();
    let offset = HEADER + count * RECORD;
    if bytes.len() != offset + atlas.allocated_bytes as usize {
        return Err("Incorrect SCRE payload length");
    }
    if atlas.width.max(atlas.height) > limit {
        return Err("Reflection atlas exceeds the device texture limit");
    }
    for i in 0..count {
        let field = |n: usize| f32::from_bits(word(HEADER + i * RECORD + n * 4));
        let center = [field(0), field(1), field(2), field(3)];
        let extent = [field(4), field(5), field(6), field(7)];
        let dimension = |x: f32| (f32::MIN_POSITIVE..=PARTITION_LIMIT).contains(&x);
        if !center[..3].iter().all(|n| n.abs() <= PARTITION_LIMIT)
            || !dimension(center[3])
            || !extent[..3].iter().copied().all(dimension)
            || !(0.0..=1.0).contains(&extent[3])
        {
            return Err("Invalid SCRE center, radius, box extents or fade");
        }
        uniforms.boxes[i] = center;
        uniforms.extents[i] = extent;
    }
    Ok((uniforms, &bytes[offset..]))
}

impl Engine {
    /// Replace the scene's reflection atlas from a complete SCRE v1 file.
    /// `None` disables the maps. A rejected file leaves the previous atlas
    /// and temporal history untouched. The input may be freed on return.
    pub fn set_reflection_maps(
        &mut self,
        data: Option<&[u8]>,
        gain: f32,
    ) -> Result<(), &'static str> {
        let Some(bytes) = data else {
            self.clear_reflection_maps();
            return Ok(());
        };
        let (uniforms, texels) = decode(bytes, gain, gpu::max_texture_size())?;
        let atlas = uniforms.stats();
        gpu::upload_rgba8(SLOT, atlas.width, atlas.height, texels);
        self.renderer.captures = uniforms;
        self.renderer.reset = true;
        Ok(())
    }

    pub(crate) fn clear_reflection_maps(&mut self) {
        if self.renderer.captures.info[0] > 0. {
            self.renderer.captures = Uniforms::empty();
            self.renderer.reset = true;
        }
    }

    pub fn reflection_map_stats(&self) -> Stats {
        self.renderer.captures.stats()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    fn file(count: u32, edge: u32) -> Vec<u8> {
        let mut bytes = b"SCRE".to_vec();
        for value in [1, count, edge] {
            bytes.extend(value.to_le_bytes());
        }
        for index in 0..count {
            for value in [index as f32, -2., 3., 12., 5., 6., 7., 0.3] {
                bytes.extend(value.to_le_bytes());
            }
        }
        bytes.resize(bytes.len() + (48 * (edge + 4).pow(2) * count) as usize, 127);
        bytes
    }

    #[test]
    fn interleaved_boxes_become_two_std140_arrays() {
        assert_eq!(size_of::<Uniforms>(), 272);
        assert_eq!(offset_of!(Uniforms, boxes), 16);
        assert_eq!(offset_of!(Uniforms, extents), 144);
        assert_eq!(offset_of!(gpu::Frame, captures) % 16, 0);
        let mut unaligned = vec![0];
        unaligned.extend(file(2, 192));
        let (u, data) = decode(&unaligned[1..], 0.5, 2048).unwrap();
        assert_eq!(u.info, [2., 192., 0.5, 0.]);
        assert_eq!(u.boxes[1], [1., -2., 3., 12.]);
        assert_eq!(u.extents[1], [5., 6., 7., 0.3]);
        assert_eq!(u.boxes[2], [0.; 4]);
        assert_eq!((u.stats().width, u.stats().height), (1176, 784));
        assert_eq!(data.len(), 1176 * 784 * 4);
        assert_eq!(data[0], 127);
    }

    #[test]
    fn reject_invalid_headers_records_and_dimensions() {
        let mut bytes = file(1, 128);
        let bad = |b: &[u8]| assert!(decode(b, 1., 2048).is_err());
        for length in [0, 3, 15, 16, 47, bytes.len() - 1] {
            bad(&bytes[..length]);
        }
        bytes.push(0);
        bad(&bytes);
        bytes.pop();
        for gain in [f32::NAN, -1., 17.] {
            assert!(decode(&bytes, gain, 2048).is_err());
        }
        assert!(decode(&bytes, 1., 791).is_err());
        assert!(decode(&bytes, 1., 792).is_ok());
        for (offset, value) in [
            (0, 0u32),
            (4, 2),
            (8, 0),
            (8, 9),
            (12, u32::MAX),
            (16, f32::NAN.to_bits()),
            (20, f32::INFINITY.to_bits()),
            (24, (PARTITION_LIMIT * 2.).to_bits()),
            (28, 0),
            (32, (-1f32).to_bits()),
            (36, 0),
            (40, f32::NAN.to_bits()),
            (44, (-0.1f32).to_bits()),
            (44, 1.1f32.to_bits()),
        ] {
            let old = bytes[offset..offset + 4].to_vec();
            bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            bad(&bytes);
            bytes[offset..offset + 4].copy_from_slice(&old);
        }
    }

    #[test]
    fn maximum_atlas_respects_device_height() {
        let bytes = file(8, 256);
        assert_eq!(bytes.len(), MAX_BYTES);
        assert!(decode(&bytes, 1., 4096).is_err());
        let (u, _) = decode(&bytes, 1., 8192).unwrap();
        assert_eq!(u.stats().allocated_bytes, 1560 * 4160 * 4);
    }

    #[cfg(not(feature = "desktop"))]
    #[test]
    fn replacement_is_atomic_and_scene_local() {
        use crate::scene::Scene;
        let mut e = Engine::new(Scene::blank(crate::terrain::STAGE, 0));
        let blank = e.reflection_map_stats();
        assert_eq!(blank.allocated_bytes, 4);
        let data = file(1, 128);
        e.renderer.reset = false;
        e.set_reflection_maps(Some(&data), 1.).unwrap();
        let active = e.reflection_map_stats();
        assert!(e.renderer.reset);
        assert_eq!(active.count, 1);
        e.renderer.reset = false;
        assert!(e.set_reflection_maps(Some(&data[1..]), 0.5).is_err());
        assert!(!e.renderer.reset);
        e.rewind_effects();
        assert_eq!(e.reflection_map_stats(), active);
        e.set_reflection_maps(None, 1.).unwrap();
        assert_eq!(e.reflection_map_stats(), blank);
        e.set_reflection_maps(Some(&data), 1.).unwrap();
        e.load(Scene::blank(crate::terrain::STAGE, 1));
        assert_eq!(e.reflection_map_stats(), blank);
    }
}
