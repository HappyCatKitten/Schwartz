//! The standalone mixer and Web Audio player share the same control ABI.
//! A fixed input area is separate from the engine's frame and event buffers.
//! No host-provided pointers are dereferenced by these entry points.
use super::{Cue, Wall, MAX_WALLS};
#[cfg(feature = "renderer")]
use crate::bridge::with_mixer;
use crate::math::{v, V3, ZERO};
#[cfg(not(feature = "renderer"))]
use crate::mixer_bridge::with_mixer;
use std::cell::RefCell;

const CHUNK: usize = 4096;
thread_local! {
    static INPUT: RefCell<[f32;2*CHUNK]> = const { RefCell::new([0.;2*CHUNK]) };
}

#[no_mangle]
pub extern "C" fn mixer_input() -> *mut f32 {
    INPUT.with_borrow_mut(|buffer| buffer.as_mut_ptr())
}

#[no_mangle]
pub extern "C" fn mixer_cue(id: u32, x: f32, y: f32, z: f32, gain: f32) {
    let cue = match id {
        0 => Cue::Impact,
        1 => Cue::Splash,
        2 => Cue::Switch,
        3 => Cue::Beacon,
        _ => return,
    };
    with_mixer(|slot| {
        if let Some(mixer) = slot {
            mixer.play_at(cue, v(x, y, z), gain);
        }
    })
}

// A negative count of -1 restores the automatic scene snapshot.
#[no_mangle]
pub extern "C" fn mixer_walls(count: i32) -> bool {
    with_mixer(|slot| {
        let Some(mixer) = slot else {
            return false;
        };
        if count == -1 {
            mixer.use_scene_walls();
            return true;
        }
        let count = count as usize;
        if count > MAX_WALLS {
            return false;
        }
        INPUT.with_borrow(|buffer| {
            let mut walls = [Wall::new(ZERO, ZERO, 0.); MAX_WALLS];
            for (w, a) in walls.iter_mut().take(count).zip(buffer.as_chunks::<10>().0) {
                *w = Wall {
                    center: V3::from(a),
                    size: V3::from(&a[3..]),
                    rotation: V3::from(&a[6..]),
                    absorption: a[9],
                };
            }
            mixer.set_walls(&walls[..count]).is_ok()
        })
    })
}

#[no_mangle]
pub extern "C" fn mixer_music_configure(frames: usize, gain: f32) -> bool {
    with_mixer(|slot| slot.is_some_and(|m| m.configure_music(frames, gain).is_ok()))
}

#[no_mangle]
pub extern "C" fn mixer_music_push(frames: usize) -> usize {
    if frames > CHUNK {
        return 0;
    }
    with_mixer(|slot| slot.map_or(0, |m| INPUT.with_borrow(|b| m.push_music(&b[..frames * 2]))))
}

#[no_mangle]
pub extern "C" fn mixer_music_gain(gain: f32) -> bool {
    with_mixer(|slot| slot.is_some_and(|m| m.set_music_gain(gain).is_ok()))
}

#[no_mangle]
pub extern "C" fn mixer_music_finish() {
    with_mixer(|slot| {
        if let Some(m) = slot {
            m.finish_music()
        }
    })
}

#[no_mangle]
pub extern "C" fn mixer_music_stop() {
    with_mixer(|slot| {
        if let Some(m) = slot {
            m.stop_music()
        }
    })
}

// JS numbers preserve these cumulative frame counters exactly for over
// a millennium of uninterrupted playback even at the highest device rate.
#[no_mangle]
pub extern "C" fn mixer_music_stat(index: u32) -> f64 {
    with_mixer(|slot| {
        let Some(m) = slot else {
            return 0.;
        };
        let s = m.music_stats();
        match index {
            0 => s.capacity as f64,
            1 => s.queued as f64,
            2 => s.played as f64,
            3 => s.underruns as f64,
            4 => s.missing as f64,
            5 => u8::from(s.starved) as f64,
            6 => u8::from(s.ended) as f64,
            _ => 0.,
        }
    })
}
