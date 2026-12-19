//! An instrument is a short score of overlapping partials and filtered bursts.
//! Frequency pairs are start and end Hz. Envelope triples are attack, tail,
//! and delay in milliseconds.
use super::{
    dsp::Source::{self, *},
    Footing, Mixer, SoundState,
};
use crate::{events::*, math::*};

/// One-shot instruments available to game code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    Impact,
    Splash,
    Switch,
    Beacon,
}

const NOTES: [f32; 5] = [293.665, 369.994, 440., 493.883, 587.33];

impl Mixer {
    /// Trigger a sound at a fixed point in the world. The listener may move
    /// freely during playback. Gain 1.0 is the nominal event level.
    pub fn play_at(&mut self, cue: Cue, position: V3, gain: f32) {
        if !position.finite() || !gain.is_finite() || gain <= 0. {
            return;
        }
        let range = match cue {
            Cue::Impact => 10.,
            Cue::Splash => 8.,
            Cue::Switch => 6.,
            Cue::Beacon => 7.,
        };
        self.instrument(cue, World(position, range), gain.min(2.));
    }

    fn instrument(&mut self, cue: Cue, src: Source, g: f32) {
        let bank = &mut self.bank;
        match cue {
            Cue::Impact => {
                let f = self.rng.range(0.9, 1.12);
                bank.tone(src, [183. * f, 77. * f], 0.136 * g, [0.52, 281., 0.]);
                bank.air(src, [250., 4200.], 0.089 * g, [0.22, 74., 0.]);
                bank.tone(src, [546. * f, 512. * f], 0.041 * g, [0.7, 194., 3.]);
                bank.air(src, [100., 670.], 0.039 * g, [2.1, 175., 9.]);
            }
            Cue::Splash => {
                bank.air(src, [94., 650.], 0.154 * g, [3., 660., 0.]);
                bank.air(src, [890., 4900.], 0.073 * g, [16., 890., 36.]);
                for i in 0..5 {
                    let t = 43. + i as f32 * 32. + self.rng.range(0., 18.);
                    let f = self.rng.range(317., 968.);
                    bank.tone(src, [f, f * 1.52], 0.016 * g, [2., 129., t]);
                }
            }
            Cue::Switch => {
                bank.air(src, [630., 3700.], 0.1 * g, [0.4, 64., 0.]);
                bank.tone(src, [782., 710.], 0.058 * g, [0.4, 100., 0.]);
                bank.tone(src, [415., 390.], 0.09 * g, [0.8, 151., 46.]);
            }
            Cue::Beacon => {
                bank.tone(src, [439.2, 440.], 0.034 * g, [26., 1340., 0.]);
                bank.tone(src, [661., 660.], 0.019 * g, [18., 1120., 87.]);
                bank.tone(src, [880., 880.], 0.011 * g, [4., 720., 144.]);
            }
        }
    }

    fn step(&mut self, s: &SoundState, weight: f32) {
        self.foot = -self.foot;
        let src = Local(self.foot);
        let g = weight * self.rng.range(0.86, 1.08);
        let f = self.rng.range(0.89, 1.12);
        let bank = &mut self.bank;
        let toe = self.rng.range(29., 63.);
        if s.wet {
            bank.air(src, [135., 760.], 0.089 * g, [4., 470., 0.]);
            bank.air(src, [760., 3500.], 0.054 * g, [11., 416., toe]);
            bank.tone(src, [226. * f, 432. * f], 0.024 * g, [2.5, 124., toe + 17.]);
            return;
        }
        // Separate the heel load from a delayed toe scuff.
        bank.tone(src, [121. * f, 61. * f], 0.082 * g, [1.9, 245., 0.]);
        bank.air(src, [82., 420.], 0.072 * g, [1.4, 222., 0.]);
        match s.footing {
            Footing::Earth => {
                bank.air(src, [480., 2850.], 0.045 * g, [3., 253., 4.]);
                bank.air(src, [900., 3920.], 0.029 * g, [13., 385., toe]);
            }
            Footing::Stone => {
                bank.air(src, [470., 3850.], 0.077 * g, [0.43, 118., 0.]);
                bank.air(src, [697., 2640.], 0.038 * g, [2., 167., toe]);
                bank.tone(src, [314. * f, 275. * f], 0.031 * g, [1.1, 128., toe]);
            }
            Footing::Metal => {
                bank.air(src, [770., 3700.], 0.073 * g, [0.6, 104., 0.]);
                bank.tone(src, [214., 206.], 0.041 * g, [1., 321., 1.]);
                bank.tone(src, [655., 650.], 0.019 * g, [1.1, 259., 2.]);
                bank.air(src, [440., 1800.], 0.051 * g, [1., 129., toe]);
            }
        }
    }

    fn chime(&mut self, s: &SoundState) {
        // Three related phrases give a fifteen-ring run a distinct final cadence.
        let step = s.cells.saturating_sub(1) as usize;
        let note = if s.course {
            [0, 1, 2, 1, 3, 1, 2, 3, 2, 4, 2, 1, 0, 2, 4][step % 15]
        } else {
            step % NOTES.len()
        };
        let f = NOTES[note];
        let side = if step.is_multiple_of(2) { -0.21 } else { 0.21 };
        let bank = &mut self.bank;
        bank.tone(Local(side), [f; 2], 0.114, [2.6, 1270., 0.]);
        bank.tone(Local(-side), [f * 2.013; 2], 0.038, [1.4, 615., 0.]);
        bank.tone(Local(side), [f * 3.052; 2], 0.012, [0.63, 289., 0.]);
        if !s.completed {
            bank.tone(Local(-side), [f * 1.5; 2], 0.054, [5., 1020., 91.]);
        }
        if s.course {
            for sign in [-1., 1.] {
                bank.air(
                    Local(sign * 0.79),
                    [190., 1950.],
                    0.064,
                    [11., 582., 10. + 9. * sign],
                );
            }
        }
    }

    fn finish(&mut self, delay: f32) {
        // D major, with a high added ninth resolving onto the octave.
        for (f, t, pan, g) in [
            (146.83, 0., 0., 0.116),
            (220., 12., -0.31, 0.067),
            (293.665, 86., 0.18, 0.083),
            (369.994, 205., -0.36, 0.081),
            (440., 317., 0.42, 0.072),
            (659.255, 472., -0.2, 0.056),
            (587.33, 707., 0.12, 0.089),
            (293.665, 709., -0.24, 0.059),
            (146.83, 714., 0., 0.065),
        ] {
            self.bank
                .tone(Local(pan), [f; 2], g, [8., 2580., delay + t]);
            self.bank.tone(
                Local(-pan),
                [f * 2.004; 2],
                0.26 * g,
                [3., 1240., delay + t],
            );
        }
    }

    pub(super) fn events(&mut self, s: &SoundState) {
        let flags = s.events;
        if flags & EVENT_PICKUP != 0 {
            self.chime(s);
        }
        if flags & EVENT_WIN != 0 {
            self.finish(if flags & EVENT_PICKUP != 0 { 172. } else { 0. });
        }
        if flags & EVENT_SWITCH != 0 {
            self.instrument(Cue::Switch, Local(0.), 1.);
        }
        if flags & EVENT_THROW != 0 {
            self.bank
                .air(Local(0.27), [164., 1290.], 0.094, [5.8, 308., 0.]);
            self.bank
                .tone(Local(0.06), [147., 57.], 0.095, [3.2, 334., 12.]);
            self.bank
                .air(Local(-0.15), [861., 3210.], 0.037, [6.1, 235., 33.]);
        }
        if flags & EVENT_JUMP != 0 {
            self.bank
                .air(Local(-self.foot), [107., 840.], 0.081, [3.7, 318., 0.]);
            self.bank
                .air(Local(self.foot), [433., 2110.], 0.04, [9., 360., 36.]);
            self.steps = 0.;
        }
        if flags & EVENT_IMPACT != 0 {
            if let Some((p, speed)) = s.emitters.impact {
                let g = 0.36 + 0.74 * smooth(3.7, 16., speed);
                self.play_at(Cue::Impact, p, g);
                if flags & EVENT_PICKUP != 0 {
                    self.bank
                        .tone(World(p, 12.), [1111., 1108.], 0.064, [0.8, 471., 0.]);
                }
            } else {
                self.instrument(Cue::Impact, Local(0.), 1.);
            }
        }
        if flags & EVENT_SPLASH != 0 {
            if let Some((p, strength)) = s.emitters.splash {
                self.play_at(Cue::Splash, p, strength);
            } else {
                self.instrument(Cue::Splash, Local(0.), 1.);
            }
        }
        if s.grounded {
            if self.fall > 2.7 && !s.wet {
                self.step(s, 1.12 + 0.6 * smooth(3., 11., self.fall));
                self.steps = 0.;
            }
            self.fall = 0.;
        } else if s.flying || s.wet {
            self.fall = 0.;
        } else {
            self.fall = (-s.velocity.y).max(0.);
        }
    }

    /// The control clock is independent of audio buffer sizes.
    pub(super) fn control(&mut self, s: &SoundState, dt: f32) {
        self.steps += (s.stride * 0.51).min(3.72) * dt;
        if self.steps >= 1. {
            self.steps -= 1.;
            self.step(s, 0.56 + 0.61 * smooth(0., 8., s.stride));
        }
        self.arch -= dt;
        self.beacon -= dt;
        self.cloth -= dt;
        if self.arch <= 0. && s.gate > 0.068 && !s.completed {
            let at = s.emitters.arch.map_or(Local(s.pan), |p| World(p, 19.));
            let g = if s.ready { 1. } else { 0.49 } * s.gate.sqrt();
            let f = if s.ready { 146.83 } else { 110. };
            self.bank
                .tone(at, [f * 0.96, f], 0.048 * g, [98., 2310., 0.]);
            self.bank
                .tone(at, [f * 2.; 2], 0.024 * g, [79., 1850., 39.]);
            self.bank
                .air(at, [145., 1200.], 0.016 * g, [76., 1720., 130.]);
            self.arch = if s.ready {
                3.8
            } else {
                self.rng.range(5.5, 8.5)
            };
        }
        if self.beacon <= 0. && !s.completed {
            if let Some(p) = s.emitters.beacon {
                let radius = if s.course { 18. } else { 10. };
                if (p - s.listener.position).len2() < radius * radius {
                    self.play_at(Cue::Beacon, p, if s.course { 0.64 } else { 0.78 });
                    self.beacon = self.rng.range(4.7, 7.8);
                }
            }
        }
        if self.cloth <= 0. && s.breeze > 0.12 {
            if let Some(p) = s.emitters.flag {
                if (p - s.listener.position).len2() < 17. * 17. {
                    for i in 0..3 {
                        let t = i as f32 * self.rng.range(64., 104.);
                        let g = self.rng.range(0.024, 0.057) * s.breeze;
                        self.bank
                            .air(World(p, 5.), [285., 1970.], g, [2.7, 213., t]);
                    }
                    self.cloth = self.rng.range(2.3, 6.4);
                }
            }
        }
    }
}
