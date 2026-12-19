//! Checked numeric handles keep browser graphs independent, even when they
//! share an instance with graphics or the simulation API.
use super::{Follower, Graph, NodeId, Search, Status, NONE};
use crate::math::v;
use std::cell::RefCell;
use std::collections::BTreeMap;

#[derive(Default)]
struct Network {
    graph: Graph,
    search: Search,
    path: Vec<NodeId>,
    agents: BTreeMap<u32, Follower>,
    serial: u32,
}

#[derive(Default)]
struct Registry {
    graphs: BTreeMap<u32, Network>,
    serial: u32,
}
thread_local! {
    static REGISTRY:RefCell<Registry> = RefCell::default();
    static STATE:RefCell<[f32;4]> = const { RefCell::new([0.;4]) };
}

fn with<T>(id: u32, invalid: T, call: impl FnOnce(&mut Network) -> T) -> T {
    REGISTRY.with_borrow_mut(|r| r.graphs.get_mut(&id).map_or(invalid, call))
}

#[no_mangle]
pub extern "C" fn nav_new() -> u32 {
    REGISTRY.with_borrow_mut(|r| {
        if r.graphs.len() >= 64 || r.serial == u32::MAX {
            return 0;
        }
        r.serial += 1;
        r.graphs.insert(r.serial, Network::default());
        r.serial
    })
}
#[no_mangle]
pub extern "C" fn nav_drop(id: u32) {
    REGISTRY.with_borrow_mut(|r| {
        r.graphs.remove(&id);
    });
}
#[no_mangle]
pub extern "C" fn nav_node(id: u32, x: f32, y: f32, z: f32) -> u32 {
    with(id, NONE, |n| {
        if n.graph.node_count() >= 262144 {
            return NONE;
        }
        n.graph.add_node(v(x, y, z)).unwrap_or(NONE)
    })
}
#[no_mangle]
pub extern "C" fn nav_nearest(id: u32, x: f32, y: f32, z: f32, radius: f32) -> u32 {
    with(id, NONE, |n| {
        n.graph.nearest(v(x, y, z), radius).unwrap_or(NONE)
    })
}
#[no_mangle]
pub extern "C" fn nav_link(id: u32, a: u32, b: u32, cost: f32) -> u32 {
    with(id, NONE, |n| {
        if n.graph.link_count() >= 1048576 {
            return NONE;
        }
        n.graph.connect(a, b, cost).unwrap_or(NONE)
    })
}
#[no_mangle]
pub extern "C" fn nav_edit(id: u32, what: u32, index: u32, value: f32) -> bool {
    with(id, false, |n| match what {
        0 => n.graph.set_cost(index, value),
        1 => n.graph.set_blocked(index, value != 0.),
        2 => n.graph.set_node_blocked(index, value != 0.),
        _ => false,
    })
}
#[no_mangle]
pub extern "C" fn nav_find(id: u32, a: u32, b: u32) -> f64 {
    with(id, -1., |n| {
        n.search.find(&n.graph, a, b, &mut n.path).unwrap_or(-1.)
    })
}
#[no_mangle]
pub extern "C" fn nav_path(id: u32) -> *const u32 {
    with(id, std::ptr::null(), |n| n.path.as_ptr())
}
#[no_mangle]
pub extern "C" fn nav_count(id: u32) -> usize {
    with(id, 0, |n| n.path.len())
}
#[no_mangle]
pub extern "C" fn nav_spawn(id: u32, a: u32, b: u32) -> u32 {
    with(id, 0, |n| {
        if n.serial == u32::MAX || n.agents.len() >= 1024 {
            return 0;
        }
        let Some(agent) = Follower::new(&n.graph, a, b) else {
            return 0;
        };
        n.serial += 1;
        n.agents.insert(n.serial, agent);
        n.serial
    })
}
#[no_mangle]
pub extern "C" fn nav_goal(id: u32, key: u32, b: u32) -> bool {
    with(id, false, |n| {
        n.agents
            .get_mut(&key)
            .is_some_and(|agent| agent.set_goal(&n.graph, b))
    })
}
#[no_mangle]
pub extern "C" fn nav_remove(id: u32, key: u32) -> bool {
    with(id, false, |n| n.agents.remove(&key).is_some())
}
#[no_mangle]
pub extern "C" fn nav_advance(id: u32, key: u32, metres: f32) -> *const f32 {
    with(id, std::ptr::null(), |n| {
        let Some(agent) = n.agents.get_mut(&key) else {
            return std::ptr::null();
        };
        let state = match agent.advance(&n.graph, &mut n.search, metres) {
            Status::Waiting => 0.,
            Status::Moving => 1.,
            Status::Arrived => 2.,
        };
        STATE.with_borrow_mut(|row| {
            *row = agent.position().with(state);
            row.as_ptr()
        })
    })
}
