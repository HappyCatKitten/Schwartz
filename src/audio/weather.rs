//! Diffuse stereo wind and a separate, shoreline-biased wash.
use super::{
    dsp::{pole, Band},
    SoundState,
};
use crate::{math::*, noise::Rng};

struct Drift {
    a: f32,
    b: f32,
    phase: f32,
    step: f32,
}
impl Drift {
    fn new(start: f32) -> Self {
        Self {
            a: start,
            b: start,
            phase: 1.,
            step: 0.,
        }
    }
    fn next(&mut self, rng: &mut Rng, period: f32) -> f32 {
        if self.phase >= 1. {
            self.a = self.b;
            self.b = rng.unit();
            self.phase -= 1.;
            self.step = 1. / (period * rng.range(0.55, 1.45));
        }
        let t = self.phase;
        self.phase += self.step;
        mix(self.a, self.b, t * t * (3. - 2. * t))
    }
}
pub(super) struct Weather {
    rate: f32,
    rng: Rng,
    wind: [[Band; 2]; 2],
    lake: [[Band; 2]; 2],
    gust: Drift,
    leaves: Drift,
    wave: Drift,
    levels: [f32; 5],
    target: [f32; 5],
    follow: f32,
}
impl Weather {
    pub fn new(rate: f32) -> Self {
        Self {
            rate,
            rng: Rng(846),
            wind: [[Band::new(rate, [45., 260.]), Band::new(rate, [360., 1950.])]; 2],
            lake: [[
                Band::new(rate, [110., 640.]),
                Band::new(rate, [770., 3300.]),
            ]; 2],
            gust: Drift::new(0.46),
            leaves: Drift::new(0.36),
            wave: Drift::new(0.2),
            levels: [0.; 5],
            target: [0.; 5],
            follow: pole(rate, 2.4),
        }
    }
    pub fn clear(&mut self) {
        self.levels = [0.; 5];
    }
    pub fn aim(&mut self, s: &SoundState) {
        let speed = s.velocity.len();
        let rush = if s.flying {
            smooth(1., 21., speed)
        } else {
            0.28 * smooth(4., 12., speed)
        };
        let side = s.velocity.dot(s.listener.right).clamp(-12., 12.) / 12.;
        self.target = [s.breeze, s.water, s.water_pan, rush, side];
    }
    pub fn next(&mut self) -> [f32; 2] {
        for (now, &goal) in self.levels.iter_mut().zip(&self.target) {
            *now += self.follow * (goal - *now);
            if now.abs() < 1e-10 {
                *now = 0.;
            }
        }
        let [wind, water, pan, rush, side] = self.levels;
        let gust = self.gust.next(&mut self.rng, self.rate * 2.9);
        let leaves = self.leaves.next(&mut self.rng, self.rate * 0.52);
        let crest = self.wave.next(&mut self.rng, self.rate * 1.6);
        let air = wind * (0.006 + 0.026 * gust * gust);
        let rustle = air * (0.11 + 0.39 * leaves);
        let wash = water * (0.005 + 0.024 * crest * crest);
        let shared = self.rng.range(-1., 1.);
        let mut out = [0.; 2];
        for (i, p) in [-1., 1.].into_iter().enumerate() {
            let w = 0.46 * shared + 0.77 * self.rng.range(-1., 1.);
            let wave = self.rng.range(-1., 1.);
            let pass = rush * (1. + p * 0.31 * side);
            let wind = self.wind[i][0].next(w) * (air + 0.029 * pass)
                + self.wind[i][1].next(w) * (rustle + pass * (0.009 + 0.011 * leaves));
            let lake =
                self.lake[i][0].next(wave) + self.lake[i][1].next(wave) * (0.13 + 0.48 * crest);
            out[i] = wind + lake * wash * (1. + p * 0.59 * pan);
        }
        out
    }
}
