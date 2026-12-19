//! Measure Stream::update independently of graphics and host integration.
use schwartz::{
    math::v,
    partition::{Asset, Stats, Stream},
};
use std::time::Instant;

fn sample(world: &mut Stream, profile: &str, round: u32, frame: u32, z: f32) -> Stats {
    let eye = v(0., 8., z);
    let start = Instant::now();
    let changed = world.update(eye);
    let elapsed = start.elapsed().as_nanos();
    let s = world.stats();
    let b = world.budget();
    assert!(
        s.resident <= b.cells
            && s.pending == 0
            && s.requested <= b.requests
            && s.bytes_read <= b.transfer_bytes
    );
    assert!(s.bytes <= b.bytes && s.actors <= b.actors && s.proxies <= b.proxies);
    assert_eq!(s.total_faults, 0);
    println!(
        "{profile},{round},{frame},{z},{elapsed},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
        u8::from(changed),
        s.candidates,
        s.wanted,
        s.resident,
        s.actors,
        s.proxies,
        s.proxy_cells,
        s.fallbacks,
        s.limited,
        s.bytes,
        s.bytes_read,
        s.loaded,
        s.evicted,
        s.total_evictions,
        s.total_read,
        s.total_requests
    );
    s
}

fn main() -> Result<(), String> {
    let path = std::env::args_os()
        .nth(1)
        .ok_or("Pass Meridian's .scpart file")?;
    println!("profile,round,frame,z,update_ns,changed,candidates,wanted,resident,actors,proxies,proxy_cells,fallbacks,limited,bytes,bytes_read,loaded,evicted,total_evictions,total_read,total_requests");
    let mut tour = Stream::new(Asset::open(&path)?);
    for (point, z) in [48., 330., -1273., 48.].into_iter().enumerate() {
        for step in 1..=64 {
            let stats = sample(&mut tour, "tour", point as u32 + 1, step, z);
            if stats.resident == stats.wanted {
                assert!(!tour.update(v(0., 8., z)));
                assert_eq!(tour.stats().bytes_read, 0);
                break;
            }
            assert!(step < 64, "The file-backed stream did not settle");
        }
    }

    // One fresh mount per pass. The measured updates include the initial
    // fill, all movement, eviction and the return to the original district.
    for round in 1..=4 {
        for file in [round % 2 == 1, round % 2 == 0] {
            let (profile, source) = if file {
                ("file", Asset::open(&path)?)
            } else {
                let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
                ("memory", Asset::from_bytes(bytes)?)
            };
            let mut world = Stream::new(source);
            for frame in 0..=512 {
                let t = frame.min(512 - frame) as f32 / 256.;
                sample(&mut world, profile, round, frame, 48. - t * 1321.);
            }
        }
    }
    Ok(())
}
