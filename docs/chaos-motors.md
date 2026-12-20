# Import a twist velocity motor

Use a placed **Physics Constraint Component** to spin a rigid body around a joint. In Unreal, lock all three linear axes, choose **Twist and Swing** for Angular Drive Mode and enable the **Twist** velocity drive. Set the X component of Angular Velocity Target in revolutions per second. Use positive velocity strength and either a positive force limit or zero for an uncapped motor. Keep twist free or limited. Both swing axes can remain locked for a hinge.

Convert the trusted project with the [physics importer](chaos.md). The editor's reflected constraint properties supply the motor settings. No additional reader plugin is needed for this drive.

```sh
./schwartz unreal convert MyGame/MyGame.uproject --out MyGameWeb --preview --json
```

Look for `stats.motors` in the conversion report and `twist_motor` on the corresponding entry in `schwartz.json` under `chaos.joints`. For example, a 0.5 rev/s goal with damping 80 and acceleration limit 100 produces this editable motor.

```json
{
  "twist_motor": {
    "target": -3.141592653589793,
    "damping": 120,
    "limit": 100,
    "acceleration": true
  }
}
```

- `target` is the spin of endpoint A relative to B in radians per second about the hinge axis or the joint frame's X axis. Swapping Unreal's Y and Z axes reverses spin direction. The cooker also handles an attachment to the world at either endpoint.
- `damping` controls how quickly the velocity error closes. The importer applies the Unreal 5.9 default angular drive damping multiplier of 1.5. Custom console variable overrides are omitted. A zero target with positive damping brakes the joint.
- With `acceleration` enabled, the limit is in radians per second squared. The solver accounts for the two bodies' inertia. In force mode the limit is torque in N·m and damping is torque per rad/s. Both force-mode values include a factor of 0.0001 when converting from Unreal's centimetre-based inertia units.
- The motor applies equal and opposite angular impulses. The cap applies across the whole physics step. The drive respects joint stops and can break a joint that exceeds its fracture threshold.

## Verification and scope

```sh
cargo test --lib --features chaos_limits constraints::joint
SCHWARTZ_TEST_BROWSER=1 python3 tests/toolkit_motors.py
```

The [browser tests](../tests/toolkit_motors.py) spin an offset mass on a free hinge and verify that a second rotor reaches its 35-degree twist stop. The Rust tests cover torque and acceleration caps, braking, reverse motion, angular momentum and breakage. The importer was also checked with an authored velocity drive on the CollisionLab hinge in Unreal 5.9.

The browser build includes the motor solver through the `chaos_limits` feature when the cooked profile has motors. Orientation springs, SLERP, swing drives, skeletal Physics Asset drives, Blueprint target changes and plasticity are outside this adapter. Checkpoints reject motorized joints. The solver uses implicit velocity damping, so transient motion can differ from Unreal.
