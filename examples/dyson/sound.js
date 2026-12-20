// "Corona" — eight four-second bars. All synthesis, including the tail of
// the hall, wraps on a 32 s tape. The player and recorder use the same PCM.
function createDysonSound() {
    const rate = 48000, duration = 32, frames = rate * duration;
    const wrap = t => (t % duration + duration) % duration;
    let context, buffer, tape, current, suspendTimer, time = 0, ticket = 0, disposed = false;

    async function score(rate, frames, cooperative) {
        const left = new Float32Array(frames), right = new Float32Array(frames);
        let seed = 0x37534f4c;
        const random = () => (seed = Math.imul(seed, 1664525) + 1013904223 | 0) / 2147483648;
        const pitch = note => 440 * 2 ** ((note - 69) / 12);
        const size = 8192, mask = size - 1, step = size / rate;
        const sine = Float32Array.from({length:size}, (_,i) => Math.sin(i * 2 * Math.PI / size));
        const start = t => (Math.round(t * rate) + frames) % frames;
        const smooth = x => x * x * (3 - 2 * x);
        // Share the main thread with the film. No per-frame synthesis or
        // main-thread beat scheduling once the tape is ready.
        let slice = performance.now();
        async function breathe() {
            if (!cooperative || performance.now() - slice < 5) return;
            if (globalThis.scheduler?.yield) await scheduler.yield();
            else await new Promise(resolve => setTimeout(resolve, 0));
            slice = performance.now();
        }

        // Two bowed voices and a vowel. Use separate tables for each pitch
        // so the body's resonances stay at fixed frequencies across the chord.
        function timbre(hz, vowel) {
            const wave = new Float32Array(size);
            for (let h = 1; h <= 36 && h * hz < 6600; h++) {
                const f = hz * h, phase = random() * size | 0;
                const band = (centre, width) => Math.exp(-(((f - centre) / width) ** 2));
                const colour = vowel
                    ? .49 + 1.48 * band(610, 190) + 1.04 * band(1050, 170) + .42 * band(2450, 340)
                    : .85 + .61 * band(410, 180) + .76 * band(1920, 620);
                const gain = colour * Math.exp(-f / 3800) / h ** .91;
                for (let i = 0; i < size; i++) wave[i] += gain * sine[(i * h + phase) & mask];
            }
            return wave;
        }
        function choir(note, at, length, volume, attack, pan) {
            const hz = pitch(note), bow = timbre(hz, false), voice = timbre(hz, true);
            const n = Math.round(length * rate), fade = 1.25 * rate, rise = attack * rate;
            const glide = step * (4.4 + random() * .24), drift = step * (.24 + random() * .07);
            const tuning = hz * step, phase = random() * size;
            let a = 0, b = 2805, c = 6150;
            for (let i = 0, j = start(at); i < n; i++) {
                const slow = sine[(i * drift + phase) & mask], vibrato = sine[(i * glide + phase) & mask];
                a += tuning * (.9967 + .0013 * slow + .0007 * vibrato);
                b += tuning * (1.0036 - .0016 * slow - .0006 * vibrato);
                c += tuning * (1 + .0019 * vibrato + .0008 * slow);
                const gain = volume * smooth(Math.min(1, i / rise, (n - i) / fade));
                const air = voice[c & mask] * (.78 + .22 * slow);
                const lo = bow[a & mask], hi = bow[b & mask];
                left[j] += gain * (lo + air) * (1 - pan);
                right[j] += gain * (hi + air) * (1 + pan);
                if (++j === frames) j = 0;
            }
        }

        // E suspended → minor and Lydian colours → dominant → Eadd9.
        // Leave the third out across the seam so the final chord can ring on.
        const bars = [
            [28, .63, [47, 52, 59, 66]],
            [28, .48, [48, 55, 59, 62, 64]],
            [31, .75, [50, 55, 59, 64, 69]],
            [33, .50, [45, 52, 55, 59, 60]],
            [24, .81, [48, 55, 59, 64, 66]],
            [26, .95, [50, 57, 59, 66, 69, 76]],
            [23, .72, [47, 54, 57, 63, 66]],
            [28, 1.1, [47, 52, 59, 64, 68, 71, 78]]
        ];
        for (const [k, [, weight, chord]] of bars.entries()) {
            for (const [part, note] of chord.entries()) {
                const onset = k === 7 ? -.10 : -.45;
                // Release the dominant early for a breath before the last cut.
                const length = k === 6 ? 4.35 : 5.55;
                choir(note, k * 4 + onset + part * .045, length - part * .045,
                    weight * .023 * (note > 70 ? .54 : 1), k === 7 ? .64 : 1.26,
                    [.03, -.2, .22, -.12, .17, -.07, .1][part]);
                await breathe();
            }
        }

        // Bowed glass figures, then the sympathetic modes of the receiver's
        // metal vanes. Higher partials die first. Nothing has a hard attack.
        function ring(note, at, volume, pan, metal) {
            const base = pitch(note) * step;
            const modes = metal ? [1, 1.47, 2.26, 3.91, 6.32, 9.41] : [1, 2.002, 3.008, 4.025, 5.061];
            for (const [h, ratio] of modes.entries()) {
                const n = Math.round(rate * (metal ? 1.6 : 4.8) / (1 + .18 * h));
                const attack = rate * (metal ? .010 : .068);
                const decay = Math.exp(-5.4 / n), freq = base * ratio;
                let gain = volume / (1 + h * (metal ? .68 : 1.8)), phase = size * random();
                for (let i = 0, j = start(at); i < n; i++) {
                    phase += freq;
                    const x = gain * sine[phase & mask] * Math.min(1, i / attack, (n - i) / 4000);
                    left[j] += x * (1 - pan);
                    right[j] += x * (1 + pan);
                    gain *= decay;
                    if (++j === frames) j = 0;
                }
            }
        }
        const glass = [
            [.60, 71], [2.28, 66], [3.03, 64], [6.54, 67], [7.28, 71],
            [8.14, 74], [10.26, 69], [11.02, 67], [14.55, 64],
            [16.12, 71], [17.63, 66], [18.43, 67], [20.17, 74],
            [21.72, 78], [22.45, 76], [24.36, 71], [26.34, 75], [28.13, 76], [30.59, 71]
        ];
        for (const [at, note] of glass) {
            const pan = random() * .32, strength = at < 16 ? .037 : .051;
            ring(note, at, strength, pan, false);
            ring(note - 12, at + .74, strength * .33, pan > 0 ? -.66 : .66, false);
            await breathe();
        }
        for (const [at, note, volume] of [[4, 40, .037], [12, 45, .053], [24, 35, .038]]) {
            for (const [i, offset] of [.04, .54, .82, 1.55, 2.04, 2.80, 3.24].entries()) {
                ring(note + [0, 19, 12, 7, 0, 12, 19][i], at + offset,
                    volume * [1, .34, .23, .6, .71, .47, .24][i], .54 * Math.sin(i * 2.8 + at), true);
            }
            await breathe();
        }

        // A bank of moving, filtered noise bands: low structural vibration,
        // air rushing past a strut and the white-hot edge of a flare.
        function sweep(at, width, volume, side, brightness) {
            const n = Math.round(width * 2 * rate), centre = n / 2;
            let body = 0, low = 0, air = 0, bass = 0, floor = 0;
            for (let i = 0, j = start(at - width); i < n; i++) {
                const x = i / centre - 1, fall = 1 - x * x, near = fall * fall * fall;
                const hiss = random();
                air += (.12 + near * .35) * (hiss - air);
                body += (.014 + brightness * near * .066) * (air - body);
                low += .015 * (body - low);
                bass += .011 * (low - bass);
                floor += .005 * (bass - floor);
                const deep = (bass - floor) * 4.7;
                const rush = body - low + brightness * .073 * (air - body);
                const pan = side * Math.min(1, Math.max(-1, 2.1 * x));
                left[j] += volume * near * (deep + rush * (1 - pan));
                right[j] += volume * near * (deep + rush * (1 + pan));
                if (++j === frames) j = 0;
            }
        }
        for (const event of [
            [1.0, 4.4, .21, -.3, .32], [4.23, 1.4, .38, 1, .32], [6.79, 1.7, .23, -.8, .26],
            [8.01, 2.0, .35, -1, .80], [12.13, 1.42, .41, .7, .27], [14.54, 1.62, .28, -.9, .4],
            [16.23, 1.37, .49, -1, .60], [17.51, .79, .29, 1, .95], [18.72, 1.06, .38, -1, .62],
            [20.76, 2.34, .52, .48, 1], [24.21, 1.43, .36, .86, .32], [26.93, 1.29, .41, -1, .72],
            [28.11, 1.12, .55, .34, .72], [29.82, 3.63, .28, -.82, .5]
        ]) {
            sweep(...event);
            await breathe();
        }

        // Rotation of the receiver and the coil windings. Feed band-limited
        // friction noise through two steel resonances, pulsed as the teeth pass
        // the camera. The last generator accelerates into the wide reveal.
        function rotor(at, hz, speed, surge, level) {
            let mid = 0, slow = 0, u = 0, v = 0, a = 0, b = 0, phase = 0;
            const n = Math.round(4.15 * rate);
            for (let i = 0, j = start(at); i < n; i++) {
                const t = i / n, near = Math.min(1, t * 9, (1 - t) * 6);
                phase += step * (speed + surge * t * t);
                const spin = sine[(phase * .25) & mask], pulse = .5 + .5 * sine[phase & mask];
                const contact = pulse * pulse * pulse;
                mid += .21 * (random() - mid);
                slow += .044 * (mid - slow);
                const friction = (mid - slow) * (.13 + contact);
                const f = hz * 2 * Math.PI / rate * (1 + .052 * spin);
                v += f * (friction - .14 * v - u); u += f * v;
                b += 3.17 * f * (friction - .09 * b - a); a += 3.17 * f * b;
                const sound = (level * near) * (u + .27 * a + .17 * friction);
                left[j] += sound * (1 + spin * .65);
                right[j] += sound * (1 - spin * .65);
                if (++j === frames) j = 0;
            }
        }
        rotor(3.88, 247, 2.5, 0, .23);
        rotor(11.9, 165, 4, .45, .30);
        rotor(23.82, 185, 2, 15, .26);
        await breathe();

        // Four damped, orthogonally mixed delay lines. Pre-roll the last
        // six seconds so early reflections continue through the loop point.
        const d0 = new Float32Array(4001), d1 = new Float32Array(5303);
        const d2 = new Float32Array(6733), d3 = new Float32Array(8161);
        let a = 0, b = 0, c = 0, d = 0, lo = 0, hi = 0;
        for (let i = 0; i < frames + 6 * rate; i++) {
            const j = (i + frames - 6 * rate) % frames;
            const l = left[j], r = right[j];
            lo += .017 * (l - lo); hi += .017 * (r - hi);
            a += .31 * (d0[i % d0.length] - a); b += .37 * (d1[i % d1.length] - b);
            c += .34 * (d2[i % d2.length] - c); d += .29 * (d3[i % d3.length] - d);
            d0[i % d0.length] = l - lo + .39 * (a + b + c + d);
            d1[i % d1.length] = r - hi + .39 * (a - b + c - d);
            d2[i % d2.length] = lo - l + .39 * (a + b - c - d);
            d3[i % d3.length] = hi - r + .39 * (a - b - c + d);
            if (i >= 6 * rate) {
                left[j] += .26 * (a - d);
                right[j] += .26 * (b - c);
            }
            if ((i & 65535) === 0) await breathe();
        }

        // Keep the fundamentals centred and outside the reverb. The second
        // and third harmonics carry the bass on smaller speakers.
        function bass(note, at, length, volume, strike) {
            const n = Math.round(length * rate), speed = step * pitch(note);
            const attack = rate * (strike ? .026 : .40);
            const fall = Math.exp(-1 / (rate * .082)), decay = Math.exp(-4.4 / n);
            let phase = 0, drop = strike ? 1.28 : 0, amp = volume;
            for (let i = 0, j = start(at); i < n; i++) {
                phase += speed * (1 + drop); drop *= fall;
                const env = smooth(Math.min(1, i / attack, (n - i) / (.63 * rate)));
                const value = amp * env * (sine[phase & mask] + .42 * sine[(phase * 2) & mask]
                    + .23 * sine[(phase * 3) & mask] + .10 * sine[(phase * 5) & mask]);
                left[j] += value; right[j] += value;
                if (strike) amp *= decay;
                if (++j === frames) j = 0;
            }
        }
        for (const [k, [root, weight]] of bars.entries()) {
            bass(root, 4*k - .13, 4.54, weight * .095, false);
            bass(root, 4*k, 2.61, weight * .181, true);
            for (const offset of [[], [2], [], [1.55, 2.75], [1.5, 2.78], [2.5], [1, 2, 2.75, 3.25], []][k])
                bass(root, 4*k + offset, 1.2, .109, true);
            await breathe();
        }
        for (const data of [left, right]) {
            for (let i = 0; i < frames; i++) {
                const x = data[i] * 1.65;
                data[i] = x / Math.sqrt(1 + 1.4 * x * x);
            }
            await breathe();
        }
        return {left, right, rate};
    }

    async function mixdown() {
        // Use the same self-contained synth on a worker when possible. A
        // standalone file or restrictive CSP may only allow the local path.
        if (typeof Worker === "function") {
            let worker, url;
            try {
                const code = `(${score})(${rate}, ${frames}, false).then(mix =>
                    postMessage(mix, [mix.left.buffer, mix.right.buffer])).catch(() => postMessage(null));`;
                url = URL.createObjectURL(new Blob([code], {type:"text/javascript"}));
                worker = new Worker(url);
                return await new Promise((resolve, reject) => {
                    worker.onmessage = event => event.data ? resolve(event.data) : reject();
                    worker.onerror = event => {event.preventDefault(); reject(event.message)};
                });
            } catch {
                // A failed worker must not silence an embedded film.
            } finally {
                worker?.terminate();
                if (url) URL.revokeObjectURL(url);
            }
        }
        return score(rate, frames, true);
    }
    async function renderAudio() {
        if (buffer) return {rate, left:buffer.getChannelData(0), right:buffer.getChannelData(1)};
        return tape ??= mixdown();
    }

    function release() {
        if (!current) return;
        const now = context.currentTime, {source, gain} = current;
        gain.setTargetAtTime(0, now, .011);
        source.stop(now + .068);
        current = null;
    }
    function seek() {
        release();
        const now = context.currentTime;
        const source = context.createBufferSource(), envelope = context.createGain();
        source.buffer = buffer;
        source.loop = true;
        source.connect(envelope);
        envelope.connect(context.destination);
        const gain = envelope.gain;
        gain.setValueAtTime(0, now);
        gain.setTargetAtTime(1, now, .014);
        source.start(now, time);
        current = {source, gain, origin:now - time};
    }

    async function play(t = 0) {
        const Audio = globalThis.AudioContext || globalThis.webkitAudioContext;
        if (disposed) return;
        if (!Audio) throw Error("This browser does not support Web Audio.");
        const id = ++ticket;
        clearTimeout(suspendTimer);
        time = wrap(t);
        context ??= new Audio({latencyHint:"interactive"});
        // Unlock immediately on the gesture. sync() continues to supply
        // the latest frame time while the first render is in progress.
        const [, mix] = await Promise.all([context.resume(), buffer ? null : renderAudio()]);
        if (id !== ticket || disposed) return;
        if (!buffer) {
            buffer = context.createBuffer(2, frames, rate);
            buffer.copyToChannel(mix.left, 0);
            buffer.copyToChannel(mix.right, 1);
            tape = null;
        }
        seek();
    }
    function sync(t) {
        time = wrap(t);
        if (!current) return;
        const error = wrap(context.currentTime - current.origin - time + duration / 2) - duration / 2;
        if (Math.abs(error) > .18) seek();
    }
    function pause() {
        ticket++;
        if (!context || disposed) return;
        release();
        clearTimeout(suspendTimer);
        suspendTimer = setTimeout(() => context.suspend().catch(() => {}), 100);
    }
    function dispose() {
        if (disposed) return;
        disposed = true;
        ticket++;
        clearTimeout(suspendTimer);
        release();
        if (context) setTimeout(() => context.close().catch(() => {}), 100);
        buffer = tape = null;
    }
    return {renderAudio, play, sync, pause, dispose};
}
