//! Two crossing Gerstner trains in metres (Y up). The sample point is
//! Eulerian: it is the requested horizontal location, not the particle's
//! undisturbed position. Physics and graphics share the same parameters.
use crate::math::{v, V3};
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wave {
    /// Phase direction in XZ. The positive time convention travels against it.
    pub direction: [f32; 2],
    pub amplitude: f32,
    pub wavelength: f32,
    /// Angular frequency, radians per second.
    pub speed: f32,
    /// Horizontal excursion as a fraction of vertical amplitude.
    pub steepness: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swell {
    /// Global multiplier on the two trains' amplitudes.
    pub amplitude: f32,
    /// Additional rotation in radians, positive from +X towards +Z.
    pub direction: f32,
    /// Global multiplier on both angular frequencies.
    pub speed: f32,
    pub waves: [Wave; 2],
}

impl Default for Swell {
    fn default() -> Self {
        Self {
            amplitude: 1.,
            direction: 0.,
            speed: 1.,
            waves: [
                Wave {
                    direction: [1., 0.1],
                    amplitude: 0.6,
                    wavelength: 30.,
                    speed: 0.7,
                    steepness: 0.18,
                },
                Wave {
                    direction: [0.3, 0.96],
                    amplitude: 0.3,
                    wavelength: 15.,
                    speed: 1.,
                    steepness: 0.12,
                },
            ],
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Sample {
    /// Relative to the still-water level.
    pub height: f32,
    /// Parametric slope normal used by the source surface.
    pub normal: V3,
    /// From the undisturbed point to the moving particle, including height.
    pub displacement: V3,
    /// Lagrangian velocity of the particle at this position, in m/s.
    pub velocity: V3,
    /// Fractional area lost to horizontal compression. Negative in troughs.
    pub compression: f32,
}

#[derive(Clone, Copy, Debug)]
struct Train {
    dx: f32,
    dz: f32,
    k: f32,
    a: f32,
    q: f32,
    omega: f32,
    phase: f32,
}

/// A reusable simulation instant for many hull or buoy sample points.
#[derive(Clone, Copy, Debug)]
pub struct Field([Train; 2]);

impl Swell {
    /// The sum of horizontal strains stays below one everywhere, so the
    /// surface cannot fold. Bound total slope for the real-time ray marcher.
    pub fn valid(&self) -> bool {
        if !(0.0..=8.).contains(&self.amplitude)
            || !(0.0..=8.).contains(&self.speed)
            || !(-1e4..=1e4).contains(&self.direction)
        {
            return false;
        }
        let mut strain = 0.;
        let mut slope = 0.;
        for w in self.waves {
            let [x, z] = w.direction;
            let a = w.amplitude * self.amplitude;
            if !(1e-10..=1e10).contains(&(x * x + z * z))
                || !(0.0..=4.095).contains(&a)
                || !(0.0..=8.).contains(&w.amplitude)
                || !(2.0..=163.82).contains(&w.wavelength)
                || !(0.0..=12.).contains(&w.speed)
                || !(0.0..=1.).contains(&w.steepness)
            {
                return false;
            }
            slope += TAU * a / w.wavelength;
            strain += TAU * a * w.steepness / w.wavelength;
        }
        slope <= 1.0 && strain <= 0.44
    }

    /// Prepare all time-dependent terms once. Validate user presets first.
    pub fn at(&self, seconds: f32) -> Field {
        let (s, c) = self.direction.sin_cos();
        Field(self.waves.map(|w| {
            let [x, z] = w.direction;
            let inv = 1. / (x * x + z * z).sqrt().max(1e-12);
            let omega = w.speed * self.speed;
            let phase =
                ((omega as f64) * (seconds as f64)).rem_euclid(std::f64::consts::TAU) as f32;
            Train {
                dx: (c * x - s * z) * inv,
                dz: (s * x + c * z) * inv,
                k: TAU / w.wavelength,
                a: self.amplitude * w.amplitude,
                q: w.steepness,
                omega,
                phase,
            }
        }))
    }

    pub fn sample(&self, x: f32, z: f32, seconds: f32) -> Sample {
        self.at(seconds).sample(x, z)
    }
}

impl Field {
    /// Follow the particle that was at XZ on the undisturbed plane.
    pub fn particle(&self, x: f32, z: f32) -> Sample {
        self.evaluate(x, z, 0)
    }

    /// Find the particle now under the requested world-space XZ.
    pub fn sample(&self, x: f32, z: f32) -> Sample {
        self.evaluate(x, z, 4)
    }

    fn evaluate(&self, x: f32, z: f32, iterations: u32) -> Sample {
        // Newton on the horizontal displacement only. The Jacobian also
        // supplies a local compression signal for crest foam.
        let mut u = 0.;
        let mut w = 0.;
        for i in 0..=iterations {
            let (mut ex, mut ez) = (u, w);
            let (mut xx, mut xz, mut zz) = (1., 0., 1.);
            let mut height = 0.;
            let (mut gx, mut gz) = (0., 0.);
            let mut velocity = v(0., 0., 0.);
            for t in self.0 {
                let phase = t.k * (t.dx * (x + u) + t.dz * (z + w)) + t.phase;
                let (s, c) = phase.sin_cos();
                let (rise, run) = (s * t.a, c * t.a);
                height += rise;
                ex += t.dx * t.q * run;
                ez += t.dz * t.q * run;
                let strain = t.k * t.q * rise;
                xx -= t.dx * t.dx * strain;
                xz -= t.dx * t.dz * strain;
                zz -= t.dz * t.dz * strain;
                gx += t.dx * t.k * run;
                gz += t.dz * t.k * run;
                velocity += v(-t.dx * t.q * rise, run, -t.dz * t.q * rise) * t.omega;
            }
            let det = xx * zz - xz * xz;
            if i == iterations || ex * ex + ez * ez < 1e-12 {
                return Sample {
                    height,
                    normal: v(-gx, 1., -gz).norm(),
                    displacement: v(ex - u, height, ez - w),
                    velocity,
                    compression: 1. - det,
                };
            }
            u -= (zz * ex - xz * ez) / det;
            w -= (xx * ez - xz * ex) / det;
        }
        unreachable!()
    }
}

// One std140 uvec4. Per train: heading and phase are each 16-bit turns.
// The other word holds 13 bits of wavelength in 2 cm steps, 12 bits of
// amplitude in mm and 7 bits of steepness in percent. A zero wavelength
// marks the original ocean, so a zero-amplitude flat preset is valid.
pub(crate) fn uniforms(
    state: Option<(Swell, f32, [f32; 3])>,
    clock: f32,
    eye: V3,
    mut lake: [f32; 4],
) -> ([f32; 4], [u32; 4]) {
    let Some((swell, time, [foam, roughness, clarity])) = state.filter(|_| lake[2] > 2.5) else {
        return (lake, [0; 4]);
    };
    let seconds = if time < 0. { clock } else { time };
    let field = swell.at(seconds);
    let mut packed = [0; 4];
    let turn = |theta: f32| ((theta.rem_euclid(TAU) * (65536. / TAU)).round() as u32) & 0xffff;
    for (i, t) in field.0.iter().enumerate() {
        // Anchor the phase at the eye before quantizing the heading.
        // This keeps local buoyancy aligned even far from world zero.
        let phase = t.phase + t.k * (t.dx * eye.x + t.dz * eye.z);
        packed[i] = turn(t.dz.atan2(t.dx)) | (turn(phase) << 16);
        packed[i + 2] = (swell.waves[i].wavelength * 50.).round() as u32
            | (((t.a * 1000.).round() as u32) << 13)
            | (((t.q * 100.).round() as u32) << 25);
    }
    // The old sine gain is unused by this shader. Reuse it for the
    // short-wave clock, even when the game overrides simulation time.
    lake[1] = seconds * swell.speed;
    // The integer ocean mode has 21 spare low mantissa bits. Three
    // seven-bit material controls keep it in [3,3.5) on both backends.
    let material = (foam * 50.).round() as u32
        | (((roughness * 100.).round() as u32) << 7)
        | (((clarity * 100.).round() as u32) << 14);
    lake[2] = 3. + (material as f32) * (1. / 4194304.);
    if eye.y < lake[0] + field.sample(eye.x, eye.z).height {
        lake[3] = -1.;
    }
    (lake, packed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{Y, ZERO};

    #[test]
    fn analytic_source_matches_particles_and_inverse_world_positions() {
        let s = Swell::default();
        for i in -48..=48 {
            let time = (i + 48) as f32 * 0.297;
            let (x, z) = (i as f32 * 1.52, i as f32 * -0.81);
            let mut displacement = ZERO;
            let mut slope = Y;
            let mut velocity = ZERO;
            for (dx, dz, a, len, omega, q) in [
                (1., 0.1, 0.6, 30., 0.7, 0.18),
                (0.3, 0.96, 0.3, 15., 1., 0.12),
            ] {
                let d = v(dx, 0., dz).norm();
                let k = TAU / len;
                let phi = k * d.dot(v(x, 0., z)) + omega * time;
                displacement += (Y * phi.sin() + d * (q * phi.cos())) * a;
                slope -= d * (k * a * phi.cos());
                velocity += (Y * phi.cos() - d * (q * phi.sin())) * (omega * a);
            }
            let w = s.at(time);
            for p in [
                w.particle(x, z),
                w.sample(x + displacement.x, z + displacement.z),
            ] {
                assert!((p.height - displacement.y).abs() < 4e-6);
                assert!((p.normal - slope.norm()).len() < 2e-6);
                assert!((p.displacement - displacement).len() < 4e-6);
                assert!((p.velocity - velocity).len() < 3e-6);
            }
            let delta = s.at(time + 0.002).particle(x, z).displacement
                - s.at(time - 0.002).particle(x, z).displacement;
            assert!((delta / 0.004 - velocity).len() < 0.001);
        }
    }

    #[test]
    fn flat_rotated_stopped_and_high_strain_presets() {
        let mut s = Swell {
            amplitude: 0.,
            ..Swell::default()
        };
        let p = s.sample(1., -5., 0.);
        assert_eq!(
            (p.height, p.normal, p.velocity, p.compression),
            (0., Y, ZERO, 0.)
        );
        s.amplitude = 1.;
        s.speed = 0.;
        s.direction = 0.5;
        let p = s.sample(1., 2., 4.);
        assert_eq!(p.velocity, ZERO);
        assert_eq!(p.height, s.sample(1., 2., 12.).height);
        assert!(
            (p.height
                - Swell::default()
                    .sample(
                        0.5_f32.cos() + 2. * 0.5_f32.sin(),
                        2. * 0.5_f32.cos() - 0.5_f32.sin(),
                        0.
                    )
                    .height)
                .abs()
                < 2e-6
        );
        for w in &mut s.waves {
            w.steepness = 0.46;
        }
        s.amplitude = 3.8;
        assert!(s.valid());
        for i in -100..=100 {
            let x = i as f32 * 0.29;
            let f = s.at(2.);
            let p = f.particle(x, x);
            let r = f.sample(x + p.displacement.x, x + p.displacement.z);
            assert!((p.height - r.height).abs() < 1e-5);
        }
        s.waves[0].steepness = 0.9;
        assert!(!s.valid());
        s.waves[0].direction = [f32::NAN, 0.];
        assert!(!s.valid());
    }

    #[test]
    fn uniforms_preserve_legacy_water_and_track_local_immersion() {
        let lake = [4., 1., 3., 1.];
        let sea = Some((Swell::default(), 0., [1., 0.15, 0.75]));
        let high = v(3., 4.1, 3.);
        let low = v(-3., 3.9, -3.);
        assert_eq!(uniforms(None, 1., high, lake), (lake, [0; 4]));
        assert_eq!(uniforms(sea, 1., high, [0.; 4]), ([0.; 4], [0; 4]));
        let (below, packed) = uniforms(sea, 1., high, lake);
        assert_eq!(below[3], -1.);
        assert_eq!(below[1], 0.);
        assert_eq!(
            ((below[2] - 3.) * 4194304.) as u32,
            50 | (15 << 7) | (75 << 14)
        );
        assert_eq!(packed[2], 1500 | (600 << 13) | (18 << 25));
        assert_eq!(packed[3], 750 | (300 << 13) | (12 << 25));
        assert_eq!(uniforms(sea, 1., low, lake).0[3], 1.);
    }
}
