// WebGL 2, scene-linear HDR. Run from the Lightwell lab or supply an SDK
// and two {level, cards} pairs of Uint8Arrays. See docs/card_cook.md.
import {actors} from "../web/actors.mjs";

export async function verifyCardRoom(sdk, {open, closed}, {signal, progress} = {}) {
    const width = 640, height = 360;
    const canvas = Object.assign(document.createElement("canvas"), {width, height});
    const engine = await sdk.createEngine(canvas, 0, {backend:"webgl2"});
    const frames = {};
    const check = (ok, message) => { if (!ok) throw new Error(message); };

    function read(id) {
        const {targets, gl} = engine.device;
        const target = targets[id], pixels = new Float32Array(width * height * 4);
        check(target?.width === width && target.height === height, "Unexpected lighting resolution.");
        const prior = gl.getParameter(gl.READ_FRAMEBUFFER_BINDING);
        try {
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER, target.fbo);
            gl.readPixels(0, 0, width, height, gl.RGBA, gl.FLOAT, pixels);
            check(gl.getError() === gl.NO_ERROR, "HDR lighting readback failed.");
        } finally {
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER, prior);
        }
        let max = 0;
        for (let i=0; i<pixels.length; i+=4) {
            max = Math.max(max, Math.abs(pixels[i]), Math.abs(pixels[i+1]), Math.abs(pixels[i+2]));
        }
        check(Number.isFinite(max), "Nonfinite lighting sample.");
        // All regions use top-left screen coordinates away from silhouettes.
        function mean(x, y, w, h) {
            const rgb = [0,0,0];
            for (let j=y; j<y+h; j++) for (let i=x; i<x+w; i++) {
                const p = ((height-1-j)*width+i)*4;
                for (let k=0; k<3; k++) rgb[k] += pixels[p+k];
            }
            return rgb.map(c => c/(w*h));
        }
        return {max, mean};
    }

    async function sample(name, settings = {}, n = 16) {
        signal?.throwIfAborted();
        progress?.(name);
        engine.configureSurfaceCache(settings);
        engine.draw(0);
        const first = engine.lightingStats().surfaceCache;
        for (let i=1; i<n; i++) {
            if (i%4 === 1) {
                await new Promise(resolve => setTimeout(resolve, 0));
                signal?.throwIfAborted();
            }
            engine.draw(0);
        }
        const {surfaceCache:stats, radiance} = engine.lightingStats();
        check(radiance.updates === 0, "The CPU radiance grid must be disabled.");
        check(first.updates === stats.updates && !stats.relit, "An unchanged scene relit its cards.");
        const direct = read(11).max, {max, mean} = read(19);
        check(direct < 1e-4, name + " received direct light.");
        frames[name] = {
            direct, max, relit:first.relit, stats,
            left:mean(121,113,48,80), right:mean(471,113,48,80),
            mirror:mean(305,139,30,30), amber:mean(258,129,20,50), cyan:mean(362,129,20,50)
        };
    }

    function install(room) {
        engine.loadLevel(room.level);
        engine.setRadiance(false);
        engine.setSurfaceCache(room.cards);
        room.setup?.(engine);
        check(engine.lightingStats().surfaceCache.staticBytes === room.cards.length - 64,
            "The GPU upload does not match the capture.");
    }

    try {
        check(engine.device.hdr && engine.device.gl, "GPU checks require WebGL 2 and floating-point colour targets.");
        const scene = actors(engine);
        engine.quality = 2;
        engine.taa = false;
        engine.loadLevel(open.level);
        engine.setRadiance(false);
        await sample("disabled", {}, 2);
        engine.setSurfaceCache(open.cards);
        await sample("open");
        await sample("diffuse", {specular:0});
        await sample("glossy", {diffuse:0}, 2);
        await sample("zeroMix", {diffuse:0, specular:0}, 2);

        // Disable both sources of panel light. The cache's emission setting
        // controls the baked texture, while glow also generates a tiny local
        // point light at each panel's centre.
        scene.batch(draft => {
            for (const id of draft.ids()) {
                if (id !== 42001 && draft.get(id).material.glow > 0)
                    draft.set(id, {material:{glow:0}});
            }
            draft.set(42001, {material:{color:[1,.08,.03], glow:7}});
        });
        await sample("red", {emission:0});
        scene.set(42001, {material:{color:[.03,.22,1], glow:7}});
        await sample("blue", {emission:0});
        scene.set(42001, {material:{glow:0}});
        await sample("dark", {emission:0}, 4);
        install(closed);
        await sample("blocked", {}, 4);
        install(open);
        await sample("reopened");
        engine.setSurfaceCache(null);
        await sample("removed", {}, 2);

        for (const key of ["disabled","zeroMix","dark","blocked","removed"])
            check(frames[key].max < 1e-4, key + " leaked light or retained a stale frame.");
        for (const key of ["open","reopened"]) {
            const f = frames[key];
            check(f.relit && f.stats.history && f.stats.reflections && f.stats.probeWidth > 0,
                key + " failed to populate the world cache and screen probes.");
            check(f.left[0] > .04 && f.left[0] > 1.25*f.left[2], "Missing amber bounce on the left panel.");
            check(f.right[2] > .04 && f.right[2] > 1.25*f.right[0], "Missing cyan bounce on the right panel.");
            check(f.amber[0] > .7 && f.cyan[2] > .7, "Missing off-camera emitters in the mirror.");
        }
        const {diffuse, glossy, red, blue} = frames;
        check(!diffuse.relit && !glossy.relit, "Changing the mix invalidated the lighting cache.");
        check(diffuse.left[0] > .04 && diffuse.right[2] > .04 && Math.max(...diffuse.mirror) < 1e-4,
            "Diffuse isolation failed.");
        check(glossy.amber[0] > .7 && glossy.cyan[2] > .7 && Math.max(...glossy.left, ...glossy.right) < 1e-4,
            "Glossy isolation failed.");
        check(red.relit && blue.relit && blue.stats.updates === red.stats.updates + 1,
            "A colour edit should relight exactly once.");
        for (const [region, threshold] of [["left",.004],["right",.004],["mirror",.5]]) {
            const a = red[region], b = blue[region];
            check(a[0] > threshold && b[2] > threshold && a[0] > 5*a[2] && b[2] > 5*b[0],
                "No red-to-blue light change on " + region + ".");
        }
        return {device:engine.device.name, width, height, frames};
    } finally {
        engine.dispose();
    }
}
