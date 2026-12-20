use super::*;

fn pattern(x: u32, y: u32) -> [u8; 4] {
    [
        (x % 251) as u8,
        (y % 239) as u8,
        ((3 * x + 7 * y) % 253) as u8,
        ((x + 9 * y) % 255) as u8,
    ]
}
fn make(w: u32, h: u32, repeat: bool) -> Vec<u8> {
    let source: Vec<u8> = (0..w * h).flat_map(|i| pattern(i % w, i / w)).collect();
    cook_with(
        w,
        h,
        &source,
        Options {
            repeat,
            srgb: false,
        },
    )
    .unwrap()
}

fn texel(data: &[u8], x: u32, y: u32) -> [u8; 4] {
    let i = ((y * STRIDE + x) * 4) as usize;
    data[i..i + 4].try_into().unwrap()
}

fn point(mip: u32, x: f32, y: f32) -> Demand {
    Demand {
        min: [x, y],
        max: [x, y],
        mip,
    }
}
fn full() -> Demand {
    Demand {
        min: [0., 0.],
        max: [1., 1.],
        mip: 0,
    }
}
fn external(bytes: &[u8]) -> Asset {
    let n = Catalog::prefix_len(bytes).unwrap();
    Asset::external(&bytes[..n], &bytes[n..n + PAGE_BYTES]).unwrap()
}
fn reply(bytes: &[u8], r: Request) -> &[u8] {
    &bytes[r.offset as usize..(r.offset + r.length) as usize]
}

#[test]
fn gutters_include_diagonal_neighbours_and_filtered_edges() {
    for repeat in [false, true] {
        let data = make(256, 256, repeat);
        let c = Catalog::parse(&data).unwrap();
        assert_eq!(c.directory_bytes, HEADER_BYTES + 5 * 4);
        assert_eq!(c.file_len, data.len());
        assert_eq!(c.pages, 5);
        assert_eq!(c.coordinates(0), Some([1, 0, 0]));
        for page in 0..5 {
            let [mip, tx, ty] = c.coordinates(page).unwrap();
            assert_eq!(c.page(mip, tx, ty), Some(page));
            let payload = &data[c.range(page).unwrap()];
            c.validate(page, payload).unwrap();
            let axis = |v: u32| {
                let v = v as i32 - GUTTER as i32;
                let n = 256 >> mip;
                (if repeat {
                    v.rem_euclid(n)
                } else {
                    v.clamp(0, n - 1)
                }) as u32
            };
            for i in 0..STRIDE {
                for j in 0..STRIDE {
                    let x = axis(tx * TILE + i);
                    let y = axis(ty * TILE + j);
                    let expected = if mip == 0 {
                        pattern(x, y)
                    } else {
                        let p = [
                            pattern(2 * x, 2 * y),
                            pattern(2 * x + 1, 2 * y),
                            pattern(2 * x, 2 * y + 1),
                            pattern(2 * x + 1, 2 * y + 1),
                        ];
                        std::array::from_fn(|channel| {
                            ((2 + p.iter().map(|a| u32::from(a[channel])).sum::<u32>()) / 4) as u8
                        })
                    };
                    assert_eq!(
                        texel(payload, i, j),
                        expected,
                        "page {page}, texel ({i},{j})"
                    );
                }
            }
        }
    }
}

#[test]
fn srgb_filter_is_linear_light_without_gamma_on_alpha() {
    let mut image = vec![];
    for y in 0..128 {
        for x in 0..256 {
            let p = if x % 2 == 0 { 0 } else { 255 };
            image.extend_from_slice(&[p, y, 125, p]);
        }
    }
    for (srgb, expected) in [(true, 188), (false, 128)] {
        let data = cook_with(256, 128, &image, Options { srgb, repeat: true }).unwrap();
        let c = Catalog::parse(&data).unwrap();
        let root = &data[c.range(0).unwrap()];
        for y in 0..128 {
            assert_eq!(texel(root, 6, GUTTER + y), [expected, y as u8, 125, 128]);
        }
    }
}

#[test]
fn corrupt_or_oversized_headers_and_invalid_roots_are_not_mounted() {
    assert!(cook(0, 128, &[]).is_err());
    assert!(cook(192, 256, &[]).is_err());
    assert!(cook(32768, 32768, &[]).is_err());
    assert!(cook(256, 256, &[3; 4]).is_err());
    let data = make(256, 128, true);
    let prefix = Catalog::prefix_len(&data[..64]).unwrap();
    assert!(Catalog::parse(&data[..prefix]).is_ok());
    for end in 0..prefix {
        assert!(Catalog::parse(&data[..end]).is_err());
    }
    for i in 0..prefix {
        let mut corrupt = data[..prefix].to_vec();
        corrupt[i] ^= 0x40;
        assert!(
            Catalog::parse(&corrupt).is_err(),
            "accepted corrupted prefix byte {i}"
        );
    }
    let mut corrupt = data.clone();
    corrupt[prefix + 647] ^= 0x10;
    assert!(Asset::from_bytes(corrupt).is_err());
    assert!(Asset::from_bytes(data[..prefix].to_vec()).is_err());
    assert!(Asset::external(&data, &data[prefix..prefix + PAGE_BYTES]).is_err());
    assert!(Asset::external(&data[..prefix], &data[prefix..prefix + 13]).is_err());
    assert!(Asset::from_bytes(data[..data.len() - 1].to_vec()).is_err());
}

#[test]
fn root_only_is_immediately_usable_and_replayable() {
    static DATA: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    let data = DATA.get_or_init(|| make(128, 128, true));
    let mut c = Cache::new(Asset::embedded(data).unwrap());
    assert_eq!(c.table_size(), [1, 1]);
    assert_eq!(c.page_table(), &[0, 0, 0, 255]);
    assert_eq!(c.stats().total_read, data.len() as u64);
    assert_eq!(texel(c.tile(0).unwrap(), 5, 6), pattern(3, 4));
    assert_eq!(c.take_uploads().len(), 1);
    assert!(c.take_uploads().is_empty());
    assert!(c.update(&[full()]));
    assert!(!c.update(&[point(200, 1., 1.)]));
    assert_eq!(c.stats().total_requests, 0);
    c.replay();
    assert!(c.update(&[]));
    assert_eq!(c.take_uploads()[0].slot, 0);
    assert_eq!(c.lookup(4, 0, 0), None);
    assert_eq!(c.lookup(0, 1, 0), None);
    assert_eq!(c.tile(1), None);
}

#[test]
fn demand_wraps_and_clamps_at_half_open_edges() {
    for repeat in [false, true] {
        let data = make(512, 256, repeat);
        let mut c = Cache::new(external(&data));
        let d = Demand {
            min: [-0.125, -0.25],
            max: [0.25, 0.5],
            mip: 0,
        };
        c.update(&[
            d,
            d,
            point(0, -0.01, 0.1),
            point(1, f32::INFINITY, 0.),
            point(0, 0., f32::NAN),
        ]);
        assert_eq!(c.stats().demanded, if repeat { 4 } else { 1 });
        let mut found: Vec<_> = c
            .take_requests()
            .into_iter()
            .map(|r| c.catalog().coordinates(r.page).unwrap())
            .collect();
        found.sort();
        assert_eq!(
            found,
            if repeat {
                vec![[0, 0, 0], [0, 0, 1], [0, 3, 0], [0, 3, 1]]
            } else {
                vec![[0, 0, 0]]
            }
        );
        c.update(&[]);
        c.update(&[point(0, 1., 1.)]);
        let req = c.take_requests()[0];
        assert_eq!(
            c.catalog().coordinates(req.page),
            Some(if repeat { [0, 0, 0] } else { [0, 3, 1] })
        );
        c.update(&[Demand {
            min: [f32::MAX, 1.],
            max: [-f32::MAX, 0.],
            mip: 0,
        }]);
        assert_eq!(c.stats().demanded, 8);
    }
}

#[test]
fn lru_reuses_only_unprotected_slots_and_selects_nearest_parent() {
    let b = Budget {
        slots: 3,
        uploads: 1,
        ..Budget::default()
    };
    let pack = make(512, 128, true);
    let mut c = Cache::with_budget(Asset::from_bytes(pack).unwrap(), b).unwrap();
    c.take_uploads();
    let a = point(0, 0.1, 0.5);
    let parent = point(1, 0.1, 0.5);
    let other = point(0, 0.91, 0.5);
    assert!(c.update(&[parent]));
    assert_eq!(c.lookup(0, 1, 0).unwrap().mip, 1);
    assert_eq!(c.lookup(0, 2, 0).unwrap().mip, 2);
    c.update(&[a]);
    let first = c.lookup(0, 0, 0).unwrap();
    assert_eq!(first.mip, 0);
    assert!(!c.update(&[parent]));
    c.update(&[other]);
    assert_eq!(c.lookup(0, 0, 0).unwrap().mip, 1);
    assert_eq!(c.lookup(0, 3, 0).unwrap().slot, first.slot);
    assert_eq!(c.stats().total_evictions, 1);
    assert_eq!(c.take_uploads().len(), 2); // Replaced slot has only one upload.
    c.set_budget(Budget { slots: 1, ..b }).unwrap();
    assert_eq!(c.lookup(0, 3, 0).unwrap().slot, 0);
    let before = c.budget();
    assert!(c.set_budget(Budget { slots: 0, ..b }).is_err());
    assert_eq!(c.budget(), before);
    c.set_budget(b).unwrap();
    c.update(&[a, other]);
    c.update(&[a, other]);
    assert_eq!(c.stats().fallbacks, 0);
    c.replay();
    assert_eq!(c.take_uploads().len(), 3);
}

#[test]
fn external_late_and_invalid_replies_are_atomic() {
    let data = make(512, 128, true);
    let mut c = Cache::new(external(&data));
    let a = [point(0, 0.15, 0.33)];
    c.update(&a);
    let old = c.take_requests()[0];
    c.update(&[]);
    assert_eq!(c.stats().canceled, 1);
    c.update(&a);
    let pending = c.take_requests()[0];
    assert_ne!(old.ticket, pending.ticket);
    let stale = [
        old,
        Request {
            ticket: 0,
            ..pending
        },
        Request {
            length: 0,
            ..pending
        },
        Request {
            offset: 7,
            ..pending
        },
        Request {
            page: u32::MAX,
            ..pending
        },
        Request {
            generation: 0,
            ..pending
        },
    ];
    for wrong in stale {
        assert!(!c.finish_request(wrong, &[]).unwrap());
        assert!(!c.fail_request(wrong));
        assert!(c.pending(pending));
    }
    let mut broken = reply(&data, pending).to_vec();
    broken[33] ^= 1;
    assert!(c.finish_request(pending, &broken).is_err());
    assert_eq!(c.stats().total_faults, 1);
    for _ in 0..29 {
        c.update(&a);
        assert_eq!(c.stats().pending, 0);
        assert_eq!(c.lookup(0, 0, 0).unwrap().slot, 0);
    }
    c.update(&a);
    let r = c.take_requests()[0];
    assert!(c.finish_request(r, reply(&data, r)).unwrap());
    assert!(!c.finish_request(r, &[]).unwrap());
    assert_eq!(c.stats().ready, 1);
    assert_eq!(c.lookup(0, 0, 0).unwrap().slot, 0);
    assert!(c.update(&a));
    let slot = c.lookup(0, 0, 0).unwrap().slot;
    assert_eq!(c.tile(slot).unwrap(), reply(&data, r));
    let mut other = Cache::new(external(&data));
    other.update(&a);
    assert!(!other.finish_request(old, reply(&data, old)).unwrap());
    assert_eq!(other.stats().pending, 1);
}
/// Check the GPU representation independently of the cache's page-ID map.
fn check_table(c: &Cache, data: &[u8]) {
    let cat = c.catalog();
    let [base_w, base_h] = cat.tile_count(0);
    let mut found = std::collections::BTreeSet::new();
    let table = c.page_table();
    assert_eq!(
        table.len(),
        (base_w * base_h * (cat.max_mip + 1) * 4) as usize
    );
    for mip in 0..=cat.max_mip {
        for y in 0..base_h {
            for x in 0..base_w {
                let idx = ((mip * base_h + y) * base_w + x) as usize * 4;
                let [lo, hi, source, alpha]: [u8; 4] = table[idx..idx + 4].try_into().unwrap();
                if cat.page(mip, x, y).is_none() {
                    assert_eq!([lo, hi, source, alpha], [0; 4]);
                    continue;
                }
                let s = u32::from(source);
                assert!(s >= mip && s <= cat.max_mip);
                assert_eq!(alpha, 255);
                let slot = u32::from(lo) + 256 * u32::from(hi);
                assert!(slot < c.budget().slots);
                let delta = s - mip;
                let page = cat.page(s, x >> delta, y >> delta).unwrap();
                assert_eq!(c.lookup(mip, x, y).unwrap(), Mapping { slot, page, mip: s });
                if delta == 0 {
                    assert!(found.insert(slot));
                    assert_eq!(c.tile(slot).unwrap(), &data[cat.range(page).unwrap()]);
                } else {
                    assert_eq!(c.lookup(mip + 1, x / 2, y / 2).unwrap().page, page);
                }
            }
        }
    }
    assert_eq!(found.len(), c.stats().resident as usize);
    assert_eq!(c.lookup(cat.max_mip, 0, 0).unwrap().slot, 0);
}

#[test]
fn pressure_keeps_coverage_and_converges_without_read_churn() {
    let data = make(1024, 512, true);
    let mut c = Cache::new(Asset::from_bytes(data.clone()).unwrap());
    check_table(&c, &data);
    for slots in [1, 2, 4, 7, 12, 23, 33, 3, 7, 1] {
        let b = Budget {
            slots,
            uploads: 2,
            ..Budget::default()
        };
        c.set_budget(b).unwrap();
        check_table(&c, &data);
        for _ in 0..20 {
            c.update(&[full(), full()]);
            let s = c.stats();
            assert!(s.resident <= slots && s.wanted <= slots);
            assert!(s.requested <= 2 && s.uploads <= 2);
        }
        let count = c.stats().total_requests;
        for _ in 0..60 {
            assert!(!c.update(&[full()]));
        }
        assert_eq!(c.stats().total_requests, count);
        assert_eq!(c.stats().demanded, 32);
        assert_eq!(c.stats().fallbacks == 0, slots >= 33);
        assert_eq!(c.stats().limited == 0, slots >= 33);
        check_table(&c, &data);
    }
}

#[test]
fn high_slot_bytes_do_not_alias_the_root() {
    let data = make(2048, 2048, false);
    let mut c = Cache::with_budget(
        Asset::from_bytes(data.clone()).unwrap(),
        Budget {
            slots: 257,
            uploads: 128,
            transfer_bytes: 128 * PAGE_BYTES as u32,
            ..Budget::default()
        },
    )
    .unwrap();
    c.update(&[full()]);
    c.update(&[full()]);
    let last = c.lookup(0, 15, 15).unwrap();
    assert_eq!(last.slot, 256);
    assert_eq!(&c.page_table()[1020..1024], &[0, 1, 0, 255]);
    check_table(&c, &data);
}

#[test]
fn largest_valid_grid_fits_and_handles_a_full_row_bitmask() {
    let cat = Catalog::layout(16384, 16384, Options::default()).unwrap();
    assert_eq!(cat.pages, 21845);
    assert!(cat.file_len < i32::MAX as usize);
    let mut plan = super::plan::Plan::new(&cat);
    plan.update(&cat, &[full()], 64);
    assert_eq!(plan.exact.len(), 16384);
    assert_eq!(plan.targets.len(), 63);
    plan.update(&cat, &[point(0, -0.0001, 0.)], 64);
    assert_eq!(plan.exact, &[cat.page(0, 127, 0).unwrap()]);
}

#[test]
fn completed_replies_respect_later_budget_and_replacement() {
    let data = make(512, 512, true);
    let mut c = Cache::with_budget(
        external(&data),
        Budget {
            slots: 17,
            uploads: 4,
            pending: 6,
            transfer_bytes: 3 * PAGE_BYTES as u32,
        },
    )
    .unwrap();
    c.update(&[full()]);
    let mut requests = c.take_requests();
    assert_eq!(requests.len(), 3);
    c.update(&[full()]);
    requests.extend(c.take_requests());
    assert_eq!(requests.len(), 6);
    c.update(&[full()]);
    assert!(c.take_requests().is_empty());
    for r in requests.into_iter().rev() {
        assert!(c.finish_request(r, reply(&data, r)).unwrap());
    }
    assert_eq!(c.stats().ready, 6);
    c.set_budget(Budget {
        uploads: 1,
        pending: 3,
        ..c.budget()
    })
    .unwrap();
    assert_eq!(c.stats().ready, 3);
    c.update(&[full()]);
    let s = c.stats();
    assert_eq!((s.uploads, s.ready, s.pending), (1, 2, 1));
    let old = c.take_requests()[0];
    c.update(&[point(0, 0.98, 0.91)]);
    assert!(!c.finish_request(old, reply(&data, old)).unwrap());
    assert_eq!(c.stats().ready, 0);
    let fresh = c.take_requests()[0];
    assert!(c.finish_request(fresh, reply(&data, fresh)).unwrap());
    c.update(&[point(0, 0.98, 0.91)]);
    assert_eq!(c.stats().fallbacks, 0);
    check_table(&c, &data);
}

#[test]
fn changing_mixed_mip_demands_never_issue_unbounded_or_stale_work() {
    let data = make(512, 1024, false);
    let mut c = Cache::new(external(&data));
    let mut seed = 49u32;
    let mut next = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        seed
    };
    let mut queue = vec![];
    for frame in 0..120 {
        if frame % 5 == 0 {
            c.set_budget(Budget {
                slots: 1 + next() % 21,
                uploads: 1 + next() % 4,
                pending: 1 + next() % 6,
                transfer_bytes: (1 + next() % 3) * PAGE_BYTES as u32,
            })
            .unwrap();
        }
        let mut d = Vec::new();
        for _ in 0..3 {
            let at = [(next() % 113) as f32 / 113., (next() % 127) as f32 / 127.];
            d.push(Demand {
                min: at,
                max: [at[0] + 0.271, at[1] + 0.305],
                mip: next() % 3,
            });
        }
        c.update(&d);
        let b = c.budget();
        let s = c.stats();
        assert!(s.resident <= b.slots && s.wanted <= b.slots);
        assert!(
            s.ready + s.pending <= b.pending && s.uploads <= b.uploads && s.requested <= b.uploads
        );
        assert!(s.requested * PAGE_BYTES as u32 <= b.transfer_bytes);
        queue.extend(c.take_requests());
        while !queue.is_empty() && next() % 5 != 0 {
            let i = next() as usize % queue.len();
            let r = queue.swap_remove(i);
            let accepted = c.pending(r);
            assert_eq!(c.finish_request(r, reply(&data, r)).unwrap(), accepted);
        }
        check_table(&c, &data);
    }
    assert_eq!(c.stats().total_faults, 0);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn file_source_reads_tiles_lazily_and_keeps_good_data_on_corruption() {
    use std::{
        fs::{remove_file, OpenOptions},
        io::{Seek, SeekFrom, Write},
    };
    let bytes = make(256, 128, false);
    let path = std::env::temp_dir().join(format!(
        "schwartz-tile-{}-{}.sctex",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&path)
        .unwrap();
    file.write_all(&bytes).unwrap();
    let mut c = Cache::with_budget(
        Asset::open(&path).unwrap(),
        Budget {
            slots: 2,
            ..Budget::default()
        },
    )
    .unwrap();
    c.update(&[point(0, 0.2, 0.)]);
    let first = c.lookup(0, 0, 0).unwrap();
    let id = c.catalog().page(0, 1, 0).unwrap();
    let off = c.catalog().range(id).unwrap().start;
    file.seek(SeekFrom::Start(off as u64)).unwrap();
    file.write_all(&[bytes[off] ^ 1]).unwrap();
    c.update(&[point(0, 0.8, 0.)]);
    assert_eq!(c.stats().faults, 1);
    assert_eq!(c.lookup(0, 0, 0), Some(first));
    assert_eq!(c.lookup(0, 1, 0).unwrap().slot, 0);
    file.set_len((off + 19) as u64).unwrap();
    for _ in 0..30 {
        c.update(&[point(0, 0.8, 0.)]);
    }
    assert_eq!(c.stats().bytes_read, 19);
    assert_eq!(c.stats().faults, 1);
    assert_eq!(c.lookup(0, 0, 0), Some(first));
    drop(c);
    drop(file);
    remove_file(path).unwrap();
}
#[test]
fn crc32_matches_standard_vectors_and_partial_words() {
    use super::archive::checksum;
    assert_eq!(checksum(&[]), 0);
    assert_eq!(checksum(b"abc"), 0x352441c2);
    assert_eq!(checksum(b"123456789"), 0xcbf43926);
    assert_eq!(checksum(&(0..=255).collect::<Vec<_>>()), 0x29058c73);
}

#[cfg(feature = "material_tiles")]
#[path = "material_tests.rs"]
mod material_tests;
