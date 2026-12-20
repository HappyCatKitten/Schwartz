# Bounded graph cook and resident zoom

The opt-in `--bounded` profile spends extra geometry to constrain projected
error. The [six-scan measurement](bounded.json) uses the existing Smuggler’s
Cove cliffs and two authored sand fallbacks. Each build ran 241 positions per
scan. All six baseline archives rebuilt byte-for-byte from the staged sources.

| Scan slot | Original peak px | Bounded peak px | Original mean triangles | Bounded mean triangles |
| --- | ---: | ---: | ---: | ---: |
| 9 | 0.794 | 0.474 | 29,903 | 34,848 |
| 12 | 0.943 | 0.403 | 28,937 | 33,130 |
| 15 | 0.775 | 0.376 | 26,072 | 30,804 |
| 24 | 0.781 | 0.459 | 43,718 | 51,547 |
| Sand 01 · 44 | 0.932 | 0.128 | 51,976 | 66,083 |
| Sand 04 · 46 | 2.134 | 0.154 | 50,427 | 68,815 |

The original run had one projected pair above 2 px on Sand 04. Across
6,030,264 bounded pairs the peak was 0.474 px with none above 2 px.
The peak selected bound was 1.9992 px rounded up. Total submitted geometry
in the resident cut increased from 55,679,947 to 68,740,508 triangles
(+23.46%). The six SCMESH archives grew from 15,004,420 to 15,757,741 bytes
(+5.02%) before HTTP compression. Draw counts cover whole isolated meshes.
This CPU test does not estimate GPU time, frame rate or final pixel colours.

The [interactive graph](https://happycatkitten.github.io/Schwartz/extras/quality.html#pair/bounded) shows all 241 positions for each scan. Each `zoom` row in the JSON holds the largest sampled error in pixels, triangles, tested pairs and a flag for exact geometry. Exact frames use the full leaves. They have no coarse surface to compare. Frame 68 on Sand 04 was the only position where the old build exceeded two pixels.

## What changed in a full scene

A [separate WebGPU comparison](bounded-views.json) checks both cooks against the complete six-scan shoreline with the same core SDK. Both use a half-pixel Full target. The five 864 × 486 camera tracks keep the same opaque depth edges, and their worst colour and motion errors are unchanged. The two outputs differ slightly in the count of low-amplitude pixels. At Bay the original has 29 changed pixels and the bounded version has 34. No channel there differs from the full mesh by more than one code value. Over all five moving tracks the original draws 17,994,000 triangles and the bounded version draws 18,045,220. The additional geometry is more useful on an isolated zoom than on this film. The public tour keeps the original archives and the improved shared storage policy.

To reproduce, build the same SDK with `geometry_traversal,geometry_residency,render_graph` in addition to the Cove modules. Package two scene directories with `host.py --geometry`, one using the original `--sand` archives and one built with `--sand --bounded`. The renderer and all other assets should match. Run from the project root.

```sh
for profile in standard bounded
do
  node tests/showcase/cove_shore.mjs --site "$sites/$profile" --hardware \
    --width 864 --samples 16 --steps 12 --travel 6 --cases resident,baseline \
    --out "$profile.json" --save "$profile-images"
done
python3 benchmarks/Hierarchy/bounded_views.py standard.json bounded.json
```

## Scope of the checks

Both profiles use the same 1280 × 720 pinhole projection, 720 px focal length
and a 2 px target. Identical root bounds give the same camera path for each
pair. The camera approaches from 2,048 radii to one quarter radius and returns,
with a small lateral offset. All pages are resident. Frustum rejection stays
off so every cut must cover the entire source exactly once. Every camera step
checks nonoverlap, complete source coverage and the selected error threshold.

For each parent and its full-detail leaves the audit samples corners and
centroids on up to 512 triangles per material in each direction. It projects
pairs of same-material points when both are inside the viewport. The two
authored roots also require matching orientation. Counts differ with topology
and the selected detail. The sampled audit can miss local peaks. The cooker
uses a separate envelope for selection.

* The four generated hierarchies passed 83 parent-to-children comparisons of
  directed exterior edges with full attributes, chart counts and seam counts.
  The bounded cook contracted 11,576 paired seam segments.
* The mirrored UV test animates a second 241-step zoom through nine material
  strips. Each changed cut checks oriented edges, winding, signed UV area,
  normals, tangents and covered area per material.
* The two authored sand roots are independent meshes. They switch atomically
  to two exact leaves. Their silhouettes, texture parametrization and chart
  topology can differ. The fallback check requires valid material IDs and
  same-facing surface witnesses in both directions. It does not certify
  identical texture appearance or chart topology across that switch.
* Streaming or memory pressure can keep a coarser parent visible. Check
  `Cut::limited`, `Cut::fallbacks` and `Cut::max_error_px` in a real game.
  The full-scene shoreline tests cover a different question.

## Using the cook

```sh
cargo test --locked --no-default-features --features clusters,levels --lib --example instance_geometry
cargo run --release --no-default-features --features clusters,levels --example cluster_bench -- \
  --bounded --compact --model scene.scw --mesh 0 --audit-all --out scene.scmesh
cargo run --release --no-default-features --features clusters,levels --example cluster_bench -- \
  --zoom scene.scmesh
```

Use `--zoom-proxy` for one authored root with two exact leaves. The reference
mode `--reference` records an overrun instead of failing the command. Use it
only on the baseline. A graph with no actual transition cannot qualify a zoom.

Run the paired test against a workspace with the original `--sand` stage.
It validates source digests, builds each archive in temporary storage and
writes a new report. It leaves the staged assets unchanged.

```sh
python3 benchmarks/Hierarchy/bounded.py "$cove" --out bounded-result.json
```

For a new showcase build add `--bounded` to the SDK stage. The command
below replaces the local geometry stage. The ordinary `--sand` command
keeps the historical profile.

```sh
python3 examples/showcase/rebuild.py cove --work "$cove" --stages sdk,pack --sand --webgpu --bounded
```

## Error accounting

`build_graph_bounded(mesh, options, compact)` retains full-resolution leaves
and the original SCMESH format. Every surviving face keeps its initial
orientation through all reductions. A contraction must preserve the winding
of every surviving face and any nonzero UV area sign. Geometric borders stay
fixed. Material transitions, hard creases and mirrored tangent discontinuities
can lose points only on their straight segments. Same-material charts may
contract in pairs with the contour displacement included in their error.

For a shared projection the old and new fans have the same directed rim.
A one-turn fan lets the cooker evaluate the height difference at its
piecewise-linear extrema, including crossings of old and new spokes. An
ill-conditioned projection uses a containing slab or the contracted edge
length. Affected triangles inherit the maximum error of their prior fan.
Conservative compact pages require fixed positions and exact normal values
along exposed and chart edges, no position collisions and valid orientation.
The page includes any interior snap displacement in its error. Unsafe pages
use ordinary lossless storage.

A separately authored fallback uses a same-facing target triangle for each
source triangle. Its three closest corner witnesses on that target give a
bound over the whole source triangle by convex interpolation. Dyadic
subdivision tightens loose bounds. Both directions and all material groups
participate. The original sampled-distance alignment check remains separate.

For a centered perspective camera with square pixels, set `View::focal_px`
to the camera focal length, then call `view.for_viewport(width, height)` once
before `Cut::update`. This accounts for larger corner displacement. If a
host only accepts the radial target, divide the desired pixel budget by
`1 + (width² + height²) / (4 × focal_px²)` before setting it. The standalone
zoom applies this correction in both profiles. Other hosts retain their
existing thresholds. Use the corrected scale only for rigid geometry and a
positive near plane.
