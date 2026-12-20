//! Optional camera-aware precipitation, moving clouds and road wetness.
//!
//! The renderer owns one [Weather] controller. By default it reads the
//! original level settings. [Weather::transition] overrides those settings
//! without changing the level or restarting the simulation clock.

use crate::{
    math::{mix, V3},
    scene::{field, Settings},
};

#[cfg(test)]
mod tests;

/// Independent normalized controls and a horizontal wind vector in metres
/// per second. A dry surface can receive rain and stay dry until the game
/// increases wetness. Conversely the road can stay wet after rain stops.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Conditions {
    pub rain: f32,
    pub wetness: f32,
    pub clouds: f32,
    pub mist: f32,
    /// World X and world Z velocity, each in -32..=32 m/s.
    pub wind: [f32; 2],
}

fn finite(x: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        0.
    }
}

impl Conditions {
    pub const CLEAR: Self = Self {
        rain: 0.,
        wetness: 0.,
        clouds: 0.,
        mist: 0.,
        wind: [0.; 2],
    };

    /// Wet film mode in SCWORLD v1 stores rain intensity in MOTES.
    /// Lakes and dust motes keep their original interpretation.
    pub fn from_settings(s: &Settings) -> Self {
        let wind = finite(s[field::WIND]);
        let mut out = Self {
            wind: [wind * 0.62, wind * 0.18],
            ..Self::CLEAR
        };
        let mode = finite(s[field::WATER_ON]);
        if mode > 1.5 && !(cfg!(feature = "ocean") && mode > 2.5) {
            out.rain = (finite(s[field::MOTES]) * 0.5).clamp(0., 1.);
            out.wetness = 1.;
            out.clouds = 0.24 + 0.64 * out.rain;
            out.mist = 0.08 + 0.56 * out.rain;
        }
        out.sanitized()
    }

    pub fn sanitized(self) -> Self {
        Self {
            rain: finite(self.rain).clamp(0., 1.),
            wetness: finite(self.wetness).clamp(0., 1.),
            clouds: finite(self.clouds).clamp(0., 1.),
            mist: finite(self.mist).clamp(0., 1.),
            wind: self.wind.map(|w| finite(w).clamp(-32., 32.)),
        }
    }

    fn lerp(self, target: Self, t: f32) -> Self {
        Self {
            rain: mix(self.rain, target.rain, t),
            wetness: mix(self.wetness, target.wetness, t),
            clouds: mix(self.clouds, target.clouds, t),
            mist: mix(self.mist, target.mist, t),
            wind: std::array::from_fn(|i| mix(self.wind[i], target.wind[i], t)),
        }
    }
}

/// Four std140 vec4 fields and 128 tile masks shared between shader stages.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Uniforms {
    /// Rain intensity, road wetness, cloud fraction and ground mist.
    pub weather: [f32; 4],
    /// Wind velocity XZ and accumulated rain displacement XZ, modulo 128 m.
    pub weather_wind: [f32; 4],
    /// Cloud travel XZ, periodic clock, then either streak gain or the
    /// optional packed strike. Storm shaders recover gain from quality.
    pub weather_flow: [f32; 4],
    /// Camera velocity XYZ and valid time since the previous frame.
    pub weather_motion: [f32; 4],
    /// Local mist volumes intersecting each of the 16 × 8 view tiles.
    pub mist_lights: [[u32; 16]; 8],
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sample {
    pub uniforms: Uniforms,
    /// 0 = dry, 1 = regular water, 2 = wet film.
    pub water: f32,
    /// A rain draw replaces ambient motes. None preserves the usual motes.
    pub rain_particles: Option<usize>,
}

#[derive(Clone, Copy, Debug)]
struct Blend {
    from: Conditions,
    to: Conditions,
    elapsed: f64,
    duration: f64,
}

impl Blend {
    // Integral of smoothstep(0, duration, t), including any time past
    // the end of the fade. This avoids frame-rate dependent wind drift.
    fn primitive(&self, t: f64) -> f64 {
        if t >= self.duration {
            return t - 0.5 * self.duration;
        }
        let x = t / self.duration;
        t * x * x * (1. - 0.5 * x)
    }

    fn advance(&mut self, dt: f64) -> (Conditions, [f64; 2]) {
        let t = self.elapsed + dt;
        let area = self.primitive(t) - self.primitive(self.elapsed);
        let travel = std::array::from_fn(|i| {
            f64::from(self.from.wind[i]) * (dt - area) + f64::from(self.to.wind[i]) * area
        });
        self.elapsed = t;
        if t >= self.duration {
            return (self.to, travel);
        }
        let x = t / self.duration;
        (
            self.from.lerp(self.to, (x * x * (3. - 2. * x)) as f32),
            travel,
        )
    }
}

/// Per-view control, advection and camera history. No per-drop CPU state.
#[derive(Clone, Debug, Default)]
pub struct Weather {
    current: Conditions,
    manual: bool,
    blend: Option<Blend>,
    previous: Option<(f32, V3)>,
    wind_travel: [f64; 2],
    #[cfg(feature = "storm_sky")]
    lightning: u32,
}

impl Weather {
    /// Create a controller whose initial values already match the level.
    pub fn from_settings(s: &Settings) -> Self {
        Self {
            current: Conditions::from_settings(s),
            ..Self::default()
        }
    }

    /// Keep a scene-following controller in sync between draws. Explicit
    /// control is unaffected by edits to the underlying level.
    pub fn sync_scene(&mut self, s: &Settings) {
        if !self.manual {
            self.current = Conditions::from_settings(s);
        }
    }

    /// Forget the prior view and restart the weather clock. Preserve
    /// explicit conditions and restart an in-progress fade at its origin.
    pub fn rewind(&mut self) {
        self.wind_travel = [0.; 2];
        self.previous = None;
        if let Some(blend) = &mut self.blend {
            self.current = blend.from;
            blend.elapsed = 0.;
        }
    }

    /// Display a scripted bolt. Azimuth in degrees from -Z toward +X.
    /// The caller sets its age in seconds for each frame, so seeking and
    /// pausing give a reproducible result. A zero strength clears it.
    #[cfg(feature = "storm_sky")]
    pub fn set_lightning(&mut self, azimuth: f32, age: f32, strength: f32) {
        self.lightning = 0;
        if !azimuth.is_finite() || !(0.0..1.2).contains(&age) || !strength.is_finite() {
            return;
        }
        // Exactly representable as f32. 12 bits of heading, 7 bits of
        // centiseconds and 5 bits of energy. No growth of the frame block.
        let power = (strength.clamp(0., 1.) * 31.).round() as u32;
        if power != 0 {
            let yaw = (azimuth.rem_euclid(360.) * (4096. / 360.)).round() as u32;
            let tick = (age * 100.).round() as u32;
            self.lightning = (power << 19) | (tick << 12) | (yaw & 4095);
        }
    }

    /// Applied conditions at the last draw, or immediately after [Self::set].
    pub fn current(&self) -> Conditions {
        self.current
    }

    /// Apply a new state at the current simulation time.
    pub fn set(&mut self, target: Conditions) {
        self.current = target.sanitized();
        self.manual = true;
        self.blend = None;
    }

    /// Ease from the currently displayed state. Retargeting mid-fade
    /// starts from that intermediate value. A nonpositive duration snaps.
    pub fn transition(&mut self, target: Conditions, seconds: f32) {
        if finite(seconds) <= 0. {
            self.set(target);
            return;
        }
        self.manual = true;
        self.blend = Some(Blend {
            from: self.current,
            to: target.sanitized(),
            elapsed: 0.,
            duration: f64::from(seconds),
        });
    }

    /// Resume reading the level's wet-road, mote and wind fields next frame.
    pub fn follow_scene(&mut self) {
        self.manual = false;
        self.blend = None;
    }

    /// Sample once per rendered frame. Time is simulation time in seconds.
    /// Reset suppresses motion from the previous view, e.g. on a camera cut.
    /// Pausing, skipping a frame or changing quality never restarts the rain.
    pub fn sample(
        &mut self,
        s: &Settings,
        time: f32,
        eye: V3,
        quality: u32,
        reset: bool,
    ) -> Sample {
        let now = if time.is_finite() {
            time
        } else {
            self.previous.map_or(0., |p| p.0)
        };
        let dt = self
            .previous
            .map_or(0., |p| f64::from(now) - f64::from(p.0));
        self.sync_scene(s);
        if dt < 0. {
            self.rewind();
        }
        if self.previous.is_none() {
            self.wind_travel = self.current.wind.map(|w| f64::from(w) * f64::from(now));
        } else {
            let travel = if let Some(blend) = &mut self.blend {
                let (state, travel) = blend.advance(dt);
                self.current = state;
                if blend.elapsed >= blend.duration {
                    self.blend = None;
                }
                travel
            } else {
                self.current.wind.map(|w| f64::from(w) * dt)
            };
            for (p, step) in self.wind_travel.iter_mut().zip(travel) {
                *p += step;
            }
        }
        // Wrapping by a common multiple of every spatial period keeps
        // motion smooth even after hours of driving.
        self.wind_travel = self.wind_travel.map(|d| d.rem_euclid(4096.));
        let [dx, dz] = self.wind_travel;
        let mut motion = [0.; 4];
        if let Some((_, last)) = self.previous {
            if !reset && (1.0e-5..=0.1).contains(&dt) {
                let velocity = (eye - last) / dt as f32;
                if velocity.len2() < 140. * 140. {
                    motion = velocity.with(dt as f32);
                }
            }
        }
        self.previous = Some((now, eye));

        let Conditions {
            rain,
            wetness,
            clouds,
            mist,
            wind,
        } = self.current;
        let q = quality.min(3) as usize;
        let mode = finite(s[field::WATER_ON]);
        let ocean = cfg!(feature = "ocean") && mode > 2.5;
        let lake = mode > 0.5 && mode <= 1.5;
        let water = if ocean {
            3.
        } else if lake {
            1.
        } else if wetness > 0. {
            2.
        } else {
            0.
        };
        // Use the same ID prefix across qualities and intensity changes.
        // Drizzle reduces both drop count and the energy of each streak.
        let rain_particles = if rain > 0. || (!ocean && (mode > 1.5 || water > 1.5)) {
            let limit = [3200., 8400., 16800., 26400.][q];
            Some((limit * rain.sqrt()).ceil() as usize)
        } else {
            None
        };
        #[cfg(feature = "storm_sky")]
        let auxiliary = self.lightning as f32;
        #[cfg(not(feature = "storm_sky"))]
        let auxiliary = [1.85, 1.28, 1., 0.81][q];
        Sample {
            water,
            rain_particles,
            uniforms: Uniforms {
                weather: [rain, wetness, clouds, mist],
                // Travel per wrap is 96, 128 and 192 metres for the three
                // wind factors, all multiples of the corresponding band size.
                weather_wind: [wind[0], wind[1], (dx % 128.) as f32, (dz % 128.) as f32],
                weather_flow: [
                    ((3. * dx) % 4096.) as f32,
                    ((3. * dz) % 4096.) as f32,
                    now.rem_euclid(128.),
                    auxiliary,
                ],
                weather_motion: motion,
                mist_lights: [[0; 16]; 8],
            },
        }
    }
}

/// Bound the lit mist lobes more tightly than point lights themselves.
/// Each ellipsoid lies inside the parent light sphere. Test its support on
/// both sides of each tile, in the same camera-relative frame as the shader.
pub(crate) fn bin_mist(frame: &mut crate::gpu::Frame) {
    use crate::math::{mix, smooth, v};
    frame.weather.mist_lights = [[0; 16]; 8];
    if frame.weather.weather[3] <= 0. || frame.options[0] < 1. {
        return;
    }
    let eye = V3::from(&frame.eye);
    let clip = frame.clip;
    let forward = V3::from(&clip.row(3));
    let axis = [V3::from(&clip.row(0)), V3::from(&clip.row(1))];
    for (i, l) in frame
        .lights
        .iter()
        .enumerate()
        .take(frame.options[2] as usize)
    {
        let light = V3::from(&l.pos_radius);
        let range = l.pos_radius[3];
        let high = smooth(1.25, 5.6, light.y - frame.lake[0]);
        let mut delta = light - eye;
        delta.y -= high * (range * 0.14).min(1.8);
        let r = (range * 0.29).min(4.2) + 0.005;
        let extent = v(r, r / mix(2.42, 0.51, high), r);
        if forward.dot(delta) < -(forward * extent).len() {
            continue;
        }
        let mut spans = [0u32; 2];
        for (k, size) in [16, 8].into_iter().enumerate() {
            let mut inside = false;
            for j in 0..=size {
                let edge = axis[k] - forward * (2. * j as f32 / size as f32 - 1.);
                let d = edge.dot(delta);
                let support = (edge * extent).len();
                if inside && d <= support {
                    spans[k] |= 1 << (j - 1);
                }
                inside = d >= -support;
            }
        }
        let [xs, ys] = spans;
        let bit = 1 << i;
        for (y, row) in frame.weather.mist_lights.iter_mut().enumerate() {
            if ys & (1 << y) == 0 {
                continue;
            }
            let mut columns = xs;
            while columns != 0 {
                let x = columns.trailing_zeros() as usize;
                row[x] |= bit;
                columns &= columns - 1;
            }
        }
    }
}
