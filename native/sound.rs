//! The PulseAudio writer is optional and runs outside the frame loop.
use schwartz::audio::{Mixer, SoundState};
use std::ffi::{c_char, c_void};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[repr(C)]
struct Spec {
    format: i32,
    rate: u32,
    channels: u8,
}
#[repr(C)]
struct Latency {
    max: u32,
    target: u32,
    prefill: u32,
    request: u32,
    fragment: u32,
}
#[link(name = "libpulse-simple.so.0", kind = "dylib", modifiers = "+verbatim")]
extern "C" {
    fn pa_simple_new(
        server: *const c_char,
        name: *const c_char,
        direction: i32,
        device: *const c_char,
        label: *const c_char,
        spec: *const Spec,
        layout: *const c_void,
        buffers: *const Latency,
        err: *mut i32,
    ) -> *mut c_void;
    fn pa_simple_write(stream: *mut c_void, bytes: *const c_void, len: usize, err: *mut i32)
        -> i32;
    fn pa_simple_free(stream: *mut c_void);
}
#[derive(Default)]
pub struct Audio {
    state: Mutex<SoundState>,
    stop: AtomicBool,
    unavailable: AtomicBool,
}
impl Audio {
    pub fn start() -> Arc<Self> {
        let handle = Arc::new(Self::default());
        let worker = handle.clone();
        std::thread::spawn(move || unsafe {
            let spec = Spec {
                format: 5,
                rate: 48000,
                channels: 2,
            };
            let latency = Latency {
                max: u32::MAX,
                target: 24576,
                prefill: u32::MAX,
                request: u32::MAX,
                fragment: u32::MAX,
            };
            let stream = pa_simple_new(
                null(),
                c"Schwartz Engine".as_ptr(),
                1,
                null(),
                c"Game".as_ptr(),
                &spec,
                null(),
                &latency,
                null_mut(),
            );
            if stream.is_null() {
                worker.unavailable.store(true, Ordering::Relaxed);
                return;
            }
            let mut mixer = Mixer::new(48000.);
            let mut buffer = [0f32; 2048];
            while !worker.stop.load(Ordering::Relaxed) {
                mixer.render(worker.next_block(), &mut buffer);
                if pa_simple_write(
                    stream,
                    buffer.as_ptr().cast(),
                    std::mem::size_of_val(&buffer),
                    null_mut(),
                ) < 0
                {
                    worker.unavailable.store(true, Ordering::Relaxed);
                    break;
                }
            }
            pa_simple_free(stream);
        });
        handle
    }

    // Keep continuous controls across blocks. Consume each pending trigger
    // once, releasing the lock before running any synthesis or device I/O.
    fn next_block(&self) -> SoundState {
        let mut state = self.state.lock().unwrap();
        let snapshot = *state;
        state.events = 0;
        snapshot
    }

    pub fn update(&self, mut state: SoundState) {
        let mut last = self.state.lock().unwrap();
        if state.muted {
            state.events = 0;
            state.stride = 0.;
        } else {
            state.events |= last.events;
        }
        *last = state;
    }
    pub fn unavailable(&self) -> bool {
        self.unavailable.load(Ordering::Relaxed)
    }
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use schwartz::events::{EVENT_IMPACT, EVENT_PICKUP};

    #[test]
    fn fast_frames_merge_triggers_and_muting_discards_them() {
        // Use the real host queue without opening the audio device.
        let audio = Audio::default();
        let mut state = SoundState {
            events: EVENT_PICKUP,
            ..Default::default()
        };
        audio.update(state);
        state.events = EVENT_IMPACT;
        state.breeze = 0.6;
        audio.update(state);
        assert_eq!(audio.next_block().events, EVENT_PICKUP | EVENT_IMPACT);
        let next = audio.next_block();
        assert_eq!(next.events, 0);
        assert_eq!(next.breeze, 0.6);
        audio.update(state);
        state.muted = true;
        audio.update(state);
        state.muted = false;
        state.events = 0;
        audio.update(state);
        assert_eq!(audio.next_block().events, 0);
    }
}
