# Read Level and Actor Blueprints with the editor bridge

`SchwartzFracture` is an editor-only plugin. Its readers inspect geometry
collections, collision responses, Landscape heights and the persistent Level Blueprint and
placed Actor Blueprints. Only open projects you trust. Unreal Editor can run project and
plugin code during startup.

## Generate a saved two-map example

From the repository root, choose a fresh project directory and a compatible
Linux Unreal Editor. These commands were tested with Unreal 5.9.

```sh
export UE_EDITOR=/path/to/Engine/Binaries/Linux/UnrealEditor-Cmd
python3 examples/agent/chaos_fixture.py --gameplay ./CollisionLab
./import-unreal.sh ./CollisionLab/CollisionLab.uproject
```

The optional `--gameplay` flag builds this plugin, creates a Level Blueprint in
CollisionLab, compiles it, saves NextLab and reopens CollisionLab. The generator
checks all eight event paths, including action order, actor and component names,
and the impulse vector. It prints the extracted rules as JSON. Without this
flag the fixture generator creates only the original physics map.

| Event | Action |
| --- | --- |
| BeginPlay | Print “CollisionLab ready”. |
| Trigger entry or exit | Print “Trigger entered” or “Trigger exited”. |
| E pressed | Fire the radial impulse, then print “Launcher fired”. |
| I pressed | Add 500 cm/s upward velocity to the sphere. |
| K pressed or released | Disable or re-enable physics simulation on the sphere. |
| N pressed | Open NextLab through the multi-map launcher. |

`import-unreal.sh` includes `--physics-bridges`. The toolkit builds and caches
the native readers independently of the game's selected runtime modules.
An absolute `SCHWARTZ_FRACTURE_PLUGIN` path to a precompiled
`SchwartzFracture.uplugin` overrides this reader's build. Rebuild older
binaries to include the gameplay reader.

## Scope of the reader

`unreal.SchwartzGameplayLibrary.read_level_rules(world)` returns a JSON string
with `rules`, `variables`, `actors` and `warnings`. It reads existing nodes and connected execution
pins without executing Blueprint functions or creating a missing graph.
The fixture writer is a separate commandlet-only entry point.

The reader accepts BeginPlay, unmodified keyboard presses and releases, and
actor overlap events on placed trigger boxes and spheres. It follows up to
64 instructions per chain, including Branch, Sequence, Delay and scalar
member assignments. See [FlowLab](../../../docs/unreal-gameplay.md#test-variables-and-control-flow)
for an example that exercises both outputs of a branch. It resolves placed component
references and extracts PrintString text, OpenLevel names, FireImpulse,
AddImpulse and SetSimulatePhysics. The browser converter validates these
again before packaging the game. [ActorLab](../../../docs/unreal-gameplay.md#test-two-instances-of-one-actor-blueprint)
exercises two instances with separate values and self calls. The reader exports
keyboard consumption and known priorities. Unresolved stack conflicts are reported.

The separate `SchwartzInputLibrary` inspects player and controller wiring for
the [walking adapter](../../../docs/chaos-character.md#enhanced-input).
The toolkit reads the referenced mapping assets in the editor.

Unsupported nodes, loops, dynamic action arguments and unresolved targets
produce diagnostics. A failed chain is skipped in full. Blueprint inheritance,
arbitrary component graphs, streaming sublevels and C++ gameplay remain
outside this reader's scope.
