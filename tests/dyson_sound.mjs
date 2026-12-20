// node tests/dyson_sound.mjs — offline, no audio device or browser required.
import assert from "node:assert/strict";
import {readFile} from "node:fs/promises";

const file = new URL("../examples/dyson/sound.js", import.meta.url);
const create = Function((await readFile(file, "utf8")) + "\nreturn createDysonSound;")();
const player = create();
const {left, right, rate} = await player.renderAudio();
assert.equal(rate, 48000);
const n = 32 * rate;
for (const channel of [left, right]) {
    assert.ok(channel instanceof Float32Array);
    assert.equal(channel.length, n);
    assert.ok(Math.abs(channel[0] - channel[n - 1]) < .04, "click at loop point");
}
player.dispose();

let peak = 0, l2 = 0, r2 = 0, lr = 0, low = 0, air = 0, bass = 0, treble = 0;
const cues = new Float64Array(8);
// A coarse spectral check on the mono fold-down, using a low pass at
// 110 Hz and the residual above a second low pass at 1.5 kHz.
const slow = 1 - Math.exp(-2 * Math.PI * 110 / rate);
const fast = 1 - Math.exp(-2 * Math.PI * 1500 / rate);
for (let i = 0; i < n; i++) {
    const l = left[i], r = right[i], mono = (l + r) / 2;
    peak = Math.max(peak, Math.abs(l), Math.abs(r));
    l2 += l*l; r2 += r*r; lr += l*r;
    cues[Math.floor(i / (rate * 4))] += (l*l + r*r) / (rate * 8);
    low += slow * (mono - low);
    air += fast * (mono - air);
    bass += low * low;
    treble += (mono - air) ** 2;
}
const power = (l2 + r2) / 2, correlation = lr / Math.sqrt(l2 * r2);
assert.ok(peak > .35 && peak < .90, "invalid samples or insufficient peak headroom");
assert.ok(correlation > .25 && correlation < .95, "check stereo separation and mono compatibility");
assert.ok(Math.abs(10 * Math.log10(l2 / r2)) < 1, "stereo balance");
assert.ok(bass > .15 * power && bass < .80 * power, "sub bass out of balance");
assert.ok(treble > .009 * power && treble < .13 * power, "upper spectrum out of balance");
assert.ok(cues.every(x => x > .001 && x < .09), "silent or overloaded shot");
assert.ok(cues[7] > 1.5 * cues[1], "missing final swell");

// Re-exporting the same film must reproduce noise, reverb, and the score.
const repeat = create();
const again = await repeat.renderAudio();
assert.ok(left.every((x, i) => x === again.left[i]) && right.every((x, i) => x === again.right[i]),
    "mix changes across instances");
repeat.dispose();
const db = x => (10 * Math.log10(x)).toFixed(1);
console.log("Dyson 32s stereo", rate, "Hz, peak", db(peak*peak), "dBFS, RMS", db(power/n),
    "dBFS, L/R correlation", correlation.toFixed(2), "shot RMS", Array.from(cues, db).join(" "));
