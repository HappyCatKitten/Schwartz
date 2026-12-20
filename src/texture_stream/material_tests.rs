//! Exercise the real encoder, decoder, CRC and page table without a GPU.
use super::*;
use std::sync::OnceLock;

fn sample() -> &'static [u8] {
    static DATA: OnceLock<Vec<u8>> = OnceLock::new();
    DATA.get_or_init(|| {
        let color: Vec<_> = (0..256 * 256)
            .flat_map(|i| pattern(i % 256, i / 256))
            .collect();
        let normal = [128u8, 128, 255, 255].repeat(256 * 256);
        let mask = [240u8, 45, 103, 0].repeat(256 * 256);
        let glow = [255u8, 95, 0, 131].repeat(256 * 256);
        let plate = |color| Material {
            color,
            normal: &normal,
            mask: &mask,
            emissive: &glow,
        };
        cook_materials(256, &[plate(&color), plate(&mask), plate(&glow)]).unwrap()
    })
}

fn decode(data: &[u8], c: &Catalog, page: u32, channel: usize) -> Vec<u8> {
    let payload = &data[c.range(page).unwrap()];
    let mut dst = vec![0; PAGE_BYTES];
    decode_plane(
        &payload[channel * PLANE_BYTES..(channel + 1) * PLANE_BYTES],
        &mut dst,
    )
    .unwrap();
    dst
}

#[cfg(feature = "stream_budget")]
#[test]
fn rgba_fallback_prices_all_four_gpu_planes() {
    let c = Cache::new(Asset::from_bytes(sample().to_vec()).unwrap());
    assert_eq!(c.cpu_page_bytes(), PAGE_BYTES as u32);
    assert_eq!(c.range_bytes(), PAGE_BYTES as u32);
    assert_eq!(c.gpu_page_bytes(), 4 * PAGE_BYTES as u32);
    let old = Cache::new(Asset::from_bytes(make(128, 128, false)).unwrap());
    assert_eq!(old.gpu_page_bytes(), PAGE_BYTES as u32);
}

#[test]
fn grid_has_one_range_and_high_quality_scalar_channels() {
    let data = sample();
    let c = Catalog::parse(data).unwrap();
    assert_eq!(
        (c.materials, c.material_grid(), c.width, c.max_mip, c.pages),
        (3, 2, 512, 2, 21)
    );
    assert_eq!(PAGE_BYTES, 4 * PLANE_BYTES);
    assert_eq!(data.len(), HEADER_BYTES + 21 * (4 + PAGE_BYTES));
    let normal = texel(&decode(data, &c, 0, 1), 30, 30);
    assert!(normal[3].abs_diff(128) <= 2 && normal[1].abs_diff(128) <= 2);
    let mask = texel(&decode(data, &c, 0, 2), 30, 30);
    assert!(mask[0].abs_diff(240) <= 5 && mask[2].abs_diff(103) <= 5);
    assert_eq!(mask[3], 45);
    let glow = texel(&decode(data, &c, 0, 3), 30, 30);
    assert_eq!((glow[0], glow[2], glow[3]), (255, 0, 131));
    assert_ne!(
        texel(&decode(data, &c, 0, 0), 30, 30),
        texel(&decode(data, &c, 0, 0), 94, 30)
    );
    assert_eq!(Catalog::parse(&make(128, 128, false)).unwrap().materials, 0);
}

#[test]
fn bc3_decodes_a_known_palette_and_rejects_bad_lengths() {
    // Red and blue endpoints, four selectors in every row. The second
    // pixel uses the low alpha endpoint, pixel 3 uses interpolant 2.
    let bytes = [
        255, 0, 0x88, 0, 0, 0, 0, 0, 0, 248, 31, 0, 0xe4, 0xe4, 0xe4, 0xe4,
    ]
    .repeat(PLANE_BYTES / 16);
    let mut dst = vec![0; PAGE_BYTES];
    decode_plane(&bytes, &mut dst).unwrap();
    assert_eq!(texel(&dst, 0, 0), [255, 0, 0, 255]);
    assert_eq!(texel(&dst, 1, 0), [0, 0, 255, 0]);
    assert_eq!(texel(&dst, 2, 0), [170, 0, 85, 218]);
    assert_eq!(texel(&dst, 3, 0), [85, 0, 170, 255]);
    assert!(decode_plane(&bytes[1..], &mut dst).is_err());
    assert!(decode_plane(&bytes, &mut dst[1..]).is_err());
}

#[test]
fn every_bc3_gutter_and_decoded_neighbor_agrees_across_both_axes() {
    let data = sample();
    let c = Catalog::parse(data).unwrap();
    for mip in 0..c.max_mip {
        let [w, h] = c.tile_count(mip);
        for channel in 0..4 {
            for y in 0..h {
                for x in 0..w {
                    let tile = |x, y| decode(data, &c, c.page(mip, x, y).unwrap(), channel);
                    let a = tile(x, y);
                    if x + 1 < w {
                        let b = tile(x + 1, y);
                        for j in 0..STRIDE {
                            for i in 0..2 * GUTTER {
                                assert_eq!(texel(&a, TILE + i, j), texel(&b, i, j));
                            }
                        }
                    }
                    if y + 1 < h {
                        let b = tile(x, y + 1);
                        for i in 0..STRIDE {
                            for j in 0..2 * GUTTER {
                                assert_eq!(texel(&a, i, TILE + j), texel(&b, i, j));
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn corruption_of_any_one_map_preserves_the_whole_overview() {
    let data = sample();
    let c = Catalog::parse(data).unwrap();
    let demand = point(0, 0.68, 0.12);
    for channel in 0..4 {
        let mut cache = Cache::new(
            Asset::external(&data[..c.directory_bytes], &data[c.range(0).unwrap()]).unwrap(),
        );
        cache.update(&[demand]);
        assert_eq!(cache.take_uploads().len(), 1);
        let old = cache.page_table().to_vec();
        let request = cache.take_requests().pop().unwrap();
        assert_eq!(request.length, PAGE_BYTES as u32);
        let mut damaged = data[c.range(request.page).unwrap()].to_vec();
        damaged[channel * PLANE_BYTES + 9] ^= 1;
        assert!(cache.finish_request(request, &damaged).is_err());
        cache.update(&[demand]);
        assert_eq!(cache.page_table(), old);
        assert!(cache.take_uploads().is_empty());
        assert_eq!(cache.stats().resident, 1);
        assert_eq!(cache.stats().total_faults, 1);
        assert_eq!(cache.lookup(0, 2, 0).unwrap().page, 0);
    }
}

#[test]
fn malformed_grid_and_mismatched_map_sizes_are_rejected() {
    let mut header = sample()[..HEADER_BYTES].to_vec();
    for (offset, bad) in [(52, 0u32), (52, 65), (52, 17), (56, 1), (28, 3)] {
        let saved = header.clone();
        header[offset..offset + 4].copy_from_slice(&bad.to_le_bytes());
        assert!(Catalog::prefix_len(&header).is_err());
        header = saved;
    }
    header[7] = 1;
    assert!(Catalog::prefix_len(&header).is_err());
    let bytes = vec![0; 128 * 128 * 4];
    let bad = Material {
        color: &bytes,
        normal: &bytes[..3],
        mask: &bytes,
        emissive: &bytes,
    };
    assert!(cook_materials(128, &[bad]).is_err());
    assert!(cook_materials(128, &[]).is_err());
}

#[test]
fn zoom_under_eviction_pressure_always_resolves_complete_materials() {
    let data = sample();
    let mut c = Cache::with_budget(
        Asset::from_bytes(data.to_vec()).unwrap(),
        Budget {
            slots: 4,
            uploads: 1,
            ..Default::default()
        },
    )
    .unwrap();
    let mut fallbacks = 0;
    for frame in 0..96 {
        let u = (frame % 32) as f32 / 32.;
        let id = (frame / 32) as u32;
        let x = (u + (id % 2) as f32) * 0.5;
        let y = (u + (id / 2) as f32) * 0.5;
        let demands = [
            point((frame % 3) as u32, x, y),
            point(0, x, y),
            point(0, 1. - x, 1. - y),
        ];
        c.update(&demands);
        check_table(&c, data);
        let address = c.lookup(0, (x * 4.) as u32, (y * 4.) as u32).unwrap();
        let resident = c.tile(address.slot).unwrap();
        assert_eq!(resident.len(), 4 * PLANE_BYTES);
        assert_eq!(resident, &data[c.catalog().range(address.page).unwrap()]);
        assert!(c.stats().resident <= 4);
        fallbacks += c.stats().fallbacks;
    }
    assert!(fallbacks > 0 && c.stats().total_evictions > 0);
}
