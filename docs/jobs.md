# Bounded background jobs

Enable the optional `jobs` feature for a [Rust priority queue](../src/jobs.rs) and [browser page workers](../web/jobs.js). Each works independently. Neither needs a renderer or third-party dependency.

## Rust

A native `JobPool` runs closures on a fixed number of sleeping worker threads. Keep each `Job<T>` handle until you want its result. Poll it from a frame loop with `try_take`. Submitted closures and their results must be `Send + 'static`.

```rust
use schwartz::jobs::JobPool;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut pool = JobPool::with_budget(2, 64, 32 * 1024 * 1024)?;
    let mut job = pool.submit_bytes(10, 64 * 1024, |stop| {
        let mut tile = Vec::with_capacity(64 * 1024);
        for row in 0..256_u16 {
            if stop.is_cancelled() { break; }
            tile.extend((0..256_u16).map(|x| (x ^ row) as u8));
        }
        tile
    })?;

    loop {
        pool.pump(1);
        if let Some(result) = job.try_take() {
            assert_eq!(result?.len(), 65536);
            break;
        }
        std::thread::yield_now();
    }
    pool.shutdown();
    Ok(())
}
```

In a game, poll once per frame instead of looping. Apply successful results on the game thread after checking that the destination still belongs to the same asset or scene.

- `JobPool::new(workers, capacity)` sets a count limit. `with_budget(workers, capacity, bytes)` adds a byte limit. Native pools accept up to 64 workers. Zero selects caller-driven execution.
- `submit(priority, work)` reserves a slot. `submit_bytes(priority, bytes, work)` also reserves your estimate of peak memory for captures, working data and output. Larger priorities start first. Ties use submission order. A running job keeps its worker until it returns.
- Both queued and running jobs occupy slots. A successful unread result keeps its slot and bytes until collected or dropped. Submission returns `Full` or `ByteLimit` immediately when the requested budget is unavailable. These limits rely on accurate estimates. They cannot constrain allocations inside application code.
- `try_take()` returns `None` while pending and after the single result has been taken. Native `wait()` blocks. Avoid waiting on a job that needs the same worker or a manual queue with nobody pumping it.
- `cancel()` or dropping the handle removes queued work. Running callbacks must check `stop.is_cancelled()` between chunks. Their result is discarded if cancellation wins. `shutdown()` and pool drop reject new work, cancel pending tasks and join native workers. A callback ignoring cancellation can delay shutdown. Unwinding panics yield `JobError::Panicked`. A build using `panic = "abort"` still exits on a panic.
- `pool.stats()` reports queued and running counts, reserved slots and bytes, completions, cancellations, panics, rejections and shutdown state.

On Wasm, the Rust pool uses `pump(limit)` regardless of the requested worker count. Each pump runs at most that many whole callbacks on the caller. Keep individual callbacks short. Pumping a threaded native pool does nothing. For browser asset reads use the separate worker API below.

## Browser and Node

```sh
python3 build.py --sdk-only --modules jobs --sdk dist/jobs.mjs
```

```js
import {PageJobs} from "./dist/jobs.mjs"

const pool = new PageJobs({workers: 2, capacity: 256, bytes: 32 * 1024 * 1024})
const source = pool.embedded("AAECAwQF")
const controller = new AbortController()
try {
    const bytes = await source.get(2, 3, controller.signal, 10)
    console.log([...bytes]) // [2, 3, 4]
    console.log(pool.stats())
} finally {
    source.close()
    pool.close()
}
```

A renderer SDK built with `jobs` automatically shares one lazy `engine.jobs` queue among virtual geometry, partition and texture streaming. Mount assets through the normal engine APIs. Use `engine.jobStats()` for diagnostics. `engine.dispose()` cancels pending requests, revokes worker URLs and terminates the workers.

The example shows the default limits. Choose 0–8 workers, a positive descriptor capacity and a positive active byte limit. A higher fourth argument to `get(offset, length, signal, priority)` runs earlier. Priority defaults to zero. A full queue or a page larger than the byte budget rejects with `RangeError`. The maximum range is 24 MiB. The budget counts requested output bytes in flight. It excludes the original asset, encoded slices, decoder temporaries and results already handed to the application.

| Input | Processing |
| --- | --- |
| `pool.embedded(base64)` | Only aligned base64 groups covering the requested bytes are sent to a worker. |
| `pool.source(blobOrFile)` | A sliced Blob is read in a worker. |
| `pool.source(url)` | The worker issues a single exact HTTP range read. Serve over HTTP(S) with a stable size and ETag. |
| `pool.source(bytes)` | A view of the existing `Uint8Array` or `ArrayBuffer` stays on the caller. |
| `pool.source({size, read})` | The application callback receives `(start, length, signal)` directly and must honor cancellation. |

Raw byte views and custom readers bypass worker scheduling. The queue leaves application buffers attached. Workers return typed arrays by transferring the backing buffer. The [range reader](../web/pages.js) verifies status 206, offsets, total size, Content-Length when present and ETag consistency, including simultaneous first reads. It counts bytes as the response streams in, stops oversized bodies and rejects short ones. HTTP reads have a 15-second deadline. Cross-origin hosts must expose Content-Range and ETag headers to the browser.

Cancel one request with `controller.abort()`. `source.close()` stops the entire source. Queued jobs leave immediately. A cancelled active worker keeps its byte reservation until a reply or retirement. Duplicate and late replies cannot satisfy another read. `pool.stats()` distinguishes worker reads, fallback reads, transferred payload bytes, pending slots, completed reads, cancellations, failed calls and rejected submissions.

Workers start only when scheduled work arrives. A browser without workers, a restrictive `worker-src` policy, or Node without a global `Worker` uses the same range checks inline. Large inline base64 decodes yield between chunks. The scheduler waits for a worker's ready message before dispatching. If a worker crashes after dispatch, the current read fails and later requests can use the fallback. No automatic retry repeats a possibly completed network request.

## Surface uploads

With both `jobs` and `surfaces`, `mountSurfaces` starts two independent reads. The same bounded pool decodes their WebP blobs in workers and transfers image bitmaps back. Hosts without worker bitmap decoding use a local decode. A completed layer can upload while a slower layer is still loading. Its original array index is preserved. Progress counts finished files. Failed loads keep the previous set mounted.

The loader submits at most two base-level copies and 4 MiB of RGBA8 data per burst. Large images are split into horizontal strips. WebGPU waits for earlier submissions inside the loader, and WebGL 2 gives the browser a frame boundary between large strips in visible tabs. Drawing stays independent. The burst limit excludes mip generation, table writes, driver allocations and the size of decoded bitmaps. The worker byte budget reserves compressed input. A single larger blob uses the full reservation.

`engine.jobStats()` reports cumulative `workerImages`, `fallbackImages`, `surfaceCopies`, `surfaceBytes`, `surfaceYields`, `maxSurfaceBurst` and `maxSurfaceCopies`. With profiling, per-frame samples include `jobs_running`, reserved `job_bytes` and cumulative `surface_copies` and `surface_upload_bytes` when surfaces are enabled. See the [slow-load test and measured intervals](../benchmarks/Surface/async.md).

## Verification

```sh
cargo test --lib --features jobs
cargo test --doc --features jobs
node tests/async_jobs.mjs
node tests/jobs.mjs dist/jobs.mjs
python3 build.py --sdk-only --modules renderer,jobs --sdk dist/draw-jobs.mjs
node tests/jobs.mjs dist/draw-jobs.mjs --serve
```

Open the printed localhost URL for the [WebGL2 test](../tests/jobs_web.mjs). Open `/blocked` on the same origin to test the inline fallback under `worker-src 'none'`. The browser may log the expected policy refusal. Stop the fixture server with Ctrl+C.

The native tests include 1,600 submissions from eight producers, cancellation under load and bounded unread results. On Chromium with AMD Vulkan, four draws and pixel readbacks completed while the fixture held a worker range response open. Disposing during a second read left zero workers, queued jobs and reserved bytes. The range suite made exactly 16 requests with workers enabled and another 16 under the blocking policy. The fixture deliberately included nine invalid responses and one cancelled request per run. A separate offline HTML run decoded embedded virtual geometry on two workers without HTTP requests.
