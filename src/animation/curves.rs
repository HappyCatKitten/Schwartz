//! GLB channels have independent time domains and interpolation modes.
//! Keep the authored curves instead of baking a dense common frame rate.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Interpolation {
    Step,
    Linear,
    Cubic,
}

pub(crate) struct Curve {
    pub times: Vec<f32>,
    pub values: Vec<[f32; 4]>,
    pub mode: Interpolation,
}

#[derive(Default)]
pub(crate) struct Channels {
    pub translation: Option<Curve>,
    pub rotation: Option<Curve>,
    pub scale: Option<Curve>,
}

fn quaternion(v: [f32; 4]) -> Quat {
    let n = V3::from(&v);
    let inv = (n.len2() + v[3] * v[3]).sqrt().recip();
    Quat {
        xyz: n * inv,
        w: v[3] * inv,
    }
}

impl Curve {
    fn at(&self, index: usize) -> [f32; 4] {
        self.values[if self.mode == Interpolation::Cubic {
            index * 3 + 1
        } else {
            index
        }]
    }

    fn sample(&self, t: f32, rotation: bool) -> [f32; 4] {
        let hi = self.times.partition_point(|&key| key <= t);
        if hi == 0 {
            return self.at(0);
        }
        let lo = hi - 1;
        let a = self.at(lo);
        if hi == self.times.len() || t == self.times[lo] || self.mode == Interpolation::Step {
            return a;
        }
        let b = self.at(hi);
        let width = self.times[hi] - self.times[lo];
        let u = (t - self.times[lo]) / width;
        if self.mode == Interpolation::Linear {
            if rotation {
                let key = |v| Transform {
                    rotation: quaternion(v),
                    ..Transform::default()
                };
                let q = key(a).blend(key(b), u).rotation;
                return q.xyz.with(q.w);
            }
            return std::array::from_fn(|i| a[i] * (1. - u) + b[i] * u);
        }
        let u2 = u * u;
        let u3 = u2 * u;
        let m = self.values[lo * 3 + 2];
        let n = self.values[hi * 3];
        let result = std::array::from_fn(|i| {
            (2. * u3 - 3. * u2 + 1.) * a[i]
                + (u3 - 2. * u2 + u) * width * m[i]
                + (-2. * u3 + 3. * u2) * b[i]
                + (u3 - u2) * width * n[i]
        });
        // A degenerate authored quaternion spline can cross the origin.
        // Fall back to the nearer endpoint instead of generating a NaN.
        if rotation && result.iter().map(|x| x * x).sum::<f32>() < 1e-16 {
            if u < 0.5 {
                a
            } else {
                b
            }
        } else {
            result
        }
    }
}

impl Channels {
    pub(super) fn sample(&self, mut tr: Transform, t: f32) -> Transform {
        if let Some(curve) = &self.translation {
            tr.translation = V3::from(&curve.sample(t, false));
        }
        if let Some(curve) = &self.rotation {
            tr.rotation = quaternion(curve.sample(t, true));
        }
        if let Some(curve) = &self.scale {
            tr.scale = V3::from(&curve.sample(t, false));
        }
        tr
    }
}

impl Skeleton {
    /// Override the derived bind matrices only for imported data. The
    /// importer owns the rig exclusively until after this call.
    pub(crate) fn import_binds(&mut self, matrices: &[M4]) -> Result<(), String> {
        let bones = Arc::get_mut(&mut self.0).ok_or("cannot modify a shared skeleton")?;
        if matrices.len() != bones.len() {
            return Err("bind matrix count mismatch".into());
        }
        for (bone, &m) in bones.iter_mut().zip(matrices) {
            if m.row(3) != [0., 0., 0., 1.] || !m.0.iter().all(|n| n.is_finite()) {
                return Err("invalid inverse bind matrix".into());
            }
            normal_matrix(m)?;
            bone.inverse_bind = m;
        }
        Ok(())
    }

    pub(crate) fn imported_clip(&self, duration: f32, channels: Vec<Channels>) -> Clip {
        Clip {
            rig: self.clone(),
            duration,
            playback: Playback::Once,
            channels: Vec::new(),
            curves: Some(channels),
        }
    }
}
