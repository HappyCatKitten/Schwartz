//! Bank shot. Aim in degrees from straight ahead. Rebound off a rail to
//! hit the target behind the blocker. Add --trace to follow the contacts.
use schwartz::{
    lifecycle::{BootError, Module, Registry},
    math::{v, Quat, V3, ZERO},
    physics::{Body, Physics, Shape, STATIC},
    terrain::{Ground, VOID},
};

const GOAL: V3 = v(0., 0., -3.);

#[derive(Default, Clone, Copy)]
struct Shot {
    puck: V3,
    impact: Option<V3>,
    banks: usize,
    result: Option<&'static str>,
    tracing: bool,
}

struct Table {
    world: Physics,
    ground: Ground,
    puck: usize,
}

impl Table {
    fn new(degrees: f32) -> Self {
        let mut world = Physics::new();
        let mut fixed = |p, shape| {
            world.add(Body::new(STATIC, p, Quat::IDENTITY, shape, 0.));
        };
        for x in [-2.2, 2.2] {
            fixed(v(x, 0., 0.), Shape::Box(v(0.1, 0.4, 4.)));
        }
        fixed(ZERO, Shape::Sphere(0.65));
        fixed(GOAL, Shape::Sphere(0.35));

        let (sin, cos) = degrees.to_radians().sin_cos();
        let mut puck = Body::new(1, v(0., 0., 3.), Quat::IDENTITY, Shape::Sphere(0.14), 1.);
        puck.velocity = v(sin, 0., -cos) * 8.;
        puck.friction = 0.;
        puck.restitution = 1.;
        let puck = world.add(puck);
        Self {
            world,
            ground: Ground::new(VOID, 0),
            puck,
        }
    }
}

impl Module<Shot> for Table {
    fn update(&mut self, shot: &mut Shot) {
        self.world.step(&self.ground, 0.);
        shot.puck = self.world.bodies[self.puck].p;
        shot.impact = (self.world.strongest_impact > 0.1).then_some(self.world.impact_position);
    }
}

struct Score;
impl Module<Shot> for Score {
    fn update(&mut self, shot: &mut Shot) {
        if let Some(point) = shot.impact {
            if point.x.abs() > 1.9 {
                shot.banks += 1;
            } else if (point - GOAL).len() < 0.5 && shot.banks > 0 {
                shot.result = Some("Target hit!");
            } else {
                shot.result = Some("Blocked. Aim wider.");
            }
        } else if shot.puck.z.abs() > 3.6 {
            shot.result = Some("Miss. Try a different angle.");
        }
    }
}

struct Trace;
impl Module<Shot> for Trace {
    fn start(&mut self, shot: &mut Shot) -> Result<(), String> {
        shot.tracing = true;
        Ok(())
    }

    fn update(&mut self, shot: &mut Shot) {
        if let Some(point) = shot.impact {
            println!("Contact at x={:.2}, z={:.2}", point.x, point.z);
        }
    }
}

fn play(degrees: f32, trace: bool) -> Result<Shot, BootError> {
    let mut registry = Registry::new();
    registry.register("score", &["table"], || Score)?;
    registry.register("trace", &["score"], || Trace)?;
    registry.register("table", &[], move || Table::new(degrees))?;

    let root = if trace { "trace" } else { "score" };
    let mut game = registry.boot(&[root], Shot::default())?;
    println!("Started {}", game.names().collect::<Vec<_>>().join(" -> "));
    for _ in 0..360 {
        game.update();
        if game.state.result.is_some() {
            break;
        }
    }
    Ok(game.state) // Copy the result. Drop stops modules in reverse order.
}

fn main() -> Result<(), String> {
    const USAGE: &str = "Aim from -75 to 75 degrees. Try 33 or add --trace to see contacts.";
    let mut angle = None;
    let mut trace = false;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--trace" => trace = true,
            "--help" => {
                println!("{USAGE}");
                return Ok(());
            }
            _ if angle.is_none() => {
                let value = arg.parse::<f32>().map_err(|_| USAGE)?;
                if !(-75.0..=75.0).contains(&value) {
                    return Err(USAGE.into());
                }
                angle = Some(value);
            }
            _ => return Err(USAGE.into()),
        }
    }
    let degrees = angle.unwrap_or(33.);
    let shot = play(degrees, trace).map_err(|e| e.to_string())?;
    let result = shot.result.unwrap_or("Time expired.");
    println!("Aim {degrees}°, rail contacts {}. {result}", shot.banks);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn straight_shot_is_blocked_without_starting_trace() {
        let shot = play(0., false).unwrap();
        assert_eq!(shot.result, Some("Blocked. Aim wider."));
        assert_eq!(shot.banks, 0);
        assert!(!shot.tracing);
    }

    #[test]
    fn bank_either_way_with_optional_trace() {
        for (degrees, trace) in [(-33., false), (33., true)] {
            let shot = play(degrees, trace).unwrap();
            assert_eq!(shot.result, Some("Target hit!"));
            assert_eq!(shot.banks, 1);
            assert_eq!(shot.tracing, trace);
        }
    }
}
