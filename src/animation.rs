//! Joint hierarchies, time-based animation and CPU skinning. See docs/animation.md.
//! A skeleton owns immutable bind data. Each actor keeps a pose and skin, and
//! can share the clips and original vertices with other actors.
use crate::math::*;
use crate::mesh::Mesh;
use std::sync::Arc;

#[cfg(feature = "models")]
pub(crate) mod curves;

mod ik;
#[cfg(feature = "constraints")]
pub use ik::{FootContact, FootPlant};
#[cfg(feature = "constraints")]
mod ragdoll;
pub use ik::{Reach, TwoBone};
#[cfg(feature = "constraints")]
pub use ragdoll::{Articulation, Ragdoll, RagdollPart};

#[cfg(feature = "wildlife")]
mod flock;
#[cfg(feature = "wildlife")]
pub use flock::Flock;
#[cfg(test)]
mod tests;

/// Local to the parent joint. Scale, rotate, then translate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub translation: V3,
    pub rotation: Quat,
    pub scale: V3,
}
impl Default for Transform {
    fn default() -> Self {
        Self::at(ZERO)
    }
}
impl Transform {
    pub const fn at(translation: V3) -> Self {
        Self {
            translation,
            rotation: Quat::IDENTITY,
            scale: ONE,
        }
    }

    fn checked(mut self) -> Result<Self, String> {
        let q = &mut self.rotation;
        let d = q.xyz.len2() + q.w * q.w;
        if !self.translation.finite()
            || !self.scale.finite()
            || self.scale.min_component() <= 0.
            || !d.is_finite()
            || d < 1.0e-16
        {
            return Err("invalid transform or nonpositive joint scale".into());
        }
        let k = d.sqrt().recip();
        q.xyz *= k;
        q.w *= k;
        Ok(self)
    }
    /// Decompose an affine, unmirrored TRS matrix.
    pub fn from_matrix(m: M4) -> Result<Self, String> {
        if m.row(3) != [0., 0., 0., 1.] || !m.0.iter().all(|n| n.is_finite()) {
            return Err("expected a finite affine transform".into());
        }
        let (a, b, c) = (m.column(0), m.column(1), m.column(2));
        let scale = v(a.len(), b.len(), c.len());
        if !scale.finite() || scale.min_component() < 1e-8 {
            return Err("invalid scale in node matrix".into());
        }
        let (a, b, c) = (a / scale.x, b / scale.y, c / scale.z);
        if (a.cross(b) - c).len() > 1e-4 || a.dot(b).abs() > 1e-4 {
            return Err("a rig needs an unmirrored TRS matrix without shear".into());
        }
        let trace = a.x + b.y + c.z;
        // Select the longest quaternion component before dividing. This
        // remains well conditioned for half turns about any axis.
        let rotation = if trace > 0. {
            let d = 2. * (trace + 1.).sqrt();
            Quat {
                xyz: v(b.z - c.y, c.x - a.z, a.y - b.x) / d,
                w: d * 0.25,
            }
        } else if a.x > b.y && a.x > c.z {
            let d = 2. * (1. + a.x - b.y - c.z).sqrt();
            Quat {
                xyz: v(d * 0.25, (b.x + a.y) / d, (c.x + a.z) / d),
                w: (b.z - c.y) / d,
            }
        } else if b.y > c.z {
            let d = 2. * (1. + b.y - a.x - c.z).sqrt();
            Quat {
                xyz: v((b.x + a.y) / d, d * 0.25, (c.y + b.z) / d),
                w: (c.x - a.z) / d,
            }
        } else {
            let d = 2. * (1. + c.z - a.x - b.y).sqrt();
            Quat {
                xyz: v((c.x + a.z) / d, (c.y + b.z) / d, d * 0.25),
                w: (a.y - b.x) / d,
            }
        };
        Transform {
            translation: m.column(3),
            rotation,
            scale,
        }
        .checked()
    }
    pub fn matrix(self) -> M4 {
        M4::trs(self.translation, self.rotation, self.scale)
    }
    pub(crate) fn blend(self, b: Self, t: f32) -> Self {
        if t <= 0. {
            return self;
        }
        if t >= 1. {
            return b;
        }
        // Shortest-arc slerp. q and -q represent the same orientation.
        let (p, q) = (self.rotation, b.rotation);
        let dot = p.xyz.dot(q.xyz) + p.w * q.w;
        let (u, w) = if dot.abs() < 0.9995 {
            let angle = dot.abs().acos();
            let k = angle.sin().recip();
            (((1. - t) * angle).sin() * k, (t * angle).sin() * k)
        } else {
            (1. - t, t)
        };
        let w = if dot < 0. { -w } else { w };
        let xyz = p.xyz * u + q.xyz * w;
        let real = p.w * u + q.w * w;
        let inv = (xyz.len2() + real * real).sqrt().recip();
        Self {
            translation: self.translation * (1. - t) + b.translation * t,
            rotation: Quat {
                xyz: xyz * inv,
                w: real * inv,
            },
            scale: self.scale * (1. - t) + b.scale * t,
        }
    }
}

struct Joint {
    parent: Option<usize>,
    bind: Transform,
    inverse_bind: M4,
}

/// Cheap to clone. Joint indices are assigned in construction order.
#[derive(Clone)]
pub struct Skeleton(Arc<[Joint]>);

// Inverse transpose of the linear part, including nonuniform scales and shear.
fn normal_matrix(m: M4) -> Result<M4, String> {
    let (a, b, c) = (m.column(0), m.column(1), m.column(2));
    let cof = b.cross(c);
    let inv = a.dot(cof).recip();
    let n = M4::basis(cof * inv, c.cross(a) * inv, a.cross(b) * inv, ZERO);
    if inv <= 0. || !n.0.iter().all(|x| x.is_finite()) || !m.column(3).finite() {
        return Err("singular joint matrix".into());
    }
    Ok(n)
}

impl Skeleton {
    /// Joint count in parent-before-child order.
    pub fn joint_count(&self) -> usize {
        self.0.len()
    }

    pub fn parent(&self, joint: usize) -> Option<usize> {
        self.0.get(joint)?.parent
    }

    pub fn bind_transform(&self, joint: usize) -> Option<Transform> {
        self.0.get(joint).map(|j| j.bind)
    }

    /// Each joint is a parent index and a local bind transform. Parents must
    /// precede their children. Roots have no parent.
    pub fn new(
        joints: impl IntoIterator<Item = (Option<usize>, Transform)>,
    ) -> Result<Self, String> {
        let mut bones = Vec::new();
        let mut world = Vec::new();
        for (parent, bind) in joints {
            if bones.len() > u16::MAX as usize || parent.is_some_and(|p| p >= bones.len()) {
                return Err("joint limit exceeded or parent out of order".into());
            }
            let bind = bind.checked()?;
            let m = parent.map_or(M4::IDENTITY, |p| world[p]) * bind.matrix();
            world.push(m);
            let mut inv = normal_matrix(m)?.transpose();
            let offset = inv.vector(-m.column(3));
            if !offset.finite() {
                return Err("bind transform overflow".into());
            }
            inv.0[12..15].copy_from_slice(&offset.array());
            bones.push(Joint {
                parent,
                bind,
                inverse_bind: inv,
            });
        }
        if bones.is_empty() {
            return Err("empty skeleton".into());
        }
        Ok(Self(bones.into()))
    }

    pub fn pose(&self) -> Pose {
        Pose {
            rig: self.clone(),
            local: self.0.iter().map(|j| j.bind).collect(),
            global: vec![M4::IDENTITY; self.0.len()],
            palette: vec![(M4::IDENTITY, M4::IDENTITY); self.0.len()],
            dirty: true,
        }
    }

    /// Tracks contain absolute local transforms at strictly increasing times
    /// in [0, duration]. Untracked joints retain their bind transforms.
    pub fn clip(
        &self,
        duration: f32,
        playback: Playback,
        tracks: impl IntoIterator<Item = Track>,
    ) -> Result<Clip, String> {
        if !duration.is_finite() || duration <= 0. {
            return Err("invalid clip duration".into());
        }
        let mut channels = vec![Vec::new(); self.0.len()];
        for (i, mut keys) in tracks {
            if i >= channels.len() || !channels[i].is_empty() || keys.is_empty() {
                return Err("unknown, duplicate or empty track".into());
            }
            let mut previous = -1.;
            for (time, tr) in &mut keys {
                if !(0.0..=duration).contains(time) || *time <= previous {
                    return Err("key times must increase within clip".into());
                }
                previous = *time;
                *tr = tr.checked()?;
            }
            channels[i] = keys;
        }
        Ok(Clip {
            rig: self.clone(),
            duration,
            playback,
            channels,
            #[cfg(feature = "models")]
            curves: None,
        })
    }

    /// Bind one set of up to four influences to every mesh vertex.
    pub fn bind(&self, mesh: Mesh, weights: Vec<Weights>) -> Result<Skin, String> {
        if weights.len() != mesh.verts.len()
            || mesh.indices.is_empty()
            || !mesh.indices.len().is_multiple_of(3)
            || mesh.indices.iter().any(|&i| i as usize >= mesh.verts.len())
        {
            return Err("invalid topology or mismatched weight count".into());
        }
        let mut source = Vec::with_capacity(weights.len());
        for (v, mut w) in mesh.verts.iter().zip(weights) {
            let n = v.n.norm();
            if !v.p.finite()
                || !n.finite()
                || n.len2() < 0.99
                || !v.tint.finite()
                || !v.uv.iter().all(|u| u.is_finite())
                || !v.style.is_finite()
            {
                return Err("invalid vertex or missing normal".into());
            }
            w.normalize(self.0.len())?;
            source.push((v.p, n, w));
        }
        Ok(Skin {
            rig: self.clone(),
            source: source.into(),
            mesh,
        })
    }

    fn check(&self, rig: &Self) -> Result<(), String> {
        if !Arc::ptr_eq(&self.0, &rig.0) {
            return Err("incompatible skeletons".into());
        }
        Ok(())
    }
}

/// A joint index and its (seconds, local transform) keys.
pub type Track = (usize, Vec<(f32, Transform)>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Playback {
    /// Hold the first and last keys outside the keyed interval.
    Once,
    /// Interpolate across any unkeyed gap between the last and first keys.
    Loop,
}

pub struct Clip {
    rig: Skeleton,
    duration: f32,
    playback: Playback,
    channels: Vec<Vec<(f32, Transform)>>,
    #[cfg(feature = "models")]
    curves: Option<Vec<curves::Channels>>,
}
impl Clip {
    pub fn duration(&self) -> f32 {
        self.duration
    }

    pub fn playback(&self) -> Playback {
        self.playback
    }

    pub fn set_playback(&mut self, playback: Playback) {
        self.playback = playback;
    }

    fn time(&self, seconds: f32) -> Result<f32, String> {
        if !seconds.is_finite() {
            return Err("invalid clip time".into());
        }
        Ok(match self.playback {
            Playback::Once => seconds.clamp(0., self.duration),
            Playback::Loop if self.duration == 0. => 0.,
            Playback::Loop => seconds.rem_euclid(self.duration),
        })
    }

    fn sample(&self, i: usize, t: f32) -> Transform {
        #[cfg(feature = "models")]
        if let Some(curves) = &self.curves {
            return curves[i].sample(self.rig.0[i].bind, t);
        }
        let keys = &self.channels[i];
        match keys.len() {
            0 => return self.rig.0[i].bind,
            1 => return keys[0].1,
            _ => {}
        }
        let hi = keys.partition_point(|(time, _)| *time <= t);
        let last = keys.len() - 1;
        if hi > 0 && hi <= last {
            let (ta, a) = keys[hi - 1];
            let (tb, b) = keys[hi];
            return a.blend(b, (t - ta) / (tb - ta));
        }
        if self.playback == Playback::Once {
            return keys[if hi == 0 { 0 } else { last }].1;
        }
        let (ta, a) = keys[last];
        let (tb, b) = keys[0];
        let gap = self.duration - ta + tb;
        if gap <= 0. {
            return b;
        }
        let elapsed = if hi == 0 {
            self.duration - ta + t
        } else {
            t - ta
        };
        a.blend(b, elapsed / gap)
    }
}

/// Reusable playback and forward kinematics buffers for one actor.
pub struct Pose {
    rig: Skeleton,
    local: Vec<Transform>,
    global: Vec<M4>,
    palette: Vec<(M4, M4)>,
    dirty: bool,
}
impl Pose {
    pub fn locals(&self) -> &[Transform] {
        &self.local
    }
    pub fn set_local(&mut self, joint: usize, tr: Transform) -> Result<(), String> {
        let local = self.local.get_mut(joint).ok_or("unknown joint")?;
        *local = tr.checked()?;
        self.dirty = true;
        Ok(())
    }
    pub fn reset(&mut self) {
        for (tr, j) in self.local.iter_mut().zip(self.rig.0.iter()) {
            *tr = j.bind;
        }
        self.dirty = true;
    }
    pub fn sample(&mut self, clip: &Clip, seconds: f32) -> Result<(), String> {
        self.rig.check(&clip.rig)?;
        let time = clip.time(seconds)?;
        for (i, tr) in self.local.iter_mut().enumerate() {
            *tr = clip.sample(i, time);
        }
        self.dirty = true;
        Ok(())
    }
    /// Crossfade clips with independent clocks in joint-local space.
    pub fn blend(
        &mut self,
        (a, ta): (&Clip, f32),
        (b, tb): (&Clip, f32),
        weight: f32,
    ) -> Result<(), String> {
        self.rig.check(&a.rig)?;
        self.rig.check(&b.rig)?;
        let (ta, tb) = (a.time(ta)?, b.time(tb)?);
        if !weight.is_finite() {
            return Err("invalid blend weight".into());
        }
        for (i, tr) in self.local.iter_mut().enumerate() {
            *tr = a.sample(i, ta).blend(b.sample(i, tb), weight);
        }
        self.dirty = true;
        Ok(())
    }
    /// Global joint matrices in model space. Suitable for attaching props.
    pub fn matrices(&mut self) -> Result<&[M4], String> {
        if self.dirty {
            for (i, j) in self.rig.0.iter().enumerate() {
                let parent = j.parent.map_or(M4::IDENTITY, |p| self.global[p]);
                self.global[i] = parent * self.local[i].matrix();
                let m = self.global[i] * j.inverse_bind;
                self.palette[i] = (m, normal_matrix(m)?);
            }
            self.dirty = false;
        }
        Ok(&self.global)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Weights {
    pub joints: [u16; 4],
    pub values: [f32; 4],
}
impl Weights {
    pub const fn rigid(joint: u16) -> Self {
        Self {
            joints: [joint, 0, 0, 0],
            values: [1., 0., 0., 0.],
        }
    }
    pub const fn pair(a: u16, b: u16, t: f32) -> Self {
        Self {
            joints: [a, b, 0, 0],
            values: [1. - t, t, 0., 0.],
        }
    }

    fn normalize(&mut self, count: usize) -> Result<(), String> {
        let total: f32 = self.values.iter().sum();
        if total <= 0. || !total.is_finite() {
            return Err("invalid weight sum".into());
        }
        let mut k = 0;
        for i in 0..4 {
            let w = self.values[i];
            if w == 0. {
                continue;
            }
            if w < 0. || self.joints[i] as usize >= count {
                return Err("negative weight or unknown joint".into());
            }
            let normalized = w / total;
            if normalized == 0. {
                continue;
            }
            self.joints[k] = self.joints[i];
            self.values[k] = normalized;
            k += 1;
        }
        self.values[k..].fill(0.);
        Ok(())
    }
}

/// A deformable copy of a mesh. Clones share their immutable bind data.
pub struct Skin {
    rig: Skeleton,
    source: Arc<[(V3, V3, Weights)]>,
    mesh: Mesh,
}
impl Clone for Skin {
    fn clone(&self) -> Self {
        Self {
            rig: self.rig.clone(),
            source: self.source.clone(),
            mesh: Mesh {
                verts: self.mesh.verts.clone(),
                indices: self.mesh.indices.clone(),
            },
        }
    }
}
impl Skin {
    pub fn mesh(&self) -> &Mesh {
        &self.mesh
    }

    /// Apply linear blend skinning from the bind pose. Only positions and
    /// normals change. Indices, UVs and vertex materials remain in place.
    pub fn deform(&mut self, pose: &mut Pose) -> Result<&Mesh, String> {
        self.rig.check(&pose.rig)?;
        pose.matrices()?;
        for (out, &(p, n, weights)) in self.mesh.verts.iter_mut().zip(self.source.iter()) {
            let mut point = ZERO;
            let mut normal = ZERO;
            for (j, w) in weights.joints.into_iter().zip(weights.values) {
                if w == 0. {
                    break;
                }
                let (m, r) = &pose.palette[j as usize];
                point += m.transform(p) * w;
                normal += r.vector(n) * w;
            }
            // Opposing rotations can cancel a blended normal at a fold.
            if normal.len2() < 1.0e-16 {
                normal = pose.palette[weights.joints[0] as usize].1.vector(n);
            }
            let unit = normal.norm();
            if !point.finite() || !(0.99..=1.01).contains(&unit.len2()) {
                return Err("skinned vertex outside numeric range".into());
            }
            out.p = point;
            out.n = unit;
        }
        Ok(&self.mesh)
    }
}
