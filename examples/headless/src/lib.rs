//! One roll of ten-pin bowling. No assets, window, clock or random input.
use schwartz::math::{v, Quat, X, Z};
use schwartz::physics::{Body, Physics, Shape};
use schwartz::terrain::{Ground, STAGE};

pub const STEPS: usize = 270;
const RADIUS: f32 = 0.16;

fn lane(offset_mm: i32) -> Physics {
    let mut world = Physics::new();
    let x = offset_mm.clamp(-1000, 1000) as f32 * 0.001;
    let mut ball = Body::new(
        0,
        v(x, RADIUS, 5.),
        Quat::IDENTITY,
        Shape::Sphere(RADIUS),
        5.,
    );
    ball.velocity = -Z * 8.;
    ball.spin = -X * (8. / RADIUS);
    world.add(ball);

    // Upright box pins in four staggered rows. Box dimensions are half extents.
    for row in 0..4 {
        for col in 0..=row {
            let x = (col as f32 - 0.5 * row as f32) * 0.38;
            let position = v(x, 0.30, -0.34 * row as f32);
            let shape = Shape::Box(v(0.085, 0.30, 0.085));
            world.add(Body::new(
                world.moving.len(),
                position,
                Quat::IDENTITY,
                shape,
                1.,
            ));
        }
    }
    world
}

#[derive(Default)]
pub struct Report {
    pub pins_down: u32,
    pub contacts: u32,
    pub trace: Vec<u32>,
}

/// Replay three simulated seconds. Capture the exact state each tick only on request.
pub fn bowl(offset_mm: i32, trace: bool) -> Report {
    let mut world = lane(offset_mm);
    let floor = Ground::new(STAGE, 0);
    let mut report = Report::default();
    if trace {
        report
            .trace
            .reserve_exact(STEPS * (1 + world.moving.len() * 14));
    }
    for _ in 0..STEPS {
        world.step(&floor, 9.81);
        let contacts = world.contact_count() as u32;
        report.contacts += contacts;
        if trace {
            report.trace.push(contacts);
            for &id in &world.moving {
                let b = &world.bodies[id];
                report.trace.extend(b.p.array().map(f32::to_bits));
                report.trace.extend(b.q.xyz.with(b.q.w).map(f32::to_bits));
                report.trace.extend(b.velocity.array().map(f32::to_bits));
                report.trace.extend(b.spin.array().map(f32::to_bits));
                report.trace.push(u32::from(b.sleep));
            }
        }
    }
    // A pin counts as down when its up axis tips at least 60 degrees.
    report.pins_down = world.moving[1..]
        .iter()
        .filter(|&&id| world.bodies[id].axes[1].y <= 0.5)
        .count() as u32;
    report
}

#[cfg(target_arch = "wasm32")]
mod wasm {
    use super::Report;
    use std::cell::RefCell;

    thread_local! { static LAST: RefCell<Report> = RefCell::default(); }

    #[no_mangle]
    pub extern "C" fn bowl(offset_mm: i32, trace: u32) -> u32 {
        let report = super::bowl(offset_mm, trace != 0);
        let score = report.pins_down;
        LAST.replace(report);
        score
    }

    #[no_mangle]
    pub extern "C" fn contacts() -> u32 {
        LAST.with_borrow(|r| r.contacts)
    }

    // Only read these words until the next bowl call.
    #[no_mangle]
    pub extern "C" fn trace_ptr() -> *const u32 {
        LAST.with_borrow(|r| r.trace.as_ptr())
    }

    #[no_mangle]
    pub extern "C" fn trace_words() -> usize {
        LAST.with_borrow(|r| r.trace.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strike_and_miss() {
        assert_eq!(schwartz::MODULES, "physics,scene");
        assert_eq!(bowl(50, false).pins_down, 10);
        assert_eq!(bowl(1000, false).pins_down, 0);
    }

    #[test]
    fn replay_includes_every_tick() {
        let first = bowl(42, true);
        let second = bowl(42, true);
        assert_eq!(first.trace, second.trace);
        assert_eq!(first.trace.len(), STEPS * 155);
        let sum: u32 = first.trace.iter().step_by(155).sum();
        assert_eq!(sum, first.contacts);
        assert!(sum > 0);
    }
}
