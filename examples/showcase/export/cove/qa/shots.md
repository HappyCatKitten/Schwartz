# Smuggler’s Cove camera notes

For a single still, try **Corsair** first. The three tall masts rise above the cliff line, with the fort just aft of the ship. For a layered harbor view, **Inner harbor** separates the pier, three masts, two headlands and the tower across the channel. **Secret landing** brings the camera down to the shore with a rowboat and a tall ship in the same frame.

Use the original Unreal XYZ axes in meters, with Z up. Eye and target are world points. The glTF equivalent swaps Y and Z. FOV is horizontal for a 16 by 9 frame. In a vertical-FOV renderer, use `2 * atan(tan(horizontal / 2) * 9 / 16)` in radians. All shots keep a level horizon.

The twelve stills below correspond to `shots.json` and the diagnostic contact sheet `shots.jpg`, reading left to right and top to bottom. Each is the midpoint of a separate move in `routes.json`. These are additional camera studies. The project author’s camera is preserved in the scene as `CineCameraActor_0`.

| # | Shot | Eye in m | Target in m | FOV | Duration | Checked clearance |
|---|---|---|---|---|---|---|
| 1 | Corsair | -534, -154, 12 | -454, -115, 18 | 56° | 10 s | 7.92 m |
| 2 | Harbor approach | 237, 470, 11 | 162, 398, 13 | 48° | 9 s | 7.92 m |
| 3 | Ramparts | 89, 158, 22 | -13, 151, 12 | 48° | 9 s | 7.92 m |
| 4 | Inner harbor | -91, 192, 12 | -7, 159, 12 | 50° | 10 s | 6.81 m |
| 5 | Gantry | 13, 82, 5.4 | 8, 131, 8.3 | 64° | 6 s | 2.39 m |
| 6 | Guard post | 327, 166, 29 | 290, 205, 20 | 67° | 7 s | 1.96 m |
| 7 | Secret landing | -251, -270, 10.1 | -304, -243, 6 | 56° | 8 s | 1.23 m |
| 8 | Fortress | -335, 138, 29 | -248, 55, 33 | 55° | 10 s | 7.92 m |
| 9 | Tideway | 226, 481, 8 | 161, 390, 13 | 51° | 9 s | 6.46 m |
| 10 | Westward | -484, -192, 8 | -457, -124, 18 | 61° | 9 s | 6.46 m |
| 11 | Island passage | -526, -169, 19 | -448, -114, 17 | 56° | 9 s | 7.92 m |
| 12 | Last anchorage | -70, 222, 16 | -6, 157, 12 | 51° | 9 s | 7.92 m |

## Sequence and framing

For a 30-second pass, open on Corsair for seven seconds, cut to Gantry for four, drift past the Guard post for four, reveal the Inner harbor for seven and finish with Secret landing for eight. Trim the ends of the longer moves to maintain the original motion speed. Hard cuts keep the geography coherent. The camera positions are hundreds of meters apart.

1. **Corsair** — Keep the full pinnace under sail to the left of the island fort. A slow rise separates the hull from the cliff.
2. **Harbor approach** — Trace the bow of the Dutch ship against the mouth of the bay. Keep the second ship visible between the rigging and the headland.
3. **Ramparts** — Follow the bare spars as the western towers clear the rigging at upper right. Use the darker cliff as a counterweight to the hull.
4. **Inner harbor** — Frame the moored pinnace between the left pier and the eastern watchtower. Keep clear sky behind the tallest mast.
5. **Gantry** — Slide the jetty and moored dinghy through the left third. Let the tall ship remain visible on the right.
6. **Guard post** — Move across the gun carriage. Preserve a clear gap between the distant ship and the end of the cannon.
7. **Secret landing** — Connect the near rowboat, the timber pier and the fully rigged pinnace. The small foreground boat emphasizes scale.
8. **Fortress** — Track the four towers along the ridge and let the cliff fill the foreground. Favor the denser shrub meshes here.
9. **Tideway** — Keep the Dutch sails lit against the island and preserve sea room beneath the hull for its reflection.
10. **Westward** — Rotate toward the stern with the fort on the left and open water to the right. Leave headroom for the pennant.
11. **Island passage** — Lift from the near broadside into a view of the fort and second ship on the horizon. Keep the sails below the upper edge.
12. **Last anchorage** — Show the two boats at the landing beyond the stern. The pale fort peeks through the rigging.

## Playing a move

Interpolate `eye_bezier` and `target_bezier` independently. Each contains the start, the quadratic control point and the end, in that order. At normalized time t, set `u = t*t*(3 - 2*t)`. For either triple A, C, B, evaluate `(1-u)^2*A + 2*(1-u)*u*C + u^2*B`. Normalize target minus eye to get the forward vector. The midpoint is also stored explicitly under `hero`. Each angle holds its focal length constant.

The authored sea plane is about 0.456 m above world zero, extending well beyond the terrain’s ±508 m square. Keep the water visible beyond the terrain border, especially for Corsair and Island passage. Their camera eyes are offshore, outside the terrain grid. The original directional light points along (0.064, −0.850, −0.523) in UE axes, so the direction **toward** the sun is approximately (−0.064, 0.850, 0.523). Harbor approach catches light on the sails. In Corsair, watch the separation between shaded canvas and distant cliffs.

## What was checked

The route checks use oriented bounds for 164 static mesh placements and 463 foliage instances, the final terrain cell heights, and the original flat ocean. Each terrain cell is conservatively solid up to its highest vertex. The minimum reported distance subtracts half the maximum sample step to cover the continuous path between checks. The search radius is capped at eight meters, so values near 7.92 m may have more room. These are geometric camera-center clearances. Allow margin for animated wave displacement and wind, and keep the near plane small around the gun and pier.

The contact sheets use imported geometry and simple identification colors. They test framing, camera motion and placement only. Review actual light, exposure, fog, vegetation cutouts, reflections, waves and texture detail in Schwartz before choosing release captures.
