# Start a game's Rust modules

The optional `lifecycle` feature lets a game choose which of its modules to start. Cargo features decide which code enters the build. The registry calls only selected factories and their prerequisites when the game starts. Skipping a factory saves its initialization work. To omit its code from the binary, gate the implementation and registration with a Cargo feature.

## Play Bank Shot

From the Schwartz directory, choose an angle between −75° and 75°. The goal is to rebound off a side rail and hit the target behind the blocker. Zero points straight ahead.

```sh
cargo run --features lifecycle,physics --example boot -- 0
cargo run --features lifecycle,physics --example boot -- 33 --trace
```

The [example](../examples/boot.rs) registers three factories. The first run requests `score`. Its prerequisite `table` creates the physics world and advances it at 90 Hz. The score module reads that tick's impact from the shared `Shot` state. The trace factory stays unused.

The second run requests `trace`, which depends on `score`. The same executable now reports the rail and target contacts.

```text
Started table -> score -> trace
Contact at x=2.10, z=-0.03
Contact at x=0.20, z=-2.74
Aim 33°, rail contacts 1. Target hit!
```

## Use the registry alone

Enable `features = ["lifecycle"]` on your `schwartz` dependency. The registry has no renderer, physics or external crate dependencies. Each module implements `Module<S>` for your chosen state type.

```rust
use schwartz::lifecycle::{BootError, Module, Registry};

struct Clock;
impl Module<u32> for Clock {
    fn update(&mut self, ticks: &mut u32) {
        *ticks += 1;
    }
}

struct Readout;
impl Module<u32> for Readout {
    fn update(&mut self, ticks: &mut u32) {
        println!("Tick {ticks}");
    }
}

fn main() -> Result<(), BootError> {
    let mut registry = Registry::new();
    registry.register("readout", &["clock"], || Readout)?;
    registry.register("clock", &[], || Clock)?;
    assert_eq!(registry.plan(&["readout"])?, ["clock", "readout"]);

    let mut game = registry.boot(&["readout"], 0)?;
    game.update(); // Clock advances first. Readout prints Tick 1.
    assert_eq!(game.state, 1);
    game.shutdown();
    Ok(())
}
```

## Ordering and cleanup

- `register` stores a one-use constructor. Put expensive work inside the closure or the module's `start` hook. Duplicate names return `BootError::Duplicate` and leave the original factory intact.
- `plan` checks the requested dependency graph without calling factories. It reports a missing root or prerequisite with `BootError::Missing` and returns the cycle path with `BootError::Cycle`. Unrequested branches stay dormant.
- `boot` consumes the registry and validates all requested roots before the first constructor runs. Shared prerequisites start once. Root order and dependency order break ties. `game.names()` lists the active order.
- `update` runs each active module once in startup order. The caller owns the clock and can put timing or input in `game.state`.
- Return `Err(String)` from `start` for recoverable failures. The registry stops and drops the partially initialized module, then its already-started predecessors in reverse order. Make `stop` safe after partial initialization. The caller receives `BootError::Start` with the module name and reason.
- `shutdown` stops and drops dependents before their prerequisites. Dropping the game calls it automatically. After shutdown, further updates and shutdown calls do nothing.

```sh
cargo test --features lifecycle --lib lifecycle::
cargo test --features lifecycle,physics --example boot
```
