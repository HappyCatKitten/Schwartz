// Browser regression for the gallery SDK. See docs/radiance.md.
import {actors} from "../web/actors.mjs";

const emitter = 47001;
const sunPower = 4, ambient = 6, bloom = 15; // src/scene.rs field indices

function mean(pixels, x, y, width, height) {
    const rgb = [0, 0, 0];
    for (let j = y; j < y + height; ++j) {
        for (let i = x; i < x + width; ++i) {
            const offset = ((359 - j) * 640 + i) * 4;
            for (let channel = 0; channel < 3; ++channel)
                rgb[channel] += pixels[offset + channel];
        }
    }
    return rgb.map(c => Math.round(c / (width * height)));
}

// Render a black room. A single hidden source can reach the visible side of
// the matte sphere via diffuse transport, and the chrome via a glossy ray.
export async function verifyGallery({createEngine}) {
    const canvas = document.createElement("canvas");
    canvas.width = 640;
    canvas.height = 360;
    const engine = await createEngine(canvas);
    try {
        const scene = actors(engine);
        engine.quality = 2;
        engine.taa = false;
        engine.settings[sunPower] = 0;
        engine.settings[ambient] = 0;
        engine.settings[bloom] = 0;
        engine.updateSettings();
        scene.batch(draft => {
            for (const id of draft.ids()) {
                if (id !== emitter && draft.get(id).material.glow > 0)
                    draft.set(id, {material:{glow:0}});
            }
        });

        const gl = engine.device.gl;
        const pixels = new Uint8Array(640 * 360 * 4);
        function sample(enabled, x, color, glow) {
            scene.set(emitter, {position:[x, 2.38, 5.14], material:{color, glow}});
            engine.setRadiance(enabled);
            for (let i = 0; i < 5; ++i) engine.draw(0);
            const updates = engine.lightingStats().radiance.updates;
            engine.draw(0);
            if (engine.lightingStats().radiance.updates !== updates)
                throw new Error("The field failed to settle within five frames.");
            gl.readPixels(0, 0, 640, 360, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
            if (gl.getError() !== gl.NO_ERROR) throw new Error("WebGL readback failed.");
            return {matte:mean(pixels, 132, 150, 52, 48), chrome:mean(pixels, 286, 118, 58, 46)};
        }

        const warm = [-1.85, [1, 0.39, 0.11], 2.45];
        const cool = [1.75, [0.04, 0.72, 1], 4.25];
        const lit = sample(true, ...warm);
        const dark = sample(true, warm[0], warm[1], 0);
        const blue = sample(true, ...cool);
        sample(false, ...warm);
        const control = pixels.slice();
        sample(false, ...cool);
        if (!pixels.every((value, i) => value === control[i]))
            throw new Error("The hidden source affected the control view.");
        for (const key of ["matte", "chrome"]) {
            if (lit[key][0] <= dark[key][0] + 8 || blue[key][2] <= dark[key][2] + 8)
                throw new Error("Missing emissive response on " + key + " with zero ambient.");
        }
        return {lit, dark, blue};
    } finally {
        engine.dispose();
    }
}
