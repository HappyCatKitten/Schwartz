# Controls and accessibility

The browser player includes keyboard, mouse, gamepad and touch controls when the game selects `gameplay`. A headless SDK and the static viewer omit the gameplay menus. A game built from the SDK can use its own input layer and assign `engine.input` directly.

## Configure a keyboard

Open **Controls → Configure keys** from the title screen or the pause menu. Select any action and press a letter, digit, arrow, Shift or Space. A key already in use swaps the two assignments. The controls summary, prompts and movement hints update with the new bindings. The mapping follows physical key positions, using the browser’s `KeyboardEvent.code` names. Both Shift keys share a binding.

**Escape** cancels a pending assignment. **Tab** also cancels it and moves focus. **Reset keys** restores just the keyboard defaults. P, K, H, M, G and V are reserved for player shortcuts, including when a particular build omits sound. Tab and Escape keep their original functions.

| Default | Action |
| --- | --- |
| W A S D | Forward, left, back and right |
| Mouse or arrows | Look around |
| Shift | Sprint or boost |
| Space | Jump, swim up or ascend |
| E | Interact or ascend |
| Q | Descend |
| X or click | Throw |
| F | Toggle flight where permitted |
| R | Respawn or return to a checkpoint |
| Escape or P | Pause or resume |
| Tab during play | Performance display |

The keyboard stays inside a dialog until it closes. Escape returns to the previous menu. Buttons show a focus outline. The objective uses a polite live region. The canvas remains a visual game world. Screen readers can read the menus and progress, but the game does not provide nonvisual navigation through the world.

## Motion and contrast

**Settings → Accessibility → Motion** defaults to **System**, which follows the browser’s reduced-motion preference, including changes while the player is open. **Reduced** freezes the menu world clock, removes cosmetic walking bob and disables interface transitions. It keeps necessary camera movement, jumps and player-driven turns. **Full** restores standard motion. The benchmark orbit still runs when explicitly requested.

**High contrast** strengthens menu and HUD backgrounds, borders, secondary labels and focus rings. The browser stores these choices and bindings alongside graphics settings under the game’s title when local storage is available. If storage is blocked, the controls still work for the current page. **Reset settings** restores the original keys, motion policy, contrast and graphics settings. The native player supports `--reduced-motion` and the SDK exposes `engine.setReducedMotion(true)`. Native keyboard assignments remain fixed.

## Check the behaviour

```sh
python3 build.py --game games/highline/game.toml --modules checkpoint --compact \
  --out dist/highline.html --sdk dist/highline.mjs
python3 tools/serve.py . --port 8080
```

From a page on the same origin in a fresh browser profile, run the [browser tests](../tests/controls_web.mjs).

```js
const checks = await import("/tests/controls_web.mjs")
await checks.testControls("/dist/highline.html")
await checks.testMotion(await import("/dist/highline.mjs"))
```

The controls test exercises focus return, swapping, cancelling, resetting, a page reload and narrow layout. The motion test compares two independently running games. In the 60-frame Highline test, vertical camera positions differed on 58 frames by at most 19 mm, horizontal positions were identical, and every ten frames the simulation checkpoints matched byte for byte.
