// This diagnostic runs only in an isolated Playwright context. No change
// to the renderer or the hosted player. Called before the first device request.
export function negotiate(enable) {
    const state = window.passDevice = {enabled: enable, supported: null, requested: false};
    if (!window.GPUAdapter) return;
    const original = GPUAdapter.prototype.requestDevice;
    GPUAdapter.prototype.requestDevice = function (descriptor = {}) {
        if (descriptor.label !== "Schwartz") return original.apply(this, arguments);
        GPUAdapter.prototype.requestDevice = original;
        state.supported = this.features.has("timestamp-query");
        if (enable && state.supported) {
            const features = new Set(descriptor.requiredFeatures || []);
            features.add("timestamp-query");
            descriptor = {...descriptor, requiredFeatures: [...features]};
            state.requested = true;
        }
        return original.call(this, descriptor);
    };
}

// Attach to the release player's GPUDevice after setup, outside warm-up.
// Every observed draw must submit exactly one command buffer with the passes
// we saw. Add only query writes, a resolve and a copy on that same encoder.
export function observe(gpu, times, {slots = 4, limit = 256} = {}) {
    const ensure = (ok, msg) => {if (!ok) throw Error(msg)};
    const flags = ["draw", "drawIndexed", "drawIndirect", "drawIndexedIndirect",
                   "dispatchWorkgroups", "dispatchWorkgroupsIndirect"];
    ensure(Number.isInteger(slots) && slots >= 1 && slots <= 16, "Invalid ring size");
    ensure(Number.isInteger(limit) && limit >= 1 && limit <= 1024, "Invalid query budget");
    const enabled = !!times && gpu.features.has("timestamp-query");
    const bytes = 16 * limit;
    const querySet = enabled && gpu.createQuerySet({type: "timestamp", count: 2 * limit});
    const result = enabled && gpu.createBuffer({size: bytes, usage:
        GPUBufferUsage.QUERY_RESOLVE | GPUBufferUsage.COPY_SRC});
    const ring = Array.from({length: slots}, () => ({
        readback: enabled && gpu.createBuffer({size: bytes, usage:
            GPUBufferUsage.COPY_DST | GPUBufferUsage.MAP_READ})
    }));
    const saved = [];
    let frame = null;
    function hook(object, name, wrap) {
        const previous = object[name];
        const own = Object.hasOwn(object, name);
        object[name] = wrap(previous);
        saved.push(() => {
            if (own) object[name] = previous;
            else delete object[name];
        });
    }
    const records = new WeakMap();
    function watchPass(encoder, method, kind) {
        const begin = encoder[method];
        encoder[method] = function (descriptor = {}) {
            const ordinal = frame.passes.length;
            ensure(ordinal < limit, "Pass budget exceeded");
            if (enabled) {
                ensure(!descriptor.timestampWrites, "Conflicting renderer timestamp query");
                descriptor = {...descriptor, timestampWrites: {querySet,
                    beginningOfPassWriteIndex: ordinal * 2,
                    endOfPassWriteIndex: ordinal * 2 + 1}};
            }
            const pass = begin.call(this, descriptor);
            const record = {kind, label: descriptor.label || "(unlabelled)", counts: {}, ns: null};
            frame.passes.push(record);
            records.set(pass, record);
            return pass;
        };
    }
    for (let i = 0; i < flags.length; ++i) {
        const prototype = i < 4 ? GPURenderPassEncoder.prototype : GPUComputePassEncoder.prototype;
        const key = flags[i];
        hook(prototype, key, original => function (...args) {
            const record = records.get(this);
            if (record) record.counts[key] = (record.counts[key] || 0) + 1;
            return original.apply(this, args);
        });
    }
    hook(GPURenderPassEncoder.prototype, "executeBundles", original => function (...args) {
        ensure(!records.has(this), "Cannot count opaque render bundles");
        return original.apply(this, args);
    });
    hook(gpu, "createCommandEncoder", original => function (...args) {
        const encoder = original.apply(this, args);
        if (!frame) return encoder;
        ensure(!frame.encoder, "Unexpected second command encoder in a frame");
        frame.encoder = encoder;
        watchPass(encoder, "beginRenderPass", "render");
        watchPass(encoder, "beginComputePass", "compute");
        const finish = encoder.finish;
        encoder.finish = function (...args) {
            const n = frame.passes.length;
            ensure(n > 0, "Empty frame");
            if (enabled) {
                this.resolveQuerySet(querySet, 0, 2 * n, result, 0);
                this.copyBufferToBuffer(result, 0, frame.slot.readback, 0, 16 * n);
            }
            return frame.buffer = finish.apply(this, args);
        };
        return encoder;
    });
    hook(gpu.queue, "submit", original => function (buffers) {
        if (frame) {
            ensure(!frame.submitted && frame.buffer && buffers.length === 1 &&
                   buffers[0] === frame.buffer, "Unexpected GPU submission");
            frame.submitted = true;
        }
        return original.call(this, buffers);
    });
    async function read({slot, passes}) {
        if (!enabled) return;
        const size = 16 * passes.length;
        await slot.readback.mapAsync(GPUMapMode.READ, 0, size);
        try {
            const ticks = new BigUint64Array(slot.readback.getMappedRange(0, size));
            for (let i = 0; i < passes.length; ++i) {
                const a = ticks[i * 2], b = ticks[i * 2 + 1], delta = b - a;
                if (a !== 0n && b >= a && delta <= BigInt(Number.MAX_SAFE_INTEGER))
                    passes[i].ns = Number(delta);
            }
        } finally {
            slot.readback.unmap();
        }
    }
    return {
        enabled,
        issue(slotIndex, draw) {
            const slot = ring[slotIndex];
            ensure(!frame && slot && !slot.pending, "Timestamp ring overrun");
            frame = {slot, passes: []};
            try {
                draw();
                ensure(frame.submitted, "No GPU submission");
                const {passes} = frame;
                slot.pending = read(frame).then(() => null, error => error);
                return passes;
            } finally { frame = null }
        },
        async drain() {
            const errors = await Promise.all(ring.map(s => s.pending));
            for (const slot of ring) slot.pending = null;
            const error = errors.find(Boolean);
            if (error) throw error;
        },
        close() {
            for (const restore of saved.reverse()) restore();
            if (enabled) {
                for (const slot of ring) slot.readback.destroy();
                result.destroy();
                querySet.destroy();
            }
        }
    };
}

// Only retain one series per label. Repeated passes with that label in the
// same frame count separately for invocations and together for elapsed time.
export function fold() {
    const totals = new Map();
    const round = x => Math.round(x * 1e6) / 1e6;
    function distribution(series) {
        if (!series.length) return null;
        const s = series.sort((a,b) => a-b), n = s.length;
        return {n, mean: round(s.reduce((a,b) => a+b, 0) / n),
                median: s[Math.ceil(.50*n)-1], p95: s[Math.ceil(.95*n)-1],
                p99: s[Math.ceil(.99*n)-1], max: s[n-1]};
    }
    const count = {frames: 0, render: 0, compute: 0, draws: 0, dispatches: 0};
    return {
        frame(passes) {
            const active = new Map();
            count.frames++;
            for (const {kind,label,counts,ns} of passes) {
                const key = kind + "/" + label;
                if (!totals.has(key))
                    totals.set(key, {kind,label,frames:0,passes:0,commands:{},
                        missingTimestamps:0,zeroDuration:0,series:[]});
                const item = totals.get(key);
                const entry = active.get(key) || {sum:0,complete:true};
                count[kind]++;
                item.passes++;
                for (const [k,v] of Object.entries(counts)) {
                    item.commands[k] = (item.commands[k] || 0) + v;
                    count[k.startsWith("draw") ? "draws" : "dispatches"] += v;
                }
                if (ns === null) {
                    item.missingTimestamps++;
                    entry.complete = false;
                } else {
                    if (ns === 0) item.zeroDuration++;
                    entry.sum += ns;
                }
                active.set(key, entry);
            }
            for (const [key, {sum, complete}] of active) {
                const item = totals.get(key);
                item.frames++;
                if (complete) item.series.push(sum / 1e6);
            }
        },
        finish() {
            return {count, groups: [...totals.values()].map(({series,...group}) =>
                ({...group,activeFrameMs: distribution(series)}))};
        }
    };
}
