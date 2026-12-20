# Hierarchical geometry

Schwartz can turn one large static mesh into a directory of independently decodable pages. The first page contains a coarse version of the entire object. As the camera approaches, the renderer replaces individual patches with more detailed ones. If a replacement is still loading, the old patch covers it.

Choose **`clusters`** for the [offline builder and CPU traversal](../src/cluster.rs). This brings in `geometry` and `culling`. Choose **`virtual_geometry`** for the [renderer integration](../src/virtual_geometry.rs), including the bounded cache. These features are optional.

## Try it locally

Run the following from the engine directory. The procedural test does not need external assets. The output filenames must be unused.

```sh
cargo run --release --features clusters --example cluster_bench -- \
  --grid 512 --compact --audit --out hills.scmesh --proxy hills.obj
```

An independent game can use either a complete file or a range reader. The optional proxy is the complete root mesh, useful for authoring a level or as a fallback. For a model, use a local static OBJ or GLB accepted by the [model importer](models.md).

```sh
cargo run --release --features clusters,models --example cluster_bench -- \
  --model cliff.glb --weld --compact --audit-all \
  --out cliff.scmesh --proxy cliff.scw
```

The `.scw` proxy has one noncolliding custom actor with an identity transform and a free camera. It preserves the input coordinate system. Attach the corresponding `.scmesh` file to that custom geometry slot for finer levels. A standalone `.scw` contains only the coarse proxy. For `.scw` output from a procedural grid, add `levels` to the Cargo features. `models` already implies `levels`.

| Argument | When to use it |
| --- | --- |
| `--leaf 768` | Set the maximum triangles per leaf. Valid values are 32 through 4,096. Larger leaves lower the page count and increase the cost of each fetch. |
| Default weld | Combine only vertices with identical position, normal, UV coordinates, tint and style. |
| `--no-weld` | Preserve separate source vertex identities even when attributes match. |
| `--drop-collapsed` | Remove exactly collapsed triangles before building. Leaves UVs, other vertex data and narrow nonzero faces intact. See [the four-model comparison](reuse.md). |
| `--weld` | For triplanar or untextured scans. Merge coincident positions with equal tint and style, discard UVs and recompute smooth area-weighted normals. This intentionally removes hard shading seams. |
| `--compact` | Quantize positions on one mesh-wide lattice and encode normals in 22 bits. Pack triangle strips when smaller. Omit for lossless vertex attributes. |
| `--graph` | Weight triangle connectivity when choosing page boundaries. Coarsen aligned edges on both sides of an internal UV, normal or material seam together. |
| `--model scene.scw --mesh 3` | Read custom mesh slot three from a level or detail bundle with the `levels` feature. Slots start at zero within the supplied file. |
| `--model mesh.scmesh` | Rebuild from every decoded leaf of a previous hierarchy. Any prior quantization remains in the source. |
| `--pages 512 --triangles 120000 --error-px 2` | Set working pages, drawn triangles and refinement target for the distance, orbit and audit cuts. A zero error target fills the available budget. |
| `--motion` | Separately replay shallow and steep approaches with and without history. This uses the fixed one-pixel [motion protocol](../benchmarks/Hierarchy/README.md#camera-motion). |
| `--audit` | Compare all replacement boundaries and sample up to 8,192 triangles per direction for each geometric error check. |
| `--audit-all` | Check all triangle corners and centroids in both directions. This extra offline work can take several seconds on million-triangle assets. |

The [example](../examples/cluster_bench.rs) decodes every page, visits six camera distances and times a resident traversal. Its optional [geometry audit](../examples/cluster_bench/quality.rs) runs after timing. File writes use create-new semantics so existing files are preserved.

## Page selection in Rust

An application with its own renderer can use the selection code separately. Keep the `Cut` between frames. With a perspective camera, `focal_px` is half the viewport height divided by the tangent of half the vertical field of view. Convert the camera and frustum to the mesh's local coordinates first.

```rust
use schwartz::{
    cluster::{Catalog, Cut, View},
    math::{Frustum, V3},
};
use std::collections::BTreeSet;

fn select(
    catalog: &Catalog,
    cut: &mut Cut,
    eye: V3,
    frustum: &Frustum,
    ready: &BTreeSet<u32>,
) {
    let view = View {
        eye,
        frustum: Some(frustum),
        focal_px: 720.0,
        threshold: 2.0,
        pages: 256,
        triangles: 80_000,
    };
    cut.update_bounded(
        catalog, view,
        |id| ready.contains(&id),
        |_| false,
        16 * 1024 * 1024,
    );
}
```

1. Read the first `HEADER_BYTES` bytes, then use `Catalog::prefix_len` to size the directory request. `Catalog::parse` accepts the directory prefix alone. Keep the directory resident.
2. Load `ROOT`, page zero. `catalog.nodes[id as usize].range()` is the absolute half-open file range. Pass exactly that slice to `catalog.decode(id, page_bytes)`. With an in-memory archive, `catalog.mesh(id, file_bytes)` does the slicing.
3. Call `update_bounded` with a residency predicate and a conservative hidden-subtree predicate. Return `true` from the latter only if no part of the node's full-detail box is visible. For frustum culling alone, use `|_| false`.
4. Pin `cut.keep` and queue `cut.requests` in order. A page becomes ready after successful decoding and GPU upload. Submit `cut.draw`. Keep a parent whenever a visible child is missing. Release stale pages only after protecting the new working set.

The traversal plans the ideal cut independently from decode order, then admits reads only below ready parents. `cut.working_bytes` counts vertices and 32-bit indices for the currently drawable or requested working set, including pending pages, siblings and fallback ancestors. The page cap uses the same accounting. Invisible children consume no slots. A visible root is indivisible, so configure at least `catalog.nodes[0].gpu_bytes()`, one page and the root triangle count. GPU driver bookkeeping, the compressed file, staging buffers and CPU metadata are separate costs.

The traversal expands the largest projected error first. The stopping estimate uses nearest distance to the subtree box and a local surface-deviation estimate. A 15% hysteresis band helps when a camera hovers near a split. Set the threshold to zero to request maximum detail subject to budgets. `cut.limited` counts refinements blocked by a budget. `cut.fallbacks` counts splits waiting for data. `cut.max_error_px` is an estimate on the pages actually drawn.

## How boundaries survive

The [builder](../src/cluster/builder.rs) splits by the longest extent of triangle centroids. Each source triangle belongs to one leaf. A parent combines both child replacements before simplifying the result. Shared edges inside the parent can then collapse, while the parent boundary stays fixed.

The [simplifier](../src/cluster/simplify.rs) permits a vertex to disappear only if its incident triangles form a single oriented disk. It contracts onto an existing endpoint, checks the edge link, rejects face inversions and protects UV orientation. Disjoint contractions run in waves. Each surviving vertex keeps its attributes. On an open patch the builder reserves extra interior samples alongside the fixed edge vertices. Dense borders and material discontinuities can force a coarse page to exceed the requested leaf count.

The error estimate measures discarded samples against the replacement fan, accumulates successive contractions and combines local and inherited deviations. This gives a practical priority for refinement. It does not bound every possible surface location or lighting change.

The optional compact encoder uses one binary step per axis across the whole asset. A page stores integer offsets from its own anchor, so two pages reconstruct a shared point identically. The encoder retries with finer precision if a source face would flatten, invert or rotate too far. Use the lossless path if the asset contains extremely thin features that prevent quantization. Distinct asset files can use different lattices. Keep adjoining surfaces in one hierarchy or use lossless storage where alignment between files matters.

## Graph partitions for textured scans

Use `cluster::build_graph(mesh, options)` or `cluster::build_graph_compact(mesh, options)` to opt in at cook time. Both take the existing `BuildOptions` and write the same `SCMESH` version 1. Readers, shaders and page caches need no new feature. For an existing textured level, keep full source attributes by omitting `--weld`.

```sh
cargo run --release --locked --features clusters,levels --example cluster_bench -- \
  --model tier2_0.scw --mesh 9 --leaf 4096 --graph --audit-all --motion \
  --out cliff.scmesh
```

The [partitioner](../src/cluster/graph.rs) links triangles across consistently oriented geometric edges. Separating a smooth chart costs more than cutting at an existing attribute seam or crease. Each split starts with a spatial median, scores nearby cuts incrementally and moves faces only when retained edge weight improves. Capacity limits bound tree depth even for unrelated islands. The graph exists only during cooking.

The [simplifier](../src/cluster/seams.rs) keeps distinct vertex records at a shared position. A seam with two sides can shorten along an existing edge if both sides can contract together. Each chart uses its own endpoint UV, normal, tint and style. A tip must remain attached to its chart. Material conflicts, link violations, face flips and changes of UV orientation block the contraction. Open edges, ambiguous fans, seam junctions and page exteriors remain fixed. Coincident positions are matched before quantization. Set `BuildOptions::weld` to `false` for independent sheets which happen to coincide. This also prevents matching attribute variants across unindexed triangles.

With `--graph --audit`, every replacement must preserve its directed exterior edge multiset including all attributes and its connected attribute chart count. An internal seam may lose segments on both sides. The audit also reports the original chart count, paired seams and unmatched half edges. The [comparison](../benchmarks/Hierarchy/README.md) includes complete surface samples, the cost of retaining dense UV islands and measured page transfer in Smuggler’s Cove. The graph takes extra CPU time and memory to construct. It can trade a rougher first page for a smaller download.

### Whole-object fallbacks for dense seams

When UV charts leave too many corners pinned, `cluster::build_graph_with_proxy(mesh, options, proxy, error)` accepts a separately authored root. Supply the same model space, material mapping and a geometric error estimate in local units. The root box covers both meshes. Its error is at least the maximum child error. The existing `Cut` replaces the entire root when every visible child fits and is available. Children keep their ordinary graph boundaries.

The two root silhouettes and their UV charts can differ. This is safe only when replacing the whole object. Avoid using an independent fallback for one tile of a continuous landscape unless its exposed edges agree with the surrounding tiles. The builder checks mesh structure and counts. Callers must verify alignment, appearance and material compatibility. A change of silhouette or shading at the transition is possible.

This constructor accepts `leaf_triangles` from 32 to 65,536. Large leaves can avoid paying for redundant intermediate levels when simplification stalls, at the cost of larger fetches and GPU uploads. A root must fit one page and have no more triangles than its immediate replacement. Source detail must occupy at least two pages. See the [Cove measurements](../benchmarks/Hierarchy/README.md#dense-seams-in-sand).

## Lossless page compression

Pass a complete archive through `cluster::repack_pages(&bytes)?` before splitting it into compressed responses. This optional offline pass validates every page. It keeps existing compact pages intact and uses the new encoding only where the raw page shrinks. The [Cove measurements](../benchmarks/Hierarchy/README.md#lossless-page-compression) include transfer sizes after gzip. Actual savings depend on the input and compressor.

The [byte-plane codec](../src/cluster/planes.rs) preserves node IDs, bounds, errors, triangle order and every attribute bit. It shares exact positions across seams without merging their UVs, tangents, materials or normals. Integer deltas between successive float words are split into byte planes. A separate normal predictor stores a signed byte triple plus the exact correction to each predicted float. It falls back to the original 12 bytes if any component needs a larger correction. Indices use a zero to introduce the next vertex and a backward distance for references.

The directory stays at SCMESH v1. The new page begins with `0x7fc1c002`, a reserved NaN in the old first-coordinate field. A current reader accepts legacy, compact and byte-plane pages in one file. Older readers cannot decode the new marker, so deploy the updated SDK with any repacked data. Rebuild ranges and transfer hashes from the repacked file. Each page still decodes independently with only the usual vertex and index storage. No new shader, GPU buffer or transport protocol is required.

## Measurements from the sample builds

These are byte counts for the supplied cooker with its default leaf limit. The two scans used `--weld --compact`. The 512 by 512 procedural grid used `--compact`. See the [source credits](assets.md) for the original Poly Haven scans. Raw size here means the prepared mesh with 48-byte vertices and 32-bit indices. The archive includes every level and the directory. Startup includes the directory and root page, excluding the application and any independently packaged proxy.

| Input | Full triangles | Root triangles | Pages | Raw bytes | Archive bytes | Startup bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Coastal Cliff 02 | 943,284 | 2,714 | 4,095 | 34,012,416 | 15,294,467 | 293,686 |
| Boulder 01 | 66,122 | 638 | 255 | 2,380,488 | 953,253 | 20,336 |
| Procedural grid | 524,288 | 2,462 | 2,047 | 18,923,568 | 8,142,389 | 164,048 |

The cliff archive initially needs 1.92% of its bytes with a range-capable reader. An embedded game already contains the full payload. Its cache still avoids decoding and uploading every page.

The offline audit found identical exterior directed edges, including all vertex attributes, for every parent and its two replacements across 2,047 cliff, 127 boulder and 1,023 grid splits. The next table measures the cliff against its source. `R` is the radius of the root box's bounding sphere. The eye is offset along +Z and raised by 0.05 R. All geometry is considered. The selection uses a 720-pixel focal length, 2-pixel target, 120,000 triangles and 512 pages.

| Cut | Triangles | Samples | Mean distance | 95th percentile | Max distance | Peak angular estimate |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Root only at 4 R | 2,714 | 3,783,992 | 0.190592 | 0.554365 | 1.525437 | 12.64 px |
| 4 R | 43,498 | 3,947,128 | 0.014821 | 0.046633 | 0.177650 | 1.48 px |
| 2 R | 86,154 | 4,117,752 | 0.007472 | 0.024270 | 0.115053 | 1.88 px |
| 1 R | 119,872 | 4,252,624 | 0.005156 | 0.017227 | 0.084110 | 2.40 px |
| All leaves at 1 R | 943,284 | 7,546,272 | 0.0000004 | 0.0000013 | 0.0000033 | 0.0001 px |

Each triangle contributes three corners and its centroid. The audit measures distance to the nearest point on the other surface, in both directions. Distances are in local mesh units. The last column estimates angular displacement from distance times focal length divided by eye distance. These maxima cover the samples. They do not measure rendered pixel differences. The close view reaches its triangle budget and exceeds the 2-pixel target.

## Eight-million-triangle stress test

The larger procedural trial uses the same algorithm with four times as many cells along each axis. The grid already uses shared vertex IDs, so it can skip the optional duplicate-vertex search.

```sh
cargo run --release --features clusters --example cluster_bench -- \
  --grid 2048 --compact --no-weld --audit
```

On one CPU thread of the test Linux host, the 8,388,608-triangle input occupied 302,186,544 bytes before packing. Building took 19.06 seconds. The 15-level archive used 123,130,633 bytes across 32,767 pages. Parsing the directory took 4.24 ms. The directory and 8,774-triangle root together occupied 2,224,273 bytes. Every one of the 16,383 parent replacements passed the boundary check. The larger trial used the sampled distance audit.

At 4 R the selector chose 36,592 triangles. At 2 R it chose 68,940. At 1 R it chose 119,678. A separate orbit with frustum tests averaged 6.65 microseconds of CPU selection over 1,080 poses, with 97 pages and 102,448 triangles per pose on average. This trial treated pages as already resident. Disk access, transfer, GPU upload and rasterization were excluded.

## Format and constraints

`SCMESH` version 1 uses a 64-byte header and a breadth-first directory of 64-byte records. The header includes the node count, complete file size, source triangle count and directory checksum. A node contains its subtree box, error, hierarchy links, counts, absolute page range and checksum. CRC-32 detects accidental corruption of the header, directory and individual pages. It provides no authenticity guarantee. The reader validates hierarchy links, nested bounds, sizes, contiguous ranges and counts, then verifies each requested page before accepting its attributes and indices.

The [lossless codec](../src/cluster/codec.rs) stores only the varying bit span of each float channel relative to a reference value. The [compact codec](../src/cluster/compact.rs) additionally packs lattice offsets and octahedral normals. [Strip coding](../src/cluster/strips.rs) can reference an oriented edge of the previous triangle and encode just its third corner. Nonmanifold edges start new runs. The result always decodes into ordinary indexed triangles.

This implementation handles static triangles, CPU traversal and standard indexed GPU draws. It has no hardware-specific mesh shader requirement. A single asset is limited to 16,777,216 input triangles, 262,143 pages, 65,536 triangles in one decoded page and 1 GiB of packed data. The OBJ and GLB loaders have their own smaller limits. Build large assets offline. Open boundaries, disconnected panels and split normals may constrain simplification enough to require separate mesh assets. Existing cracks in the input are preserved. Dynamic topology and skeletal deformation require separate paths.
