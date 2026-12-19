//! An isolated allocator checks every mixer callback on its own thread.
//! The counter ignores allocations by the test runner and other threads.
#![cfg(all(feature = "audio", not(target_arch = "wasm32")))]

use schwartz::{
    audio::{Cue, Mixer, SoundState, Wall, MAX_WALLS},
    math::{v, X, Z},
};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    hint::black_box,
    time::Instant,
};

thread_local! {
    static OPERATIONS:Cell<Option<usize>>=const{Cell::new(None)};
}

fn count() {
    let _ = OPERATIONS.try_with(|n| {
        if let Some(i) = n.get() {
            n.set(Some(i + 1));
        }
    });
}

struct Counter;

// SAFETY: Every operation forwards the identical pointer/layout pair to
// System. The TLS counter is const-initialized, Copy and has no destructor.
unsafe impl GlobalAlloc for Counter {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        count();
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, p: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count();
        unsafe { System.realloc(p, layout, size) }
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        count();
        unsafe { System.dealloc(p, layout) }
    }
}

#[global_allocator]
static COUNTER: Counter = Counter;

#[test]
fn no_heap_traffic_while_moving_listener_streaming_and_overloading_voices() {
    let mut m = Mixer::new(48000.);
    m.configure_music(229, 0.25).unwrap();
    let mut walls: [Wall; MAX_WALLS] = std::array::from_fn(|i| {
        Wall::new(
            v(i as f32 * 0.52 - 8., 0., -4.),
            v(0.437, 2.77, 0.215),
            0.87,
        )
    });
    let mut state = SoundState {
        water: 0.41,
        breeze: 0.8,
        grounded: true,
        stride: 4.,
        ..Default::default()
    };
    let pcm: [f32; 256] = std::array::from_fn(|i| (i as f32 * 0.07).sin() * 0.4);
    let mut block = [0.; 256];
    let mut timings = [0u64; 384];
    let mut peak = 0f32;
    OPERATIONS.with(|n| n.set(Some(0)));
    for (i, t) in timings.iter_mut().enumerate() {
        let start = Instant::now();
        walls[13].rotation.y = i as f32;
        m.set_walls(&walls).unwrap();
        state.listener.position.x = (i as f32 * 0.064).sin() * 3.;
        state.events = if i % 17 == 0 { 127 } else { 0 };
        state.muted = (171..192).contains(&i);
        if i % 7 == 0 {
            for j in -9..=9 {
                m.play_at(Cue::Impact, X * (j as f32 * 0.51) - Z * 8., 1.);
            }
        }
        if !(264..288).contains(&i) {
            black_box(m.push_music(&pcm));
        }
        m.render(black_box(state), black_box(&mut block));
        *t = start.elapsed().as_nanos() as u64;
        for &s in &block {
            assert!(s.is_finite());
            peak = peak.max(s.abs());
        }
    }
    let operations = OPERATIONS.with(|n| n.take().unwrap());
    assert_eq!(operations, 0);
    assert!(peak > 0.1 && peak <= 0.951 && m.music_stats().underruns > 0);
    timings.sort_unstable();
    eprintln!("48 kHz, 128 frames, 32 proxies, moving listener and saturated voices. {operations} allocator operations, median {:.1} µs, p95 {:.1} µs, peak {peak:.4}",
              timings[192] as f64/1000.,timings[364] as f64/1000.);
}
