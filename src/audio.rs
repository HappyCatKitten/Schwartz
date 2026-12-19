//! Stereo mixer with positional instruments, oriented wall occlusion and a
//! bounded PCM music queue. The `audio` feature has no device, renderer
//! or simulation dependencies.
//! Add `scene`, `gameplay` or `renderer` for their respective state adapters.
//!
//! ```
//! use schwartz::{audio::{Cue, Mixer, SoundState}, math::X};
//!
//! let mut mixer = Mixer::new(48_000.);
//! mixer.play_at(Cue::Beacon, X * 4., 1.);
//! let mut stereo = [0.; 2048];
//! mixer.render(SoundState::default(), &mut stereo);
//! assert!(stereo.iter().any(|x| x.abs() > 0.001));
//! ```
#[cfg(target_arch = "wasm32")]
mod controls;
mod cues;
mod dsp;
mod music;
#[cfg(test)]
mod tests;
mod walls;
mod weather;
mod world;

use crate::noise::Rng;
pub use cues::Cue;
use dsp::{Bank, Reflections};
pub use music::{MusicStats, MAX_MUSIC_FRAMES};
pub use walls::{Wall, Walls, MAX_WALLS};
use weather::Weather;
pub use world::{Emitters, Footing, Listener, SoundState};

/// All oscillators, delays and filters are owned by this mixer. No allocation
/// or access to the game, clock or sound device occurs during rendering.
pub struct Mixer {
    rate: f32,
    bank: Bank,
    music: music::Music,
    weather: Weather,
    reflections: Reflections,
    rng: Rng,
    gain: f32,
    return_level: f32,
    control_left: usize,
    steps: f32,
    foot: f32,
    fall: f32,
    arch: f32,
    beacon: f32,
    cloth: f32,
}
impl Mixer {
    /// Accept rates from 8 to 192 kHz. Invalid rates default to 48 kHz.
    pub fn new(rate: f32) -> Self {
        let rate = if rate.is_finite() {
            rate.clamp(8000., 192000.)
        } else {
            48000.
        };
        Self {
            rate,
            bank: Bank::new(rate),
            music: music::Music::default(),
            weather: Weather::new(rate),
            reflections: Reflections::new(rate),
            rng: Rng(17543),
            gain: 0.,
            return_level: 0.09,
            control_left: 0,
            steps: 0.68,
            foot: 0.17,
            fall: 0.,
            arch: 0.,
            beacon: 0.9,
            cloth: 1.6,
        }
    }

    /// Write stereo L/R pairs. An unpaired trailing float is set to zero.
    pub fn render(&mut self, mut state: SoundState, stereo: &mut [f32]) {
        if stereo.len() % 2 == 1 {
            *stereo.last_mut().unwrap() = 0.;
        }
        if stereo.len() < 2 {
            return;
        }
        if state.muted && self.gain == 0. {
            self.bank.clear();
            stereo.fill(0.);
            return;
        }
        state.clean();
        self.bank.listen(state.listener, &state.walls);
        self.weather.aim(&state);
        if !state.muted {
            self.events(&state);
        }
        let block = (self.rate * 0.01).round() as usize;
        let dt = block as f32 / self.rate;
        let ramp = 1. / (0.015 * self.rate);
        let wet = if state.canyon { 0.146 } else { 0.09 };
        for i in (0..stereo.len() - 1).step_by(2) {
            if state.muted {
                self.gain = (self.gain - ramp).max(0.);
                if self.gain == 0. {
                    self.bank.clear();
                    self.fall = 0.;
                    self.reflections.clear();
                    self.weather.clear();
                    stereo[i..].fill(0.);
                    return;
                }
            } else {
                self.gain = (self.gain + ramp).min(1.);
                if self.control_left == 0 {
                    self.control(&state, dt);
                    self.control_left = block;
                }
                self.control_left -= 1;
            }
            let out = &mut stereo[i..i + 2];
            let dry = self.bank.next();
            let air = self.weather.next();
            let music = self.music.next();
            let echo = self.reflections.next(dry);
            self.return_level += (wet - self.return_level) * ramp;
            let mut peak = 0f32;
            for c in 0..2 {
                out[c] = (air[c] + dry[c] + self.return_level * echo[c] + music[c]) * self.gain;
                peak = peak.max(out[c].abs());
            }
            // Stereo-linked soft knee preserves the image in a pile-up.
            if peak > 0.72 {
                let over = peak - 0.72;
                let scale = (0.72 + over / (1. + over / 0.23)) / peak;
                out[0] *= scale;
                out[1] *= scale;
            }
        }
    }
}
