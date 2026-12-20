// Paired scene-linear tests for the screen-space passes. See docs/reflections.md.
const fog = 7, ao = 17, bounce = 18; // src/scene.rs

function check(ok, message) {
    if (!ok) throw new Error(message);
}

// All targets in this test are RGBA16F. The WebGPU copy alignment is
// independent of the width the renderer selected for the half-size pass.
export async function read(e, slot) {
    const d = e.device;
    const {width, height, fbo} = d.targets[slot];
    const stride = width * 4;
    const data = new Float32Array(stride * height);
    if (e.backend === "webgpu") {
        const {gpu} = d;
        const texture = d.textures[slot].tex;
        const bytesPerRow = Math.ceil(stride * 2 / 256) * 256;
        const buffer = gpu.createBuffer({size:bytesPerRow * height,
            usage:GPUBufferUsage.COPY_DST | GPUBufferUsage.MAP_READ});
        try {
            const encoder = gpu.createCommandEncoder();
            encoder.copyTextureToBuffer({texture}, {buffer, bytesPerRow}, [width, height]);
            gpu.queue.submit([encoder.finish()]);
            await buffer.mapAsync(GPUMapMode.READ);
            const bytes = buffer.getMappedRange();
            if (typeof Float16Array !== "undefined") {
                for (let y = 0; y < height; y++)
                    data.set(new Float16Array(bytes, y * bytesPerRow, stride), y * stride);
            } else {
                const bits = new Uint16Array(bytes);
                for (let y = 0; y < height; y++) {
                    for (let x = 0; x < stride; x++) {
                        const v = bits[y * bytesPerRow / 2 + x];
                        const p = (v >> 10) & 31, f = v & 1023;
                        check(p !== 31, "Non-finite half float");
                        data[y * stride + x] = (v & 32768 ? -1 : 1)
                            * (p ? (1024 + f) * 2 ** (p - 25) : f * 2 ** -24);
                    }
                }
            }
        } finally {
            buffer.destroy();
        }
        check(!d.error, String(d.error));
    } else {
        const gl = d.gl;
        const previous = gl.getParameter(gl.READ_FRAMEBUFFER_BINDING);
        const raw = new Float32Array(data.length);
        try {
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER, fbo);
            gl.readPixels(0, 0, width, height, gl.RGBA, gl.FLOAT, raw);
            check(gl.getError() === gl.NO_ERROR, "WebGL 2 HDR readback failed.");
        } finally {
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER, previous);
        }
        for (let y = 0; y < height; y++)
            data.set(raw.subarray(y * stride, (y + 1) * stride), (height - 1 - y) * stride);
    }
    return data;
}

// Keep alpha separate. It stores occlusion at half size and logarithmic
// depth at full size. The peak and mean absolute errors use linear RGB.
function compare(a, b, rawA, rawB) {
    check(a.length === b.length, "Inconsistent pass dimensions.");
    let sum = 0, alpha = 0, bright = 0, maximum = 0, signal = 0, reference = 0;
    for (let i = 0; i < a.length; i += 4) {
        let peak = 0;
        for (let j = 0; j < 3; j++) {
            const x = a[i + j] - (rawA ? rawA[i + j] : 0);
            const y = b[i + j] - (rawB ? rawB[i + j] : 0);
            const d = Math.abs(x - y);
            sum += d;
            peak = Math.max(peak, d);
            signal += x;
            reference += y;
        }
        maximum = Math.max(peak, maximum);
        if (peak > 0.05) bright++;
        if (!rawA) alpha += Math.abs(a[i + 3] - b[i + 3]);
    }
    const count = a.length / 4;
    check(Number.isFinite(sum + alpha), "Non-finite lighting result.");
    return {mean:sum / (count * 3), maximum, fractionOver005:bright / count, alpha:alpha / count,
        signal:signal / (count * 3), reference:reference / (count * 3)};
}

async function sample(e, {quality, strength, transfer, debug, temporal, resize, density, scale}) {
    if (resize) [e.canvas.width, e.canvas.height] = resize;
    if (scale) e.setRenderScale(scale);
    // The local volume takes precedence in debug mode 4. Disable it for
    // this case so that the diagnostic shows just screen-space transport.
    if (e.setRadiance) e.setRadiance(debug !== 4);
    e.debug = debug ?? 0;
    e.quality = quality;
    e.taa = temporal ?? false;
    e.settings[ao] = strength ?? 0;
    e.settings[bounce] = transfer ?? 0;
    e.settings[fog] = density ?? 0;
    e.updateSettings();
    for (let i = 0; i < (temporal ? 9 : 1); i++) e.draw(0);
    const final = await read(e, 19);
    const raw = await read(e, 11);
    const half = strength || transfer ? await read(e, 10) : null;
    if (half) {
        const small = e.device.targets[10], full = e.device.targets[19];
        check(small.width * 2 === full.width && small.height * 2 === full.height,
            "Expected half-size lighting.");
    }
    if (scale) check(e.device.targets[19].width < e.canvas.width, "Internal resolution was unchanged.");
    return {raw, final, half};
}

function verify(name, result) {
    const {final, half, contribution, webgpu, webgl2} = result;
    const label = name + " " + JSON.stringify(result);
    check(final.mean < 0.015 && final.fractionOver005 < 0.1, "HDR mismatch in " + label);
    if (half) {
        check(half.alpha < 0.015 && half.mean < 0.006, "Half-size mismatch in " + label);
        if (name === "occlusion") check(half.signal === 0 && half.reference === 0,
            "Unwanted diffuse return in " + label);
    }
    if (contribution) {
        // Atmospheric transmission also acts on differences in the source
        // lighting. The haze case allows for a larger terrain discrepancy.
        check(contribution.mean < (name === "haze" ? 0.01 : 0.003),
            "Screen-space effect mismatch in " + label);
    }
    if (name === "control" || name === "disabled")
        check(Math.max(webgpu, webgl2) < 0.0002, "Unexpected residual lighting in " + label);
    if (name === "high" || name === "ultra") {
        check(Math.min(webgpu, webgl2) > 0.00005, "Missing reflection in " + label);
        check(Math.abs(webgpu - webgl2) < 0.0001 + webgl2 * 0.15,
            "Reflection strength mismatch in " + label);
    }
    if (name === "occlusion")
        check(Math.max(contribution.signal, contribution.reference) < -0.0005, "Missing AO in " + label);
    if (name === "transfer")
        check(Math.min(contribution.signal, contribution.reference) > 0.00002, "Missing bounce in " + label);
    if (name === "aoView")
        check(final.signal > 0.05 && final.signal < 0.995, "Empty AO diagnostic in " + label);
    if (name === "bounceView")
        check(final.signal > 0.0001, "Empty Bounce diagnostic in " + label);
}

export async function verifyIndirectGPU(sdk) {
    function create(backend) {
        const canvas = Object.assign(document.createElement("canvas"), {width:640, height:360});
        return sdk.createEngine(canvas, 0, {backend});
    }
    const gpu = await create("webgpu");
    let gl;
    try {
        gl = await create("webgl2");
        check(gpu.backend === "webgpu" && gl.backend === "webgl2", "A requested backend is unavailable.");
        check(gpu.device.hdr && gl.device.hdr, "Both backends require HDR.");
        const indirect = sdk.modules.includes("indirect");
        const reflections = sdk.modules.includes("reflections");
        check(indirect || reflections, "Enable indirect, reflections or both.");
        const cases = {control:{quality:1}};
        if (reflections) {
            cases.high = {quality:2};
            cases.ultra = {quality:3};
        }
        if (indirect) {
            cases.occlusion = {quality:0, strength:1};
            cases.transfer = {quality:1, transfer:1};
            cases.combined = {quality:2, strength:0.72, transfer:0.9};
            cases.aoView = {quality:2, strength:1, debug:3};
            cases.bounceView = {quality:2, transfer:1, debug:4};
            cases.disabled = {quality:1};
        }
        // Exercise both exactly representable texel boundaries and rows
        // padded for WebGPU copies. Let the temporal jitter cycle once.
        const enabled = {quality:3, strength:indirect ? 1 : 0, transfer:indirect ? 1 : 0};
        cases.haze = {...enabled, density:0.012};
        cases.powerOfTwo = {...enabled, resize:[512, 256]};
        cases.resized = {...enabled, resize:[518, 302], temporal:sdk.modules.includes("taa")};
        if (sdk.modules.includes("upscale"))
            cases.scaled = {...enabled, scale:73, temporal:true};
        const results = {};
        for (const [name, options] of Object.entries(cases)) {
            const a = await sample(gpu, options);
            const b = await sample(gl, options);
            const final = compare(a.final, b.final);
            const half = a.half ? compare(a.half, b.half) : null;
            // Compare only the added component as well as the entire lit
            // image. In debug views, the two hosts switch passes at different
            // points so only the final diagnostic is directly comparable.
            const contribution = options.debug ? null : compare(a.final, b.final, a.raw, b.raw);
            const webgpu = compare(a.final, a.raw).mean;
            const webgl2 = compare(b.final, b.raw).mean;
            results[name] = {final, half, contribution, webgpu, webgl2};
            verify(name, results[name]);
        }
        return {device:gpu.device.name, reference:gl.device.name, results};
    } finally {
        gl?.dispose();
        gpu.dispose();
    }
}
