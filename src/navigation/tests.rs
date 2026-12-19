use super::*;
use crate::{
    math::{v, X, Y, Z, ZERO},
    noise::Rng,
};

#[test]
fn routes_react_to_lane_costs_and_agent_permissions() {
    let mut g = Graph::new();
    let [a, b, c, d] = [ZERO, X, Z, X * 2.].map(|p| g.add_node(p).unwrap());
    let fast = g.connect(a, b, 1.).unwrap();
    let bridge = g.connect(b, d, 1.).unwrap();
    let slow = g.connect(a, c, 3.).unwrap();
    g.connect(c, d, 1.).unwrap();
    let mut search = Search::new();
    let mut route = vec![];
    assert_eq!(search.find(&g, a, d, &mut route), Some(2.));
    assert_eq!(route, [a, b, d]);
    let revision = g.revision();
    assert!(g.set_blocked(bridge, true));
    assert_ne!(g.revision(), revision);
    assert_eq!(search.find(&g, a, d, &mut route), Some(4.));
    assert_eq!(route, [a, c, d]);
    assert!(g.set_node_blocked(c, true));
    assert_eq!(search.find(&g, a, d, &mut route), None);
    assert!(route.is_empty());
    assert_eq!(g.nearest(Z, 0.8), None);
    assert!(g.set_blocked(bridge, false));
    assert!(g.set_node_blocked(c, false));
    assert!(g.set_cost(slow, 0.125));
    assert_eq!(search.find(&g, a, d, &mut route), Some(1.125));
    assert_eq!(
        search.find_with(&g, a, d, &mut route, |id, _| (id != slow).then_some(0.)),
        Some(2.)
    );
    assert_eq!(
        search.find_with(&g, a, d, &mut route, |id, _| Some(if id == fast {
            1.
        } else {
            2.
        })),
        Some(5.)
    );
    assert_eq!(search.find(&g, d, a, &mut route), None);
    assert!(route.is_empty());
    assert_eq!(search.find(&g, d, d, &mut route), Some(0.));
    assert_eq!(route, [d]);
}

#[test]
fn rejects_bad_inputs_and_supports_zero_length_portals() {
    let mut g = Graph::new();
    assert!(g.add_node(X * f32::INFINITY).is_none());
    let [a, b, c] = [X, X, Y].map(|p| g.add_node(p).unwrap());
    assert!(g.connect(a, NONE, 1.).is_none());
    assert!(g.connect(a, a, 1.).is_none());
    assert!(g.connect(a, b, 0.).is_none());
    let portal = g.connect(a, b, 1.).unwrap();
    assert!(g.connect(b, c, 1.).is_some());
    assert!(!g.set_cost(portal, f32::NAN));
    assert!(!g.set_cost(portal, -1.));
    assert!(!g.set_node_blocked(NONE, true));
    assert_eq!(g.nearest(X, 0.), Some(a));
    assert_eq!(g.nearest(X, -1.), None);
    assert_eq!(g.outgoing(NONE).count(), 0);
    let mut s = Search::new();
    let mut path = vec![42];
    assert!(s.find(&g, NONE, b, &mut path).is_none() && path.is_empty());
    assert!(s
        .find_with(&g, a, b, &mut path, |_, _| Some(f32::NAN))
        .is_none());
    assert_eq!(s.find(&g, a, c, &mut path), Some(2.));
    s.stamp = u32::MAX;
    assert_eq!(s.find(&g, b, c, &mut path), Some(1.));
    assert_eq!(path, [b, c]);
}

#[test]
fn random_directed_graph_matches_all_pairs_reference() {
    // Includes duplicate links, nonmetric shortcuts and disconnected nodes.
    const N: usize = 28;
    let mut rng = Rng(131);
    let mut search = Search::new();
    let mut path = Vec::new();
    for _ in 0..6 {
        let mut g = Graph::new();
        let mut cost = [[f64::INFINITY; N]; N];
        for (i, row) in cost.iter_mut().enumerate() {
            row[i] = 0.;
            g.add_node(v(rng.unit() * 50., rng.unit() * 2., rng.unit() * 10.))
                .unwrap();
        }
        for _ in 0..92 {
            let from = (N as f32 * rng.unit()) as usize;
            let to = (N as f32 * rng.unit()) as usize;
            if from == to {
                continue;
            }
            let toll = (rng.unit() * 12.).floor() + 0.25;
            let id = g.connect(from as u32, to as u32, toll).unwrap();
            if rng.unit() < 0.17 {
                g.set_blocked(id, true);
            } else {
                cost[from][to] = cost[from][to].min(f64::from(toll));
            }
        }
        for k in 0..N {
            for i in 0..N {
                for j in 0..N {
                    cost[i][j] = cost[i][j].min(cost[i][k] + cost[k][j]);
                }
            }
        }
        for (i, row) in cost.iter().enumerate() {
            for (j, &expected) in row.iter().enumerate() {
                let result = search.find(&g, i as u32, j as u32, &mut path);
                assert_eq!(result, expected.is_finite().then_some(expected));
                if result.is_some() {
                    assert_eq!(path.first(), Some(&(i as u32)));
                    assert_eq!(path.last(), Some(&(j as u32)));
                    assert!(path
                        .windows(2)
                        .all(|p| g.outgoing(p[0]).any(|(_, e)| !e.blocked && e.to == p[1])));
                } else {
                    assert!(path.is_empty());
                }
            }
        }
    }
}

#[test]
fn translating_discs_use_relative_motion() {
    let a = Obstacle {
        pos: ZERO,
        velocity: X * 2.,
        radius: 1.,
    };
    let mut b = Obstacle {
        pos: X * 8. + Y * 100.,
        velocity: -X,
        radius: 1.,
    };
    assert_eq!(a.contact_time(b, 2.), Some(2.));
    assert_eq!(a.contact_time(b, 1.99), None);
    assert_eq!(b.contact_time(a, 3.), Some(2.));
    b.pos += Z * 2.;
    assert_eq!(a.contact_time(b, 4.), Some(8. / 3.));
    b.velocity = a.velocity;
    assert_eq!(a.contact_time(b, 4.), None);
    b.pos = ZERO;
    assert_eq!(a.contact_time(b, 0.), Some(0.));
    let bad = Obstacle {
        radius: f32::NAN,
        ..b
    };
    assert_eq!(a.first_contact(&[bad, b, b], 2.), Some((1, 0.)));
    assert_eq!(a.first_contact(&[bad], 2.), None);
}
#[test]
fn follows_detour_after_closure_without_corner_cutting() {
    use Status::*;
    let mut g = Graph::new();
    let [a, b, c, d, e] =
        [ZERO, 4. * X, 2. * Z, 4. * X + 2. * Z, 8. * X].map(|p| g.add_node(p).unwrap());
    let direct = g.connect(a, b, 1.).unwrap();
    g.connect(a, c, 2.).unwrap();
    g.connect(c, d, 4.).unwrap();
    g.connect(d, b, 2.).unwrap();
    let last = g.connect(b, e, 1.).unwrap();
    let s = &mut Search::new();
    let mut f = Follower::new(&g, a, e).unwrap();
    assert_eq!(f.advance(&g, s, 1.5), Moving);
    assert_eq!(f.remaining(), [b, e]);
    assert_eq!(f.position(), 1.5 * X);
    g.set_blocked(direct, true);
    assert_eq!(f.advance(&g, s, 0.5), Moving);
    assert_eq!(f.remaining(), [c, d, b, e]);
    assert_eq!(f.position(), X);
    assert_eq!(f.advance(&g, s, 2.), Moving);
    assert_eq!(f.position(), Z);
    assert_eq!(f.advance(&g, s, 4.), Moving);
    assert_eq!(f.position(), 3. * X + 2. * Z);
    g.set_blocked(last, true);
    assert_eq!(f.advance(&g, s, 4.), Waiting);
    assert_eq!(f.position(), 2. * Z);
    assert_eq!(f.anchor(), c);
    assert!(f.remaining().is_empty());
    assert_eq!(f.advance(&g, s, 100.), Waiting);
    g.set_blocked(last, false);
    assert_eq!(f.advance(&g, s, 0.), Moving);
    assert_eq!(f.advance(&g, s, 10.), Arrived);
    assert_eq!(f.position(), 8. * X);
    assert_eq!(f.anchor(), e);
    assert_eq!(f.advance(&g, s, 1.), Arrived);
}

#[test]
fn portal_preserves_budget_and_retarget_uses_nearest_reached_junction() {
    let mut g = Graph::new();
    let [a, b, c, d] = [X, X, 10. * X, Y + X].map(|p| g.add_node(p).unwrap());
    g.connect(a, b, 0.2).unwrap();
    g.connect(b, c, 1.).unwrap();
    g.connect(b, d, 1.).unwrap();
    let mut f = Follower::new(&g, a, c).unwrap();
    let s = &mut Search::new();
    assert_eq!(f.advance(&g, s, 1.25), Status::Moving);
    assert_eq!(f.position(), 2.25 * X);
    assert_eq!(f.anchor(), b);
    assert!(!f.set_goal(&g, 100));
    assert_eq!(f.goal(), c);
    assert!(f.set_goal(&g, d));
    assert_eq!(f.advance(&g, s, f32::NAN), Status::Moving);
    assert_eq!(f.position(), 2.25 * X);
    assert_eq!(f.advance(&g, s, 1.75), Status::Moving);
    assert_eq!(f.position(), X + 0.5 * Y);
    assert_eq!(f.advance(&g, s, 0.5), Status::Arrived);
    assert_eq!(f.position(), Y + X);
    assert!(Follower::new(&g, NONE, b).is_none());
    assert!(Follower::new(&g, a, NONE).is_none());
}
