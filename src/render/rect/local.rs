//! Point and spot projections in the panel atlas. Each point face uses a
//! separate slot, so a warm cube never moves to defragment other pages.
use super::*;

#[derive(Clone, Copy, Debug, Default)]
pub struct LocalStats {
    /// Maximum assigned depth pages, including panels.
    pub budget: u32,
    pub requested: u32,
    pub resident: u32,
    pub refreshed: u32,
    pub points: u32,
    pub spots: u32,
    pub panels: u32,
    /// Complete lights that would have exceeded the assignment budget.
    pub skipped: u32,
    /// Backing pages, rounded up to four-wide rows.
    pub storage: u32,
    pub tile_size: u32,
}

impl Atlas {
    pub fn set_local_shadow_budget(&mut self, pages: u32) -> Result<(), &'static str> {
        if pages > CAPACITY as u32 {
            return Err("Expected 0 to 16 local shadow pages");
        }
        self.budget = pages;
        Ok(())
    }
}

/// Keep rect_v.w for the owning actor. Only authored point/spot emitters
/// request pages. Glowing geometry and NO_SHADOW lights remain unshadowed.
pub(in crate::render) fn set_punctual(light: &mut Light, actor: &Actor, rotation: Quat) {
    if actor.flags & NO_SHADOW != 0 {
        return;
    }
    if light.cone[3] > 0. {
        light.rect_u = rotation.rotate(X).with(0.);
        light.rect_v = rotation.rotate(Y).with(0.);
    }
    light.rect_u[3] = -1.;
    light.rect_v[3] = actor.id as f32;
}

// Right, up, forward. right × up = -forward. Match the GLSL/WGSL
// cube-face selection order ±X, ±Y, ±Z including ties on an edge.
fn axes(face: u32) -> (V3, V3, V3) {
    match face {
        0 => (Z, Y, X),
        1 => (-Z, Y, -X),
        2 => (X, Z, Y),
        3 => (X, -Z, -Y),
        4 => (-X, Y, Z),
        5 => (X, Y, -Z),
        _ => unreachable!(),
    }
}

pub(super) fn assign(l: &mut Light, face: u32, slot: usize) -> M4 {
    let handle = (slot + 1) as f32;
    if l.cone[3] < 0. {
        l.rect_u[3] = handle;
        return projection(l);
    }
    let (right, up, forward, slope) = if l.cone[3] == 0. {
        if face < 3 {
            l.rect_u[face as usize] = handle;
        } else {
            l.rect_v[face as usize - 3] = handle;
        }
        l.rect_u[3] = 1.;
        let (r, u, f) = axes(face);
        (r, u, f, 1.)
    } else {
        l.rect_u[3] = handle;
        let c = l.cone[3];
        (
            V3::from(&l.rect_u),
            V3::from(&l.rect_v),
            V3::from(&l.cone),
            (1. - c * c).sqrt() / c,
        )
    };
    // Two pixels of guard at even the lowest point-face resolution.
    let half = (slope * 1.03125_f32).atan();
    let view = M4::view(V3::from(&l.pos_radius), right, up, -forward);
    M4::perspective(2. * half, 1., NEAR, l.pos_radius[3], [0.; 2]).0 * view
}

#[cfg(all(test, not(feature = "desktop")))]
mod tests {
    use super::*;
    use crate::scene::{DYNAMIC, RECT_LIGHT, SPOT_LIGHT};

    fn emitter(id: u32, flag: u32, power: f32) -> Actor {
        let mut a = Actor::new(POINT, ZERO);
        a.id = id;
        a.flags = flag;
        a.mat.glow = power;
        a.mat.color = ONE;
        a.range = 9.;
        a.size = if flag == SPOT_LIGHT {
            v(35., 1., 1.)
        } else {
            ONE
        };
        a
    }
    fn gather(actors: &[Actor]) -> Frame {
        let mut frame = Frame::default();
        local_lights(&mut frame, actors, &[], &[], 0., std::iter::empty());
        frame.options[0] = 2.;
        frame
    }

    #[test]
    fn projections_cover_a_cube_and_the_rotated_spot() {
        let mut point = gather(&[emitter(1, 0, 9.)]).lights[0];
        let mut handles = vec![];
        for face in 0..6 {
            let (r, u, f) = axes(face);
            let clip = assign(&mut point, face, (face * 2) as usize);
            let center = clip.project(f * 2.);
            assert!(center.x.abs() < 1e-5 && center.y.abs() < 1e-5);
            let corner = clip.project(f + r + u);
            assert!(
                (corner.x - 1. / 1.03125).abs() < 1e-5 && (corner.y - 1. / 1.03125).abs() < 1e-5
            );
            assert!(!Frustum::new(clip).visible(-f, 0.01));
            assert!((clip.project(f * NEAR).z + 1.).abs() < 1e-4);
            assert!((clip.project(f * point.pos_radius[3]).z - 1.).abs() < 1e-4);
            handles.push(if face < 3 {
                point.rect_u[face as usize]
            } else {
                point.rect_v[face as usize - 3]
            });
        }
        assert_eq!(handles, [1., 3., 5., 7., 9., 11.]);
        let mut actor = emitter(2, SPOT_LIGHT, 23.);
        actor.rot = v(-68., 34., 9.);
        actor.pos = v(8., 4., -2.);
        let q = Quat::euler(actor.rot);
        let mut spot = gather(&[actor]).lights[0];
        let clip = assign(&mut spot, 0, 2);
        let edge = actor.pos + q.rotate(-Z * 2. + X * 2. * 35f32.to_radians().tan());
        assert!((clip.project(edge).x - 1. / 1.03125).abs() < 1e-4);
        assert!(clip.project(edge).y.abs() < 1e-4);
    }

    #[test]
    fn no_partial_point_admission_and_no_mixed_light_field_changes() {
        let mut cache = Atlas::default();
        let mut visibility = Visibility::new();
        let actors: Vec<_> = (0..23)
            .map(|id| {
                emitter(
                    id + 1,
                    if id < 3 {
                        0
                    } else if id % 2 == 0 {
                        SPOT_LIGHT
                    } else {
                        RECT_LIGHT
                    },
                    50. - id as f32,
                )
            })
            .collect();
        for budget in (0..=16).chain((0..=16).rev()) {
            cache.set_local_shadow_budget(budget).unwrap();
            let mut frame = gather(&actors);
            for (i, lamp) in frame.lights.iter_mut().enumerate() {
                lamp.power[3] = 0.005 + i as f32;
            }
            let jobs = cache.prepare(&mut visibility, &mut frame, budget, false);
            let s = cache.local_stats;
            assert_eq!(s.requested, 38);
            assert_eq!(s.resident, budget);
            assert_eq!(s.points, budget / 6);
            assert_eq!(s.points * 6 + s.spots + s.panels, budget);
            assert_eq!(s.storage, budget.div_ceil(4) * 4);
            assert!(jobs.len() <= budget as usize);
            let mut used = std::collections::BTreeSet::new();
            for (i, lamp) in frame.lights.iter().enumerate() {
                assert_eq!(lamp.power[3], 0.005 + i as f32);
                if lamp.rect_u[3] <= 0. {
                    continue;
                }
                let mut register = |n: f32| {
                    assert!(n > 0. && n <= budget as f32);
                    assert!(used.insert(n as u32));
                };
                if lamp.cone[3] == 0. {
                    for &slot in lamp.rect_u[..3].iter().chain(&lamp.rect_v[..3]) {
                        register(slot);
                    }
                } else {
                    register(lamp.rect_u[3]);
                }
            }
            assert_eq!(used.len(), budget as usize);
        }
        assert!(cache.set_local_shadow_budget(17).is_err());
    }

    #[test]
    fn moving_caster_invalidates_only_intersecting_faces_and_clears_after_exit() {
        let mut cache = Atlas::default();
        let mut vis = Visibility::new();
        let scene = [emitter(1, 0, 20.)];
        let mut run = |x: f32| {
            let mut a = Actor::new(crate::scene::kind::BOX, X * x);
            a.id = 2;
            a.body = DYNAMIC;
            a.size = ONE * 0.1;
            vis.begin(&[a], &[], &[]);
            let jobs = cache.prepare(&mut vis, &mut gather(&scene), 1, false);
            jobs.iter()
                .map(|(p, list)| ((p[0] as u32) / 32, list.triangles))
                .collect::<Vec<_>>()
        };
        assert_eq!(run(30.).len(), 6);
        assert!(run(30.).is_empty());
        for x in [3., 3.2, 3.8] {
            let refresh = run(x);
            assert_eq!(refresh.len(), 1);
            assert_eq!(refresh[0].0, 0);
            assert!(refresh[0].1 > 0);
        }
        assert_eq!(run(30.), [(0, 0)]);
        assert!(run(30.).is_empty());
    }

    #[test]
    fn ranked_reordering_reuses_pages_but_another_streamed_scope_does_not() {
        let mut atlas = Atlas::default();
        let mut vis = Visibility::new();
        let mut lights = [
            emitter(1, 0, 42.),
            emitter(2, SPOT_LIGHT, 5.),
            emitter(3, RECT_LIGHT, 8.),
        ];
        assert_eq!(
            atlas
                .prepare(&mut vis, &mut gather(&lights), 0, false)
                .len(),
            8
        );
        lights.reverse();
        assert!(atlas
            .prepare(&mut vis, &mut gather(&lights), 1, false)
            .is_empty());
        atlas.scopes.fill(14);
        assert_eq!(
            atlas
                .prepare(&mut vis, &mut gather(&lights), 2, false)
                .len(),
            8
        );
        for lamp in &mut lights {
            lamp.flags |= NO_SHADOW;
        }
        assert!(atlas
            .prepare(&mut vis, &mut gather(&lights), 3, false)
            .is_empty());
        assert_eq!(atlas.local_stats.resident, 0);
    }
}
