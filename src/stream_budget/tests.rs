use super::*;

fn busy() -> Demand {
    Demand {
        cpu: [1024, 1024, 1024, 1024, 1024],
        gpu: [0, 2048, 1024, 1024, 1024],
        detail_cpu: [4 << 20, 0, (1023 + 8) * 1024, 0, 0],
        detail_gpu: [0, 32 << 20, 1023 * 1024, 0, 15 * 1024],
        work: [4, 16, 4, 1, 4],
        transfer: [1 << 20, 1 << 20, 1 << 20, 0, 0],
        outstanding: [0; CLIENTS],
        tile_slots: 1024,
        tile_cpu: 1024,
        tile_gpu: 1024,
        tile_pending: 8,
        shadow_bytes: [1024, 4096, 9216, 16384],
    }
}

#[test]
fn pin_coarse_before_detail_or_refuse() {
    let d = busy();
    let mut budget = Budget {
        cpu_bytes: d.cpu.iter().sum(),
        gpu_bytes: d.gpu.iter().sum(),
        network_bytes: 0,
        ..Budget::CONSTRAINED
    };
    let p = budget.reserve(d).unwrap();
    assert_eq!(p.reserved.cpu, d.cpu);
    assert_eq!(p.reserved.gpu, d.gpu);
    assert_eq!(p.grants[TILES].resident, 1);
    assert_eq!(p.grants[GEOMETRY].resident, d.gpu[GEOMETRY]);
    assert_eq!(p.grants[CELLS].resident, 0);
    budget.gpu_bytes -= 1;
    assert!(budget.reserve(d).is_err());
    budget.gpu_bytes += 1;
    budget.network_bytes = 1;
    assert!(budget.reserve(d).is_err());
    budget.cpu_bytes += 1;
    assert!(budget.reserve(d).is_ok());
    let mut d = d;
    d.outstanding[GEOMETRY] = 1;
    d.outstanding[TILES] = 1;
    assert!(budget.reserve(d).is_err());
}

#[test]
fn work_and_indivisible_transfers_each_get_weighted_turns() {
    let mut b = Budget {
        work: 1,
        ..Budget::CONSTRAINED
    };
    let mut pool = Pool {
        budget: Some(b),
        ..Pool::default()
    };
    let mut jobs = [0; CLIENTS];
    for _ in 0..b.priorities.iter().sum::<u32>() * 50 {
        let p = pool.grant(busy()).unwrap();
        assert_eq!(p.reserved.work.iter().sum::<u32>(), 1);
        for (i, n) in jobs.iter_mut().enumerate() {
            *n += p.grants[i].work;
        }
    }
    assert_eq!(jobs, b.priorities.map(|n| n * 50));
    b.work = 64;
    let mut pool = Pool {
        budget: Some(b),
        ..Pool::default()
    };
    let mut turns = [0; 3];
    for _ in 0..b.priorities[..3].iter().sum::<u32>() * 50 {
        let p = pool.grant(busy()).unwrap();
        assert_eq!(p.reserved.transfer.iter().sum::<u32>(), b.network_bytes);
        for (i, n) in turns.iter_mut().enumerate() {
            *n += u32::from(p.grants[i].network == b.network_bytes);
        }
    }
    assert_eq!(turns, [250, 150, 250]);
}

#[test]
fn physical_slots_charge_packing_and_allow_decoded_fallback() {
    let mut d = busy();
    d.detail_gpu[GEOMETRY] = 0;
    d.detail_gpu[SHADOWS] = 0;
    d.tile_gpu = 4 * d.tile_cpu;
    d.gpu[TILES] = d.tile_gpu;
    d.detail_gpu[TILES] = (d.tile_slots - 1) * d.tile_gpu;
    for pages in 1..=1024 {
        let p = Budget {
            gpu_bytes: d.gpu.iter().sum::<u32>() + (pages - 1) * d.tile_gpu,
            ..Budget::BALANCED
        }
        .reserve(d)
        .unwrap();
        let n = p.grants[TILES].resident;
        let pack = if n > 512 {
            4
        } else if n > 256 {
            2
        } else {
            1
        };
        let charged = n.next_multiple_of(pack);
        assert!(n > 0 && n <= pages && pages - n < 4);
        assert_eq!(p.reserved.gpu[TILES], charged * d.tile_gpu);
        assert!(charged <= pages);
    }
}

#[test]
fn network_reservation_survives_delayed_replies() {
    let mut d = busy();
    let b = Budget::CONSTRAINED;
    let mut pool = Pool {
        budget: Some(b),
        ..Pool::default()
    };
    d.outstanding = [
        b.network_bytes / 2,
        b.network_bytes / 4,
        b.network_bytes / 4,
        0,
        0,
    ];
    for _ in 0..4 {
        assert_eq!(pool.grant(d).unwrap().reserved.transfer, [0; CLIENTS]);
    }
    d.outstanding[CELLS] -= 17;
    for _ in 0..100 {
        let p = pool.grant(d).unwrap();
        assert!(p.reserved.transfer.iter().sum::<u32>() <= 17);
    }
}

#[test]
fn redistribution_and_underflow_are_bounded() {
    assert_eq!(split(12, [1, 20, 20, 1, 0], [1; CLIENTS]), [1, 5, 5, 1, 0]);
    assert!(headroom(u32::MAX, [u32::MAX, 0, 1, 0, 0]).is_none());
    for i in 0..5 {
        let mut b = Budget::CONSTRAINED;
        b.priorities[i] = 0;
        assert!(b.validate().is_err());
    }
    let mut state = 1u32;
    let mut next = || {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        state
    };
    for _ in 0..1000 {
        let mut d = busy();
        d.outstanding = [next() % 2048, next() % 2048, next() % 2048, 0, 0];
        let b = Budget {
            cpu_bytes: next() % (40 << 20) + 24576,
            gpu_bytes: next() % (40 << 20) + 8192,
            network_bytes: next() % 8192 + 8192,
            work: next() % 64 + 1,
            priorities: std::array::from_fn(|_| next() % 256 + 1),
        };
        let mut pool = Pool {
            budget: Some(b),
            ..Pool::default()
        };
        let p = pool.grant(d).unwrap();
        assert!(p.reserved.cpu_bytes() + b.network_bytes <= b.cpu_bytes);
        assert!(p.reserved.gpu_bytes() <= b.gpu_bytes);
        assert!(p.reserved.work.iter().sum::<u32>() <= b.work);
        assert!(
            d.outstanding.iter().sum::<u32>() + p.reserved.transfer.iter().sum::<u32>()
                <= b.network_bytes
        );
    }
}
