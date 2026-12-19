// Compare the same sequence of WebGL2 frames twice. Toggle once per run,
// so a stale depth map can survive into the next camera or wall pose.
export async function verifyOcclusion({createEngine}) {
    const canvas = document.createElement("canvas");
    const width = canvas.width = 640, height = canvas.height = 360;
    const e = await createEngine(canvas);
    const check = (ok, message) => { if (!ok) throw new Error(message); };
    try {
        check(e.modules.includes("occlusion"), "Build the SDK with renderer,occlusion.");
        const gl = e.device.gl;
        e.taa = false;
        e.actors = [];
        // No sun, wind, fog, bloom or water. Fixed ambient and exposure.
        for (const [field, value] of [[4,0],[6,1],[7,0],[11,0],[12,0],[15,0],[38,0]])
            e.settings[field] = value;
        e.updateSettings();

        function add(kind, position, size, color) {
            const row = e.createActor(kind, position);
            row.splice(9, 10, ...size, ...color, 0.6, 0, 0.45, -1);
            e.addActor(row);
            return row;
        }
        const wall = () => add(0, [0,4,-5], [6,4,0.4], [0.02,0.14,0.95]);
        const left = wall(), right = wall();
        for (const x of [-6.5,-4,-2,0,2,4,6.5]) {
            for (const y of [2,4,6])
                add(1, [x,y,-11], [1,1,1], x === 0 ? [1,0.01,0.01] : [0.02,0.9,0.16]);
        }

        // Two moving panels leave a 4 cm gap, approximately two pixels wide.
        // Animation is explicitly stepped here so the test needs no gameplay clock.
        const poses = [
            {name:"wall", blue:true},
            {name:"camera-cut", eye:-8, clear:true, red:true},
            {name:"rotated", rotation:[0,28,32]},
            {name:"near-crossing", z:-0.24, clear:true},
            {name:"slit", gap:true, red:true},
            {name:"moving-left", x:-4.3, red:true},
            {name:"moving-center", x:0, blue:true},
            {name:"moving-right", x:4.3, red:true},
            {name:"hidden-wall", absent:true, clear:true, red:true}
        ];
        function draw({name, eye=0, x=0, z=-5, rotation=[0,0,0], gap, absent}) {
            e.camera = [0,4,eye,0,0,60];
            left[2] = absent ? 1 : 0;
            left.splice(3, 9, gap ? -1.52 : x, 4, z, ...rotation, gap ? 3 : 6, 4, 0.4);
            right[2] = gap ? 0 : 1;
            right.splice(3, 9, 1.52,4,-5, 0,0,0, 3,4,0.4);
            e.updateActors();
            e.draw(0);
            const pixels = new Uint8Array(width*height*4);
            gl.readPixels(0,0,width,height,gl.RGBA,gl.UNSIGNED_BYTE,pixels);
            check(gl.getError() === gl.NO_ERROR, name + " WebGL readback failed.");
            const stats = e.occlusionStats();
            return {pixels, stats, visible:e.stats[2], triangles:e.stats[4]};
        }

        e.setOcclusion(false);
        e.api.rewind_effects();
        const reference = poses.map(draw);
        e.setOcclusion(true);
        e.api.rewind_effects();
        const frames = poses.map((pose,i) => {
            const {name} = pose, before = reference[i], after = draw(pose), s = after.stats;
            check(!before.stats.enabled && !before.stats.hidden && s.enabled, name + " toggle failed.");
            const j = after.pixels.findIndex((byte,k) => byte !== before.pixels[k]);
            check(j < 0, name + " RGBA mismatch at byte " + j);
            check(s.width && s.height && s.levels && s.covered <= s.width*s.height &&
                s.hidden <= s.tested && !s.clusterTests && !s.hiddenClusters, name + " invalid counters.");
            check(before.visible - after.visible === s.hidden, name + " wrong visible count.");
            if (pose.clear) {
                check(!s.covered && !s.hidden && !s.occluders, name + " retained stale coverage.");
            } else {
                check(s.occluders && s.covered && s.hidden && before.triangles > after.triangles,
                    name + " failed to save any triangles.");
            }
            // Require a genuine reveal in the reference scene, including the narrow gap.
            const center = 4*((height>>1)*width+(width>>1));
            const red = after.pixels[center], blue = after.pixels[center+2];
            if (pose.red) check(red > blue+20, name + " missed the central red sphere.");
            if (pose.blue) check(blue > red+20, name + " missed the blue wall.");
            return {name, ...s, trianglesBefore:before.triangles, trianglesAfter:after.triangles};
        });
        return {width, height, comparedPixels:width*height*frames.length, changedBytes:0, frames};
    } finally {
        e.dispose();
    }
}
