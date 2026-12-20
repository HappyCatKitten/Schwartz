# Radial forces and impulses

An Unreal `RadialForceComponent` uses **Object Types to Affect** for both continuous force and `FireImpulse`. Schwartz resolves those types against [body collision profiles](chaos-channels.md) when building the game. A body must participate in scene queries and have a selected object type. Blocking and overlap responses to trace channels do not control this selection.

For a trusted source project with custom channels, use a compatible Unreal editor and the [physics bridges](chaos.md). Run from the engine checkout with a fresh destination.

```sh
./schwartz unreal convert MyGame/MyGame.uproject --physics-bridges --out FieldWeb --json
```

Look for `chaos.fields[].object_channels` in `FieldWeb/schwartz.json`. These numbers match `chaos.channels.filters[body].object`. To retarget a field, edit the array and rebuild the game.

| Which bodies should receive this field? | `object_channels` |
| --- | --- |
| Physics bodies only | `[5]` |
| Pawns and vehicles | `[2, 6]` |
| Unreal's default including destructibles | `[2, 5, 6, 7]` |
| None | `[]` |

The Unreal 5.9 reader follows the object query in `RadialForceComponent.cpp` and the mapping in `CollisionProfile.cpp`. Visibility and Camera occupy slots 3 and 4, so the PhysicsBody **query index** 3 resolves to **channel** 5. The native reader uses the active project's mapping. Without it, the Python exporter resolves the six built-in object types and warns about omitted custom types. A content-only conversion omits the original project's collision configuration. Use the original project for custom channels.

Each field's `ignored` list excludes the owning actor's converted bodies when **Ignore Owning Actor** is enabled. Individual `ignore_radial_force` and `ignore_radial_impulse` settings still work independently. Bodies missing a profile are excluded from filtered fields. Older bundles without `object_channels` keep their previous behavior. Re-export them to capture channel selections.

Fields use fixed world positions and act on converted dynamic bodies. The [Level Blueprint reader](unreal-gameplay.md) can bind FireImpulse to a supported event. Run `python3 tests/toolkit_chaos_fields.py` to check the exporter and cooker without Unreal.
