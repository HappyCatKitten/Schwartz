//! Offline stereo mixing. No renderer, audio device, scheduler or JS imports.
//! Each Wasm instance has its own lazily initialized mixer. The public JS
//! adapter copies each output block before any other call can grow memory.
use crate::{
    audio::{Cue, Listener, Mixer, SoundState},
    math::v,
};
use std::cell::RefCell;

const MAX_FRAMES: usize = 4096;
struct Stream {
    mixer: Mixer,
    state: SoundState,
    block: Box<[f32]>,
}
thread_local! {
    static STREAM: RefCell<Option<Stream>> = const { RefCell::new(None) };
}

#[no_mangle]
pub extern "C" fn mixer_open(rate: u32) -> bool {
    if !(8000..=192000).contains(&rate) {
        return false;
    }
    STREAM.with_borrow_mut(|stream| {
        if stream.is_some() {
            return false;
        }
        *stream = Some(Stream {
            mixer: Mixer::new(rate as f32),
            state: SoundState::default(),
            block: vec![0.; MAX_FRAMES * 2].into_boxed_slice(),
        });
        true
    })
}

#[no_mangle]
pub extern "C" fn mixer_close() {
    STREAM.with_borrow_mut(|s| *s = None);
}

#[no_mangle]
pub extern "C" fn mixer_listener(x: f32, y: f32, z: f32, yaw: f32) {
    STREAM.with_borrow_mut(|slot| {
        if let Some(stream) = slot {
            let (s, c) = yaw.sin_cos();
            stream.state.listener = Listener {
                position: v(x, y, z),
                right: v(c, 0., s),
                forward: v(s, 0., -c),
            };
        }
    })
}

#[no_mangle]
pub extern "C" fn mixer_environment(wind: f32, water: f32, pan: f32) {
    STREAM.with_borrow_mut(|slot| {
        if let Some(stream) = slot {
            stream.state.breeze = wind;
            stream.state.water = water;
            stream.state.water_pan = pan;
        }
    })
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
    STREAM.with_borrow_mut(|slot| {
        if let Some(stream) = slot {
            stream.mixer.play_at(cue, v(x, y, z), gain);
        }
    })
}

#[no_mangle]
pub extern "C" fn mixer_render(frames: usize, events: u32) -> *const f32 {
    STREAM.with_borrow_mut(|slot| {
        let Some(stream) = slot else {
            return std::ptr::null();
        };
        if !(1..=MAX_FRAMES).contains(&frames) {
            return std::ptr::null();
        }
        let state = SoundState {
            events,
            ..stream.state
        };
        stream.mixer.render(state, &mut stream.block[..frames * 2]);
        stream.block.as_ptr()
    })
}
