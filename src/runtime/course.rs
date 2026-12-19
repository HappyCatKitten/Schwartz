//! Timed flight rules. Only a narrow disc through the open centre counts,
//! so skimming the outside of a hoop cannot collect it. The disc is thick
//! enough to cover one full step at top speed, including a boosted approach.
use super::*;

impl Game {
    pub fn elapsed(&self) -> f32 {
        self.finish_time.unwrap_or(self.state.time)
    }

    pub(super) fn in_ring(delta: V3, orientation: Quat, radius: f32) -> bool {
        let local = orientation.conjugate().rotate(delta);
        local.z.abs() < 0.6 && local.x * local.x + local.y * local.y < radius * radius
    }

    fn ring(&self, number: u32) -> Option<&Actor> {
        self.behaviors.iter().map(|&i| &self.actors[i]).find(|a| {
            if number <= self.state.total {
                a.action == PICKUP && a.group == number
            } else {
                a.action == GOAL
            }
        })
    }

    pub fn flight_target(&self) -> Option<V3> {
        if !self.course || self.state.completed {
            return None;
        }
        self.ring(self.state.collected + 1).map(|a| a.pos)
    }

    pub(super) fn set_respawn(&mut self) {
        if let (Some(previous), Some(next)) =
            (self.ring(self.state.collected), self.flight_target())
        {
            self.player.spawn = Camera::new(previous.pos, next, self.player.camera.fov);
        }
    }

    pub(super) fn light_route(&mut self, scene: &Scene) {
        for (actor, base) in self.actors.iter_mut().zip(&scene.actors) {
            if base.group == 0 || base.group > self.state.total {
                continue;
            }
            actor.flags &= !crate::scene::HIDDEN;
            if base.mat.glow == 0. {
                continue;
            }
            let gain = match base.group.saturating_sub(self.state.collected) {
                0 => 0.06,
                1 => 1.8,
                2..=4 => 0.43,
                _ => 0.035,
            };
            #[cfg(feature = "worlds")]
            let base_gain = Scene::flight_brightness(base.group);
            #[cfg(not(feature = "worlds"))]
            let base_gain = 1.;
            actor.mat.glow = base.mat.glow * gain / base_gain;
        }
    }

    /// The next ring projected into the current view. Values are the offsets
    /// from screen centre in half-widths and half-heights (down positive),
    /// range in metres, and a clockwise pointer angle in radians. A negative
    /// angle indicates an on-screen target. All HUD layout stays host-side.
    pub fn waypoint(&self, aspect: f32) -> Option<[f32; 4]> {
        let c = self.camera();
        let delta = self.flight_target()? - c.pos;
        let [right, up, back] = c.axes();
        let slope = (0.5 * c.fov.to_radians()).tan();
        let behind = delta.dot(back);
        let mut x = delta.dot(right);
        let y = -delta.dot(up);
        let d = (-behind * slope).max(0.001);
        let aspect = aspect.clamp(0.1, 10.);
        if behind >= 0. && x.abs() < 0.0001 && y.abs() < 0.0001 {
            x = 1.;
        }
        let (sx, sy) = (x / (d * aspect), y / d);
        let extent = (sx.abs() / 0.78).max(sy.abs() / 0.68);
        let offscreen = extent > 1. || behind >= 0.;
        let k = if offscreen { extent.max(0.0001) } else { 1. };
        let angle = if offscreen {
            y.atan2(x).rem_euclid(TAU)
        } else {
            -1.
        };
        Some([sx / k, sy / k, delta.len(), angle])
    }
}

#[cfg(all(test, feature = "worlds"))]
mod tests {
    use super::*;
    #[test]
    fn early_and_missed_rings_do_not_count() {
        let s = Scene::new(4);
        let mut g = Game::new(&s, &[], false);
        assert!(g.course && g.player.flying);
        let first = *g.ring(1).unwrap();
        assert_eq!(g.flight_target().unwrap(), first.pos);
        let wrong = g.ring(2).unwrap().pos;
        let miss = first.pos + Quat::euler(first.rot).rotate(X * (first.range + 0.2));
        for p in [wrong, miss, g.ring(g.state.total + 1).unwrap().pos] {
            g.player.camera.pos = p;
            g.update_behaviors(&s);
            assert_eq!(g.state.collected, 0);
            assert!(!g.state.completed);
        }
        let mut free = Game::new(&s, &[], true);
        free.player.camera.pos = first.pos;
        free.update_behaviors(&s);
        assert!(!free.course && free.flight_target().is_none());
        assert_eq!(free.state.collected, 0);
        g.player.camera.pos = first.pos;
        g.update_behaviors(&s);
        assert_eq!(g.state.collected, 1);
        assert_eq!(g.player.spawn.pos, first.pos);
        g.player.camera.yaw += PI;
        let [x, y, _, angle] = g.waypoint(1.7).unwrap();
        assert!(angle >= 0. && x.abs() < 0.8 && y.abs() < 0.7);
    }

    #[test]
    fn finish_all_fifteen_and_freeze_the_clock() {
        let s = Scene::new(4);
        for hz in [24, 60, 144] {
            let mut g = Game::new(&s, &[], false);
            for _ in 0..hz * 75 {
                let Some(next) = g.flight_target() else {
                    break;
                };
                let aim = Camera::new(g.player.camera.pos, next, 68.);
                g.tick(
                    &s,
                    1. / hz as f32,
                    Input {
                        forward: 1.,
                        yaw: aim.yaw,
                        pitch: aim.pitch,
                        sprint: hz == 60,
                        ..Input::default()
                    },
                );
            }
            assert!(
                g.state.completed,
                "{hz} Hz, stuck at {} {:?}",
                g.state.collected, g.player.camera.pos
            );
            assert_eq!(g.state.collected, 15);
            let time = g.elapsed();
            g.tick(&s, 0.12, Input::default());
            assert!(time > 20. && time < 60.);
            assert_eq!(time, g.elapsed());
            assert!(g.state.time > time);
        }
    }
}
