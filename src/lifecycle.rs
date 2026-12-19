//! Optional startup graph for game-defined Rust modules. Cargo decides which
//! code is compiled. This registry decides which compiled factories run.
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Hooks share a concrete game state. A failed start still receives stop,
/// so stop must tolerate partial initialization.
pub trait Module<S> {
    fn start(&mut self, _state: &mut S) -> Result<(), String> {
        Ok(())
    }
    fn update(&mut self, _state: &mut S) {}
    fn stop(&mut self, _state: &mut S) {}
}

#[derive(Debug, PartialEq, Eq)]
pub enum BootError {
    Duplicate(String),
    Missing {
        name: String,
        required_by: Option<String>,
    },
    Cycle(Vec<String>),
    Start {
        name: String,
        reason: String,
    },
}

impl fmt::Display for BootError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Duplicate(name) => write!(f, "module {name:?} is already registered"),
            Self::Missing {
                name,
                required_by: Some(parent),
            } => write!(f, "module {parent:?} requires missing module {name:?}"),
            Self::Missing {
                name,
                required_by: None,
            } => write!(f, "unknown module {name:?}"),
            Self::Cycle(path) => write!(f, "dependency cycle through {}", path.join(" -> ")),
            Self::Start { name, reason } => write!(f, "could not start {name:?} ({reason})"),
        }
    }
}
impl std::error::Error for BootError {}

struct Definition<S> {
    dependencies: Vec<String>,
    make: Box<dyn FnOnce() -> Box<dyn Module<S>>>,
}

/// A single-use set of deferred constructors. Registration order is immaterial.
pub struct Registry<S> {
    entries: BTreeMap<String, Definition<S>>,
}

impl<S> Default for Registry<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S> Registry<S> {
    pub fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
        }
    }

    /// Reject duplicate names without replacing the original factory.
    pub fn register<M: Module<S> + 'static>(
        &mut self,
        name: &str,
        dependencies: &[&str],
        make: impl FnOnce() -> M + 'static,
    ) -> Result<(), BootError> {
        if self.entries.contains_key(name) {
            return Err(BootError::Duplicate(name.into()));
        }
        self.entries.insert(
            name.into(),
            Definition {
                dependencies: dependencies.iter().map(|&s| s.to_owned()).collect(),
                make: Box::new(move || Box::new(make())),
            },
        );
        Ok(())
    }

    /// Resolve just the requested roots and their prerequisites. Shared
    /// dependencies run once, in first-encounter order. No factory runs here.
    pub fn plan(&self, requested: &[&str]) -> Result<Vec<String>, BootError> {
        let mut order = Vec::new();
        let mut done = BTreeSet::new();
        let mut path = Vec::<&str>::new();
        let mut active = BTreeMap::new();
        // An explicit exit marker avoids using the call stack for long chains.
        let mut stack: Vec<_> = requested.iter().rev().map(|&s| (s, false)).collect();
        while let Some((name, exit)) = stack.pop() {
            if exit {
                path.pop();
                active.remove(name);
                done.insert(name);
                order.push(name.to_owned());
            } else if !done.contains(name) {
                let entry = self.entries.get(name).ok_or_else(|| BootError::Missing {
                    name: name.into(),
                    required_by: path.last().map(|&p| p.to_owned()),
                })?;
                if let Some(first) = active.insert(name, path.len()) {
                    path.push(name);
                    return Err(BootError::Cycle(
                        path[first..].iter().map(|&s| s.into()).collect(),
                    ));
                }
                path.push(name);
                stack.push((name, true));
                stack.extend(entry.dependencies.iter().rev().map(|s| (s.as_str(), false)));
            }
        }
        Ok(order)
    }

    /// Validate every selected dependency before constructing the first module.
    pub fn boot(mut self, requested: &[&str], state: S) -> Result<Running<S>, BootError> {
        let order = self.plan(requested)?;
        let mut run = Running {
            state,
            live: Vec::with_capacity(order.len()),
        };
        for name in order {
            let entry = self.entries.remove(&name).expect("planned module");
            // Own the module before start. Returning an error drops the whole
            // run, including the partially started module, in reverse order.
            run.live.push((name, (entry.make)()));
            let (name, module) = run.live.last_mut().unwrap();
            module
                .start(&mut run.state)
                .map_err(|reason| BootError::Start {
                    name: name.clone(),
                    reason,
                })?;
        }
        Ok(run)
    }
}

/// A running game owns its state. Each update executes one caller-defined tick.
pub struct Running<S> {
    pub state: S,
    live: Vec<(String, Box<dyn Module<S>>)>,
}

impl<S> Running<S> {
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.live.iter().map(|(name, _)| name.as_str())
    }

    pub fn update(&mut self) {
        for (_, module) in &mut self.live {
            module.update(&mut self.state);
        }
    }

    /// Stop and drop each dependent while its prerequisites are still alive.
    /// Calling shutdown again or updating after shutdown has no effect.
    pub fn shutdown(&mut self) {
        while let Some((_, mut module)) = self.live.pop() {
            module.stop(&mut self.state);
        }
    }
}

impl<S> Drop for Running<S> {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};

    type Log = Rc<RefCell<Vec<String>>>;
    struct Probe(&'static str, Log);

    impl Module<()> for Probe {
        fn start(&mut self, _: &mut ()) -> Result<(), String> {
            self.1.borrow_mut().push(format!("start {}", self.0));
            if self.0 == "broken" {
                return Err("unavailable".into());
            }
            Ok(())
        }
        fn update(&mut self, _: &mut ()) {
            self.1.borrow_mut().push(format!("update {}", self.0));
        }
        fn stop(&mut self, _: &mut ()) {
            self.1.borrow_mut().push(format!("stop {}", self.0));
        }
    }

    impl Drop for Probe {
        fn drop(&mut self) {
            self.1.borrow_mut().push(format!("drop {}", self.0));
        }
    }

    fn add(r: &mut Registry<()>, log: &Log, name: &'static str, needs: &[&str]) {
        let log = log.clone();
        r.register(name, needs, move || {
            log.borrow_mut().push(format!("make {name}"));
            Probe(name, log)
        })
        .unwrap();
    }

    #[test]
    fn preflight_checks_all_requested_roots_before_construction() {
        let log = Log::default();
        let mut r = Registry::new();
        add(&mut r, &log, "ok", &[]);
        add(&mut r, &log, "score", &["absent"]);
        add(&mut r, &log, "a", &["b"]);
        add(&mut r, &log, "b", &["a"]);
        assert_eq!(r.plan(&["ok"]).unwrap(), ["ok"]);
        assert_eq!(
            r.plan(&["a"]),
            Err(BootError::Cycle(vec!["a".into(), "b".into(), "a".into()]))
        );
        assert_eq!(
            r.plan(&["unknown"]),
            Err(BootError::Missing {
                name: "unknown".into(),
                required_by: None
            })
        );
        assert_eq!(
            r.boot(&["ok", "score"], ()).err(),
            Some(BootError::Missing {
                name: "absent".into(),
                required_by: Some("score".into()),
            })
        );
        assert!(log.borrow().is_empty());
    }

    #[test]
    fn shared_dependencies_run_once_and_unused_factories_never_run() {
        let log = Log::default();
        let mut r = Registry::new();
        add(&mut r, &log, "hud", &["score", "clock"]);
        add(&mut r, &log, "clock", &["table"]);
        add(&mut r, &log, "table", &[]);
        add(&mut r, &log, "unused", &["clock"]);
        add(&mut r, &log, "score", &["table"]);
        let duplicate = r.register("table", &["missing"], || -> Probe {
            panic!("replaced original")
        });
        assert_eq!(duplicate, Err(BootError::Duplicate("table".into())));
        let mut run = r.boot(&["hud", "score", "hud"], ()).unwrap();
        assert_eq!(
            run.names().collect::<Vec<_>>(),
            ["table", "score", "clock", "hud"]
        );
        run.update();
        run.shutdown();
        run.shutdown();
        run.update();
        drop(run);
        assert_eq!(
            log.borrow().as_slice(),
            [
                "make table",
                "start table",
                "make score",
                "start score",
                "make clock",
                "start clock",
                "make hud",
                "start hud",
                "update table",
                "update score",
                "update clock",
                "update hud",
                "stop hud",
                "drop hud",
                "stop clock",
                "drop clock",
                "stop score",
                "drop score",
                "stop table",
                "drop table",
            ]
        );
    }

    #[test]
    fn failed_start_cleans_partial_module_and_prerequisites() {
        let log = Log::default();
        let mut r = Registry::new();
        add(&mut r, &log, "table", &[]);
        add(&mut r, &log, "broken", &["table"]);
        add(&mut r, &log, "future", &["broken"]);
        assert_eq!(
            r.boot(&["future"], ()).err(),
            Some(BootError::Start {
                name: "broken".into(),
                reason: "unavailable".into(),
            })
        );
        assert_eq!(
            log.borrow().as_slice(),
            [
                "make table",
                "start table",
                "make broken",
                "start broken",
                "stop broken",
                "drop broken",
                "stop table",
                "drop table",
            ]
        );
    }

    #[test]
    fn normal_drop_stops_dependents_first() {
        let log = Log::default();
        let mut r = Registry::new();
        add(&mut r, &log, "a", &[]);
        add(&mut r, &log, "b", &["a"]);
        let run = r.boot(&["b"], ()).unwrap();
        log.borrow_mut().clear();
        drop(run);
        assert_eq!(
            log.borrow().as_slice(),
            ["stop b", "drop b", "stop a", "drop a"]
        );
    }

    #[test]
    fn plans_long_chains_without_recursive_calls() {
        struct Empty;
        impl Module<()> for Empty {}
        let mut r = Registry::new();
        r.register("0", &[], || Empty).unwrap();
        for i in 1..4096 {
            r.register(&i.to_string(), &[&(i - 1).to_string()], || Empty)
                .unwrap();
        }
        assert!(r.plan(&[]).unwrap().is_empty());
        let plan = r.plan(&["4095"]).unwrap();
        assert_eq!(plan.len(), 4096);
        assert_eq!(plan[0], "0");
        assert_eq!(plan[4095], "4095");
    }
}
