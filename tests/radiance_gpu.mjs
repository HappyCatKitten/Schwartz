// Compare scene-linear irradiance and reflection response before tone mapping.
// Run against the Afterglow gallery SDK described in docs/radiance.md.
import {actors} from "../web/actors.mjs";

const width = 640, height = 360;
const panel = 47001;
const sunPower = 4, ambient = 6, fog = 7, bloom = 15, bounce = 18; // src/scene.rs

function check(ok, message) {
    if (!ok) throw new Error(message);
}

// RGBA16F readback on browsers predating Float16Array.
function decode16(bits) {
    const sign = bits & 32768 ? -1 : 1;
    const power = (bits >> 10) & 31, fraction = bits & 1023;
    if (power === 31) return NaN;
    return sign * (power ? (1024 + fraction) * 2 ** (power - 25) : fraction * 2 ** -24);
}

async function linearFrame(e) {
    const d = e.device;
    const pixels = new Float32Array(width * height * 4);
    // WebGL outputs its Bounce diagnostic during composition. WebGPU
    // writes it in the lighting pass. Both outputs are scene-linear.
    const target = e.backend === "webgl2" && e.debug === 4 ? 19 : 11;
    check(d.hdr && d.targets[target].width === width && d.targets[target].height === height,
        "Expected a full-size HDR lighting target.");
    if (e.backend === "webgpu") {
        const texture = d.textures[target].tex;
        check(texture.format === "rgba16float" && (texture.usage & GPUTextureUsage.COPY_SRC),
            "Lighting must support RGBA16F readback.");
        const gpu = d.gpu;
        // 640 pixels x 8 bytes is a whole number of 256-byte rows.
        const buffer = gpu.createBuffer({size:width * height * 8,
            usage:GPUBufferUsage.COPY_DST | GPUBufferUsage.MAP_READ});
        try {
            const encoder = gpu.createCommandEncoder();
            encoder.copyTextureToBuffer({texture}, {buffer, bytesPerRow:width * 8}, [width, height]);
            gpu.queue.submit([encoder.finish()]);
            await buffer.mapAsync(GPUMapMode.READ);
            const bytes = buffer.getMappedRange();
            if (typeof Float16Array !== "undefined") pixels.set(new Float16Array(bytes));
            else {
                const bits = new Uint16Array(bytes);
                for (let i = 0; i < bits.length; i++) pixels[i] = decode16(bits[i]);
            }
        } finally {
            buffer.destroy();
        }
        check(!d.error, String(d.error));
    } else {
        const gl = d.gl, prior = gl.getParameter(gl.READ_FRAMEBUFFER_BINDING);
        const raw = new Float32Array(pixels.length);
        try {
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER, d.targets[target].fbo);
            gl.readPixels(0, 0, width, height, gl.RGBA, gl.FLOAT, raw);
            check(gl.getError() === gl.NO_ERROR, "WebGL 2 HDR readback failed.");
        } finally {
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER, prior);
        }
        for (let i = 0; i < height; i++)
            pixels.set(raw.subarray(i * width * 4, (i + 1) * width * 4), (height - i - 1) * width * 4);
    }
    return pixels;
}

function mean(pixels, x, y, w, h) {
    const rgb = [0, 0, 0];
    for (let j = y; j < y + h; j++) {
        for (let i = x; i < x + w; i++) {
            const at = (j * width + i) * 4;
            for (let c = 0; c < 3; c++) rgb[c] += pixels[at + c];
        }
    }
    return rgb.map(n => n / (w * h));
}

function measure(pixels) {
    return {
        matte: mean(pixels, 132, 150, 52, 48),
        chrome: mean(pixels, 286, 118, 58, 46),
        brass: mean(pixels, 445, 142, 52, 48)
    };
}

function difference(a, b) {
    let sum = 0, large = 0, maximum = 0;
    for (let i = 0; i < a.length; i += 4) {
        let peak = 0;
        for (let channel = 0; channel < 3; channel++) {
            const error = Math.abs(a[i + channel] - b[i + channel]);
            sum += error;
            peak = Math.max(peak, error);
        }
        maximum = Math.max(peak, maximum);
        if (peak > 0.02) large++;
    }
    return {mean:sum / (width * height * 3), fractionOver002:large / (width * height), maximum};
}

function prepare(e) {
    const scene = actors(e);
    e.quality = 2;
    e.taa = false;
    e.settings[sunPower] = 0;
    e.settings[ambient] = 0;
    e.settings[fog] = 0;
    e.settings[bloom] = 0;
    e.updateSettings();
    const strength = e.settings[bounce];
    let chrome;
    const wall = scene.batch(draft => {
        for (const id of draft.ids()) {
            const actor = draft.get(id);
            if (actor.kind === "sphere" && actor.position[0] === 0) chrome = actor;
            if (id !== panel && actor.material.glow > 0)
                draft.set(id, {material:{glow:0}});
        }
        // Both the shutter and the panel are behind the camera. The panel's
        // 5 cm local light cannot reach either sphere through the direct pass.
        return draft.add("box", {visible:false, body:"ghost", position:[0, 2.5, 4.75],
            size:[9.5, 5.2, 0.26], material:{color:[0, 0, 0], roughness:1}});
    });
    return async function sample({quality, enabled, shutter, source, sky, specular, rough, debug}) {
        if (debug !== undefined) e.debug = debug;
        if (rough !== undefined)
            scene.set(chrome.id, {material:{roughness:rough ? 0.65 : chrome.material.roughness}});
        if (quality !== undefined) e.quality = quality;
        if (enabled !== undefined) e.setRadiance(enabled);
        if (shutter !== undefined) scene.set(wall, {visible:shutter});
        if (source) scene.set(panel, source);
        if (sky !== undefined || specular !== undefined) {
            if (sky !== undefined) e.settings[ambient] = sky;
            if (specular !== undefined) e.settings[bounce] = specular ? 0 : strength;
            e.updateSettings();
        }
        for (let i = 0; i < [8, 6, 4, 3][e.quality]; i++) e.draw(0);
        const stats = e.lightingStats().radiance;
        e.draw(0);
        check(e.lightingStats().radiance.updates === stats.updates, "Field failed to settle.");
        const frame = await linearFrame(e);
        return {frame, stats, values:measure(frame)};
    };
}

const cases = {
    off:{enabled:false},
    warm:{enabled:true},
    blocked:{shutter:true},
    reopened:{shutter:false},
    specularOnly:{specular:true},
    roughened:{rough:true},
    diffuseOnly:{rough:false, specular:false, quality:0},
    coarse:{quality:1},
    ultra:{quality:3},
    bounceView:{debug:4},
    bounceOff:{enabled:false},
    cool:{debug:0, enabled:true, quality:2, source:{position:[1.75, 2.38, 5.14], material:{color:[0.04, 0.72, 1], glow:4.25}}},
    disabledCool:{enabled:false},
    dark:{enabled:true, source:{material:{glow:0}}},
    ambient:{sky:1.05},
    ambientOnly:{enabled:false}
};

function verifyResponse(states) {
    for (const key of ["matte", "chrome", "brass"]) {
        const red = states.warm[key][0], blue = states.cool[key][2];
        check(red > 0.01 && blue > 0.01, "Missing panel response on " + key);
        check(states.blocked[key][0] < red * 0.01, "Hidden wall leaked light on " + key);
        check(states.bounceView[key][0] > 0.01, "Missing Bounce diagnostic on " + key);
        const sum = states.diffuseOnly[key][0] + states.specularOnly[key][0];
        check(Math.abs(sum - red) < 0.001, "Diffuse and glossy energy disagreed on " + key);
        check(Math.abs(states.reopened[key][0] - red) < 0.001, "Stale blockage on " + key);
        for (const k of ["off", "disabledCool", "dark", "bounceOff"])
            check(Math.max(...states[k][key]) < 0.0001, "Residual light on " + key + " in " + k);
    }
    check(states.specularOnly.matte[0] < 0.0001, "Diffuse light with bounce at zero.");
    check(states.roughened.chrome[0] < 0.0001, "Glossy ray beyond the roughness cutoff.");
    check(states.diffuseOnly.chrome[0] < states.warm.chrome[0] * 0.2, "Unwanted glossy ray at low quality.");
    check(states.coarse.chrome[0] > 0.01 && states.ultra.chrome[0] > 0.01, "Missing glossy ray.");
    check(states.ambient.matte[0] < states.ambientOnly.matte[0], "Missing directional sky occlusion.");
}

export async function verifyRadianceGPU(sdk) {
    function create(backend) {
        const canvas = Object.assign(document.createElement("canvas"), {width, height});
        return sdk.createEngine(canvas, 0, {backend});
    }
    const gpu = await create("webgpu");
    let gl;
    try {
        gl = await create("webgl2");
        check(gpu.backend === "webgpu" && gl.backend === "webgl2", "A requested backend is unavailable.");
        const readGPU = prepare(gpu), readGL = prepare(gl);
        const webgpu = {}, webgl2 = {}, errors = {};
        for (const [name, options] of Object.entries(cases)) {
            const a = await readGPU(options), b = await readGL(options);
            check(JSON.stringify(a.stats) === JSON.stringify(b.stats), "Solver state diverged at " + name);
            if (name === "warm") check(a.stats.bytes === 387072 && a.stats.active > 0, "No probe atlas.");
            webgpu[name] = a.values;
            webgl2[name] = b.values;
            for (const [region, rgb] of Object.entries(a.values)) {
                const expected = b.values[region];
                check(rgb.every((x, i) => Math.abs(x - expected[i]) < 0.001 + 0.02 * expected[i]),
                    name + " diverged on " + region + ": " + rgb + " versus " + expected);
            }
            const error = errors[name] = difference(a.frame, b.frame);
            check(error.mean < 0.002 && error.fractionOver002 < 0.01,
                name + " linear lighting diverged: " + JSON.stringify(error));
        }
        verifyResponse(webgpu);
        verifyResponse(webgl2);
        return {device:gpu.device.name, reference:gl.device.name, webgpu, webgl2, errors};
    } finally {
        gl?.dispose();
        gpu.dispose();
    }
}
