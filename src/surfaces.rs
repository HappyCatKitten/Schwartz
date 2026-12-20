//! Offline-authored UV materials, box decals and per-instance lighting.
//! The table uses RGBA32F texels addressed by integer coordinates. The
//! geometry stays instanced even if two actors have different lightmaps
//! and a different set of decals.
const ROW: usize = 256;
const MAX_ACTOR: usize = 60_000;
pub const FIRST_STYLE: u32 = 32;

fn count(x: f32, max: usize) -> Option<usize> {
    (x >= 0. && x <= max as f32 && x.fract() == 0.).then_some(x as usize)
}

/// Assemble a bounded, row-aligned GPU table from the compact host stream.
/// See docs/surfaces.md for the float layout and layer conventions.
pub fn table(stream: &[f32]) -> Option<Vec<f32>> {
    if stream.len() < 8 || !stream.iter().all(|v| v.is_finite() && v.abs() <= 1e7) {
        return None;
    }
    let materials = count(stream[0], 1024)?;
    let instances = count(stream[1], MAX_ACTOR)?;
    let decals = count(stream[2], 4096)?;
    let layers = count(stream[3], 256)?;
    let images = count(stream[4], 256)?;
    let maps = count(stream[5], 256)?;
    let last = count(stream[6], MAX_ACTOR)?;
    if materials == 0 || last < instances {
        return None;
    }
    let index = 1 + materials * 3;
    let first = index + (last + 1) * 2;
    let mut dst = vec![0.; first * 4];
    dst[0..4].copy_from_slice(&[materials as f32, index as f32, last as f32, stream[7]]);
    let (records, mut tail) = stream[8..].split_at_checked(12 * materials)?;
    for (m, v) in dst[4..4 * index]
        .as_chunks_mut::<12>()
        .0
        .iter_mut()
        .zip(records.as_chunks::<12>().0)
    {
        // A negative layer selects a constant material.
        count(v[3] + 1., layers)?;
        // The top three bits describe leaves, petals and the packing
        // of transmission data. Keep older packs bit-for-bit unchanged.
        count(v[8], 1023)?;
        m.copy_from_slice(v);
    }
    for _ in 0..decals {
        let (decal, next) = tail.split_at_checked(24)?;
        count(decal[15], images.checked_sub(1)?)?;
        dst.extend_from_slice(decal);
        tail = next;
    }
    let mut seen = vec![false; last + 1];
    for _ in 0..instances {
        let (v, next) = tail.split_at_checked(8)?;
        let id = count(v[0], last)?;
        if id == 0 || std::mem::replace(&mut seen[id], true) {
            return None;
        }
        let offset = 4 * (index + 2 * id);
        let len = count(v[6], 64)?;
        let layer = count(v[5] + 1., maps)?;
        let local = count(v[7], 1)?;
        if local == 1 && (layer == 0 || layer >= maps) {
            return None;
        }
        let start = (dst.len() / 4) as f32;
        dst[offset..offset + 4].copy_from_slice(&v[1..5]);
        dst[offset + 4..offset + 8].copy_from_slice(&[start, len as f32, v[5], 1. + v[7]]);
        let (refs, rest) = next.split_at_checked(len)?;
        for chunk in refs.chunks(4) {
            let mut ids = [0.; 4];
            for (p, value) in ids.iter_mut().zip(chunk) {
                let d = count(*value, decals.checked_sub(1)?)?;
                *p = (first + d * 6) as f32;
            }
            dst.extend_from_slice(&ids);
        }
        tail = rest;
    }
    #[cfg(feature = "material_layers")]
    if !tail.is_empty() {
        // Actor zero is reserved. Its unused rect points to optional three-
        // texel records after all decal references. Legacy tables are identical.
        if tail.len() != 12 * materials {
            return None;
        }
        for row in tail.as_chunks::<12>().0 {
            let [coat, width, stretch, direction, detail, sx, sy, strength, mix, gain, height, wet] =
                *row;
            if detail != -1. {
                count(detail, layers.checked_sub(1)?)?;
            }
            if [coat, width, mix, gain, height, wet]
                .iter()
                .any(|v| !(0.0..=1.0).contains(v))
                || stretch.abs() > 1.
                || direction.abs() > 1024.
                || !(0.001..=4096.).contains(&sx)
                || !(0.001..=4096.).contains(&sy)
                || !(0.0..=8.).contains(&strength)
                || (mix > 0. && detail < 0.)
            {
                return None;
            }
        }
        dst[index * 4] = (dst.len() / 4) as f32;
        dst.extend_from_slice(tail);
        tail = &[];
    }
    if !tail.is_empty() || dst.len() > ROW * 4096 * 4 {
        return None;
    }
    dst.resize(dst.len().next_multiple_of(ROW * 4), 0.);
    Some(dst)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn packet() -> Vec<f32> {
        let mut p = vec![1., 1., 1., 1., 1., 1., 7., 0.];
        p.extend_from_slice(&[1., 1., 1., 0., 1., 0.3, 0., 2., 0., 0., 1., 1.]);
        p.extend([0.; 24]);
        p.extend_from_slice(&[7., 0.25, 0.5, 0.125, 0.25, 0., 1., 0., 0.]);
        p
    }
    #[test]
    fn stable_records() {
        let base = packet();
        let data = table(&base).unwrap();
        assert_eq!(data.len(), ROW * 4);
        assert_eq!(&data[72..80], &[0.25, 0.5, 0.125, 0.25, 26., 1., 0., 1.]);
        assert_eq!(data[104], 20.);
        for n in 0..base.len() {
            assert!(table(&base[..n]).is_none());
        }
    }
    #[cfg(feature = "material_layers")]
    #[test]
    fn optical_rows_preserve_decal_offsets_and_validate_ranges() {
        let row = [0.8, 0.16, -0.5, 0.5, 0., 4., 8., 1., 0.9, 0.7, 0.5, 0.2];
        let mut data = packet();
        let start = data.len();
        data.extend(row);
        let table_data = table(&data).unwrap();
        assert_eq!(table_data[104], 20.);
        assert_eq!(table_data[16], 27.);
        assert_eq!(&table_data[108..120], &row);
        for n in 1..12 {
            assert!(table(&data[..start + n]).is_none());
        }
        for (i, bad) in [
            (0, 1.1),
            (1, -0.2),
            (2, -1.1),
            (3, f32::NAN),
            (4, 1.),
            (4, -1.),
            (4, -0.5),
            (5, 0.),
            (6, -1.),
            (7, 10.),
            (8, -0.2),
            (9, 3.),
            (10, -1.),
            (11, 1.2),
        ] {
            let mut malformed = data.clone();
            malformed[start + i] = bad;
            assert!(table(&malformed).is_none());
        }
        data.push(0.);
        assert!(table(&data).is_none());
    }
    #[test]
    fn malformed_records() {
        for (i, bad) in [
            (0, 0.),
            (6, 6.),
            (11, 1.),
            (14, f32::NAN),
            (16, 1024.),
            (16, 128.5),
            (35, 1.),
            (44, -1.),
            (49, 0.5),
            (50, 65.),
            (51, 1.),
            (52, 1.),
        ] {
            let mut data = packet();
            data[i] = bad;
            assert!(table(&data).is_none());
        }
        let mut data = packet();
        data[1] = 2.;
        data.extend_from_within(44..);
        assert!(table(&data).is_none());
    }
}
