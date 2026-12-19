//! Native tile cache only. Model the front face of the moving UV panel.
//! Timed work is Cache::update, including local reads and CRC verification.
use schwartz::texture_stream::{Asset, Budget, Cache, Demand, PAGE_BYTES};
use std::hint::black_box;
use std::time::Instant;

fn main() -> Result<(), String> {
    let path = std::env::args_os()
        .nth(1)
        .ok_or("Expected the cooked panel archive")?;
    let data = std::fs::read(&path).map_err(|e| e.to_string())?;
    let budget = Budget {
        slots: 10,
        uploads: 2,
        pending: 4,
        transfer_bytes: 2 * PAGE_BYTES as u32,
    };
    let height = 2. * (0.77 - 0.05) * 27f32.to_radians().tan() / 4.;
    let width = height * 16. / 9.;
    let sweep: Vec<_> = (0..=128)
        .map(|i| {
            let p = 1. - ((i as f32 / 64.) - 1.).abs();
            let x = 0.5 + (-1.24 + 2.48 * p) / 4.;
            Demand {
                min: [x - width / 2., 0.5 - height / 2.],
                max: [x + width / 2., 0.5 + height / 2.],
                mip: 0,
            }
        })
        .collect();
    println!("source,round,frame,ns,resident,bytes,demanded,fallbacks,requested,uploads,evicted,total_read,total_requests,total_evictions");
    for round in 0..4 {
        for pass in 0..2 {
            let file = (pass + round) % 2 == 0;
            let source = if file { "file" } else { "memory" };
            let asset = if file {
                Asset::open(&path)?
            } else {
                Asset::from_bytes(data.clone())?
            };
            let mut cache = Cache::with_budget(asset, budget)?;
            let mut samples = Vec::with_capacity(sweep.len());
            for demand in &sweep {
                let t = Instant::now();
                black_box(cache.update(std::slice::from_ref(demand)));
                let ns = t.elapsed().as_nanos();
                let s = cache.stats();
                assert!(
                    s.total_faults == 0
                        && s.resident <= budget.slots
                        && s.uploads <= budget.uploads
                );
                assert!(s.bytes_read <= budget.transfer_bytes && s.limited == 0);
                assert!(s.bytes == s.resident * PAGE_BYTES as u32);
                samples.push((ns, s));
                black_box(cache.take_uploads());
            }
            assert!(cache.stats().total_evictions > 0 && cache.stats().fallbacks == 0);
            for (i, (ns, s)) in samples.iter().enumerate() {
                println!(
                    "{source},{round},{i},{ns},{},{},{},{},{},{},{},{},{},{}",
                    s.resident,
                    s.bytes,
                    s.demanded,
                    s.fallbacks,
                    s.requested,
                    s.uploads,
                    s.evicted,
                    s.total_read,
                    s.total_requests,
                    s.total_evictions
                );
            }
        }
    }
    Ok(())
}
