//! A pennant ripples in a gust. Run with only the animation feature enabled.
//! This example prints the tip position without opening a graphics context.
use schwartz::{
    animation::{Playback, Skeleton, Transform, Weights},
    math::{smooth, v, Quat, TAU, X, Z},
    mesh::{Mesh, ORANGE},
};

fn main() -> Result<(), String> {
    let rig = Skeleton::new([
        (None, Transform::default()),
        (Some(0), Transform::at(X)),
        (Some(1), Transform::at(X)),
    ])?;

    // Each pair of vertices forms one cross-section in model space.
    let mut ribbon = Mesh::default();
    let mut weights = Vec::new();
    for i in 0..=12 {
        let x = i as f32 * 0.25;
        let joint = if x < 1.5 { 0 } else { 1 };
        let w = smooth(0.5, 1.5, x - joint as f32);
        for edge in [0., 1.] {
            let y = (edge - 0.5) * (0.63 - 0.18 * x);
            ribbon.vertex(v(x, y, 0.), Z, [x / 3., edge], ORANGE);
            weights.push(Weights::pair(joint, joint + 1, w));
        }
        let k = 2 * i;
        if i > 0 {
            ribbon.quad(k - 2, k, k + 1, k - 1);
        }
    }
    let mut skin = rig.bind(ribbon, weights)?;
    let mut pose = rig.pose();

    // Leave the root pinned. Bend the free end a little later than the middle.
    let still = rig.clip(1., Playback::Once, [])?;
    let tracks = [1, 2].map(|joint| {
        let keys = (0..12)
            .map(|i| {
                let time = i as f32 / 12.;
                let phase = time * TAU - (joint - 1) as f32 * 1.4;
                let mut local = Transform::at(X);
                local.rotation = Quat::axis(Z, 0.40 * phase.sin());
                (time, local)
            })
            .collect();
        (joint, keys)
    });
    let wave = rig.clip(1., Playback::Loop, tracks)?;

    for frame in 0..=24 {
        let t = frame as f32 / 12.;
        let gust = smooth(0., 0.5, t) * (1. - smooth(1.5, 2., t));
        pose.blend((&still, 0.), (&wave, t), gust)?;
        let mesh = skin.deform(&mut pose)?;
        let tip = mesh.verts.last().unwrap().p;
        println!("{t:.2} s    x {:+.3}    y {:+.3}", tip.x, tip.y);
    }
    Ok(())
}
