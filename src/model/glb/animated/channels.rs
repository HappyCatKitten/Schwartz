use super::*;
use crate::animation::curves::{Channels, Curve, Interpolation};

const MAX_KEYS: usize = 1_000_000;
const MAX_TRACKS: usize = 262_144;

fn curve(scene: &Scene<'_>, sampler: &Value, path: &str, budget: &mut usize) -> Load<Curve> {
    let mode = match sampler
        .get("interpolation")?
        .map_or(Ok("LINEAR"), Value::text)?
    {
        "STEP" => Interpolation::Step,
        "LINEAR" => Interpolation::Linear,
        "CUBICSPLINE" => Interpolation::Cubic,
        _ => return Err("unknown animation interpolation mode".into()),
    };
    let input = Accessor::new(
        &scene.root,
        scene.bin,
        sampler.required("input")?.index()?,
        "key time",
    )?;
    let output = Accessor::new(
        &scene.root,
        scene.bin,
        sampler.required("output")?.index()?,
        path,
    )?;
    let cubic = mode == Interpolation::Cubic;
    let stride = if cubic { 3 } else { 1 };
    if input.count * stride != output.count || (cubic && input.count < 2) {
        return Err("animation time and value counts disagree".into());
    }
    *budget = budget
        .checked_sub(output.count)
        .ok_or("animation key limit exceeded")?;
    let mut times = Vec::with_capacity(input.count);
    let mut values = Vec::with_capacity(output.count);
    for i in 0..input.count {
        let t = input.values(i)?[0];
        if !(0.0..=1.0e6).contains(&t) || times.last().is_some_and(|&prev| prev >= t) {
            return Err("key times must increase within [0,1000000] seconds".into());
        }
        times.push(t);
        for k in 0..stride {
            let item = output.values(i * stride + k)?;
            if item.iter().any(|n| n.abs() > 1.0e9) {
                return Err("animation value exceeds supported numeric range".into());
            }
            if !cubic || k == 1 {
                if path == "scale" && V3::from(&item).min_component() <= 0. {
                    return Err("joint scale must be positive".into());
                }
                if path == "rotation" && item.iter().map(|n| n * n).sum::<f32>() < 1e-16 {
                    return Err("invalid animation quaternion".into());
                }
            }
            values.push(item);
        }
    }
    if path == "scale" && cubic {
        // Positive Bézier control points guarantee a positive scale between
        // samples without imposing a fixed sampling rate on the source.
        for (i, pair) in times.windows(2).enumerate() {
            let width = (pair[1] - pair[0]) / 3.;
            let a = V3::from(&values[i * 3 + 1]) + V3::from(&values[i * 3 + 2]) * width;
            let b = V3::from(&values[i * 3 + 4]) - V3::from(&values[i * 3 + 3]) * width;
            if a.min_component() <= 0. || b.min_component() <= 0. {
                return Err("cubic scale control points must remain positive".into());
            }
        }
    }
    Ok(Curve {
        times,
        values,
        mode,
    })
}

pub(super) fn animations(
    scene: &Scene<'_>,
    rig: &Skeleton,
    remap: &[Option<usize>],
) -> Load<(Vec<Clip>, Vec<String>)> {
    let animations = scene.root.items("animations")?;
    if animations.len() > 1024 || animations.len() * rig.joint_count() > MAX_TRACKS {
        return Err("animated clip or joint-track limit exceeded".into());
    }
    let mut budget = MAX_KEYS;
    let mut clips = Vec::with_capacity(animations.len());
    let mut names = Vec::with_capacity(animations.len());
    for (id, animation) in animations.iter().enumerate() {
        let mut duration = 0.0f32;
        let mut tracks: Vec<_> = (0..rig.joint_count())
            .map(|_| Channels::default())
            .collect();
        let channels = animation.required("channels")?.array()?;
        if channels.is_empty() {
            return Err("animation has no channels".into());
        }
        let mut active = false;
        for channel in channels {
            let target = channel.required("target")?;
            let Some(node) = target.get("node")? else {
                continue;
            };
            let source = node.index()?;
            let Some(index) = *remap.get(source).ok_or("invalid animation target")? else {
                continue;
            };
            if scene.root.item("nodes", source)?.get("matrix")?.is_some() {
                return Err("animate a TRS node instead of a matrix node".into());
            }
            let path = target.required("path")?.text()?;
            let track = &mut tracks[index];
            let slot = match path {
                "translation" => &mut track.translation,
                "rotation" => &mut track.rotation,
                "scale" => &mut track.scale,
                _ => return Err("expected translation, rotation or scale animation".into()),
            };
            if slot.is_some() {
                return Err(format!(
                    "duplicate clip {id} channel on node {source} {path}"
                ));
            }
            let sampler = animation.item("samplers", channel.required("sampler")?.index()?)?;
            let data = curve(scene, sampler, path, &mut budget)
                .map_err(|why| format!("clip {id} node {source} {path}: {why}"))?;
            duration = duration.max(data.times[data.times.len() - 1]);
            *slot = Some(data);
            active = true;
        }
        if active {
            names.push(name(animation)?);
            clips.push(rig.imported_clip(duration, tracks));
        }
    }
    Ok((clips, names))
}
