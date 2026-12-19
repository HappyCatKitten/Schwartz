//! Bounded pool of damped oscillators and band-limited noise bursts.
use super::{Listener, Walls};
use crate::{math::*, noise::Rng};

pub(super) fn pole(rate: f32, hz: f32) -> f32 {
    1. - (-TAU * hz / rate).exp()
}

#[derive(Clone, Copy, Default)]
pub(super) struct Band {
    low: f32,
    high: f32,
    filtered: f32,
    a: f32,
    b: f32,
    norm: f32,
}
impl Band {
    pub fn new(rate: f32, [lo, hi]: [f32; 2]) -> Self {
        let a = pole(rate, lo);
        let b = pole(rate, hi);
        // The extra high-cut pole tames the hiss of a simple difference
        // filter. Normalize by its white-noise variance at this sample rate.
        let low = a / (2. - a);
        let high = b / (2. - b);
        let common = a * b / (a + b - a * b);
        let covariance = (high - common) / (2. - b) - b * (common - low) / (a + b - a * b);
        let power = (2. * covariance - b * (low + high - 2. * common)) / (2. - b);
        Self {
            a,
            b,
            norm: 0.76 / power.max(1e-6).sqrt(),
            ..Self::default()
        }
    }
    #[inline]
    pub fn next(&mut self, noise: f32) -> f32 {
        self.low += self.a * (noise - self.low);
        self.high += self.b * (noise - self.high);
        self.filtered += self.b * (self.high - self.low - self.filtered);
        self.filtered * self.norm
    }
}

#[derive(Clone, Copy)]
pub(super) enum Source {
    Local(f32),
    World(V3, f32),
}
impl Source {
    fn spatial(self, ears: Listener, rate: f32, walls: &Walls) -> V3 {
        let (pan, gain, filter) = match self {
            Self::Local(pan) => (pan, 1., 1.),
            Self::World(p, radius) => {
                let d = p - ears.position;
                let d2 = d.len2();
                if !d2.is_finite() || d2 >= 64. * radius * radius {
                    return v(0., 0., 1.);
                }
                let dir = d / (d2 + 0.36).sqrt();
                let rear = saturate(-dir.dot(ears.forward));
                let dist = d2.sqrt();
                let r = dist / radius;
                let level = (1. - smooth(4., 8., r)) / (1. + r * r).sqrt();
                let transmission = walls.transmission(ears.position, p);
                let mut cutoff = 16500. / (1. + 0.065 * dist + 3.1 * rear * rear);
                // Diffuse low frequencies carry through walls more readily.
                // Keep distant or rear sources from getting brighter.
                cutoff = cutoff.min(365. + 16400. * transmission * transmission);
                (
                    dir.dot(ears.right),
                    level * (1. - 0.16 * rear) * transmission,
                    pole(rate, cutoff),
                )
            }
        };
        let bias = 0.46 * pan.clamp(-1., 1.);
        v(
            (0.5 - bias).sqrt() * gain,
            (0.5 + bias).sqrt() * gain,
            filter,
        )
    }
}

#[derive(Clone, Copy)]
enum Exciter {
    Osc {
        phase: f32,
        step: f32,
        end: f32,
        bend: f32,
    },
    Air(Band),
}
#[derive(Clone, Copy)]
struct Voice {
    source: Source,
    wave: Exciter,
    delay: u32,
    left: u32,
    level: f32,
    decay: f32,
    attack: f32,
    rise: f32,
    pan: V3,
    target: V3,
    air: f32,
}

const TABLE: usize = 1024;
const VOICES: usize = 48;

impl Voice {
    fn next(&mut self, sine: &[f32; TABLE + 1], rng: &mut Rng, follow: f32) -> [f32; 2] {
        if self.delay > 0 {
            self.delay -= 1;
            return [0.; 2];
        }
        self.left -= 1;
        let signal = match &mut self.wave {
            Exciter::Air(b) => b.next(2. * rng.unit() - 1.),
            Exciter::Osc {
                phase,
                step,
                end,
                bend,
            } => {
                let x = *phase * TABLE as f32;
                let i = x as usize;
                let y = mix(sine[i], sine[i + 1], x - i as f32);
                *phase += *step;
                if *phase >= 1. {
                    *phase -= 1.;
                }
                *step += (*end - *step) * *bend;
                y
            }
        };
        if self.attack == 1. {
            self.pan = self.target;
        }
        self.pan += (self.target - self.pan) * follow;
        self.attack = if self.attack < 1e-7 {
            0.
        } else {
            self.attack * self.rise
        };
        self.level *= self.decay;
        self.air += (signal - self.air) * self.pan.z;
        let y = self.air * self.level * (1. - self.attack);
        [y * self.pan.x, y * self.pan.y]
    }
}

pub(super) struct Bank {
    tones: [Voice; VOICES],
    count: usize,
    rate: f32,
    follow: f32,
    sine: [f32; TABLE + 1],
    rng: Rng,
    ears: Listener,
    walls: Walls,
    manual: bool,
    dirty: bool,
}
impl Bank {
    pub fn new(rate: f32) -> Self {
        let empty = Voice {
            source: Source::Local(0.),
            wave: Exciter::Air(Band::default()),
            delay: 0,
            left: 0,
            level: 0.,
            decay: 0.,
            attack: 0.,
            rise: 0.,
            pan: ZERO,
            target: ZERO,
            air: 0.,
        };
        Self {
            tones: [empty; VOICES],
            count: 0,
            rate,
            follow: pole(rate, 12.),
            sine: std::array::from_fn(|i| (TAU * i as f32 / TABLE as f32).sin()),
            rng: Rng(2516),
            ears: Listener::default(),
            walls: Walls::default(),
            manual: false,
            dirty: false,
        }
    }
    pub fn clear(&mut self) {
        self.count = 0;
    }
    pub fn set_walls(&mut self, walls: Option<Walls>) {
        self.manual = walls.is_some();
        if let Some(next) = walls {
            self.walls = next;
        }
        self.dirty = true;
    }
    pub fn listen(&mut self, ears: Listener, walls: &Walls) {
        if !self.manual && &self.walls != walls {
            self.walls = *walls;
            self.dirty = true;
        }
        if !self.dirty
            && self.ears.position == ears.position
            && self.ears.right == ears.right
            && self.ears.forward == ears.forward
        {
            return;
        }
        self.ears = ears;
        self.dirty = false;
        // A layered instrument often occupies several consecutive voices.
        // Reuse the same spatial result for its partials.
        let mut previous = None;
        for v in &mut self.tones[..self.count] {
            if let Source::World(p, r) = v.source {
                if let Some((q, s, target)) = previous {
                    if p == q && r == s {
                        v.target = target;
                        continue;
                    }
                }
                v.target = v.source.spatial(ears, self.rate, &self.walls);
                previous = Some((p, r, v.target));
            }
        }
    }
    // Time arguments are [attack, tail to -66 dB, onset delay], in ms.
    fn trigger(
        &mut self,
        source: Source,
        wave: Exciter,
        level: f32,
        [attack, tail, delay]: [f32; 3],
    ) {
        if level <= 0. || !level.is_finite() {
            return;
        }
        let i = if self.count < VOICES {
            self.count += 1;
            self.count - 1
        } else {
            // Prefer a fading tail over a fresh transient. Never grow the pool.
            let (i, quietest) = self
                .tones
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| a.level.total_cmp(&b.level))
                .unwrap();
            if quietest.level >= level {
                return;
            }
            i
        };
        let frames = self.rate * 0.001;
        let target = source.spatial(self.ears, self.rate, &self.walls);
        self.tones[i] = Voice {
            source,
            wave,
            level,
            target,
            pan: target,
            air: 0.,
            delay: (delay * frames).round() as u32,
            left: (tail * frames).round() as u32,
            decay: (-7.6 / (tail * frames)).exp(),
            attack: 1.,
            rise: (-1. / (attack * frames)).exp(),
        };
    }
    pub fn tone(&mut self, source: Source, [start, end]: [f32; 2], level: f32, time: [f32; 3]) {
        let step = (start / self.rate).min(0.45);
        let end = (end / self.rate).min(0.45);
        let bend = 1. - (-10000. / (self.rate * time[1])).exp();
        self.trigger(
            source,
            Exciter::Osc {
                phase: 0.,
                step,
                end,
                bend,
            },
            level,
            time,
        )
    }
    pub fn air(&mut self, source: Source, band: [f32; 2], level: f32, time: [f32; 3]) {
        self.trigger(
            source,
            Exciter::Air(Band::new(self.rate, band)),
            level,
            time,
        )
    }
    pub fn next(&mut self) -> [f32; 2] {
        let mut out = [0.; 2];
        let mut i = 0;
        while i < self.count {
            let voice = &mut self.tones[i];
            let [l, r] = voice.next(&self.sine, &mut self.rng, self.follow);
            out[0] += l;
            out[1] += r;
            if voice.left == 0 {
                self.count -= 1;
                self.tones[i] = self.tones[self.count];
            } else {
                i += 1;
            }
        }
        out
    }
}

/// Four unequal damped paths, scattered back through a Householder reflection.
pub(super) struct Reflections {
    lines: [Vec<f32>; 4],
    heads: [usize; 4],
    damped: [f32; 4],
    tone: f32,
}
impl Reflections {
    pub fn new(rate: f32) -> Self {
        Self {
            lines: [0.0311, 0.0437, 0.0593, 0.0781].map(|s| vec![0.; (s * rate).round() as usize]),
            heads: [0; 4],
            damped: [0.; 4],
            tone: pole(rate, 3200.),
        }
    }
    pub fn clear(&mut self) {
        for line in &mut self.lines {
            line.fill(0.);
        }
        self.damped = [0.; 4];
    }
    pub fn next(&mut self, [l, r]: [f32; 2]) -> [f32; 2] {
        let mut sum = 0.;
        for ((line, &head), d) in self.lines.iter().zip(&self.heads).zip(&mut self.damped) {
            *d += self.tone * (line[head] - *d);
            if d.abs() < 1e-12 {
                *d = 0.;
            }
            sum += *d;
        }
        for (i, input) in [r, l, -l, r].into_iter().enumerate() {
            let line = &mut self.lines[i];
            let head = &mut self.heads[i];
            line[*head] = input + 0.52 * (0.5 * sum - self.damped[i]);
            *head += 1;
            if *head == line.len() {
                *head = 0;
            }
        }
        let [a, b, c, d] = self.damped;
        [a + 0.66 * c + 0.29 * d, b + 0.66 * d - 0.29 * c]
    }
}
