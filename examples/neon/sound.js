// The live player builds its audio graph on a user gesture. The film
// recorder uses a fresh instance of the same graph with an offline clock.
function createNeonSound() {
    let context, master, motor, growl, engine, tyres, tread, air, pass, pan;
    let active = false, disposed = false, suspendTimer, generation = 0;
    let prior = -1, metres = 0, nextPass = 50, passEnds = 0, side = 1, velocity = 0;
    let seed = 12731;
    const random = () => ((seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0) / 2147483648) - 1;
    const clamp = (x, max = 1) => Math.min(max, Math.max(0, Number.isFinite(x) ? x : 0));

    // Eight bars in F# minor. Render the short stereo score once, so a
    // busy game loop cannot delay a beat. Notes and echoes wrap at the seam.
    async function score(c) {
        const yieldFrame = () => new Promise(resolve => setTimeout(resolve, 0));
        const rate = 24000, beat = 14400, length = beat * 32;
        const buffer = c.createBuffer(2, length, rate);
        const left = buffer.getChannelData(0), right = buffer.getChannelData(1);
        const sine = new Float32Array(8192);
        for (let i = 0; i < sine.length; i++) sine[i] = Math.sin(i * Math.PI / 4096);
        const chords = [
            [30, 49, 56, 57, 64], [30, 49, 52, 57, 61],
            [38, 50, 54, 57, 61], [38, 50, 57, 61, 64],
            [35, 47, 54, 57, 62], [35, 47, 50, 57, 61],
            [28, 47, 52, 56, 61], [28, 47, 52, 57, 59]
        ];
        function note(key, at, beats, level, attack, decay, balance, shimmer) {
            const step = 440 * 2 ** ((key - 69) / 12) * sine.length / rate;
            const start = Math.round(at * beat), n = Math.round(beats * beat);
            let f = level, phase = 0;
            const loss = Math.exp(-decay / n);
            for (let i = 0; i < n; i++) {
                const j = (start + i) % length;
                const envelope = f * Math.min(1, i / attack, (n - i) / (n * 0.21));
                const wave = sine[phase & 8191] + shimmer * sine[(phase * 2.003) & 8191]
                    + 0.075 * sine[(phase * 3) & 8191];
                const value = envelope * wave;
                left[j] += value * (1 - balance);
                right[j] += value * (1 + balance);
                phase += step;
                f *= loss;
            }
        }
        for (let bar = 0; bar < 8; bar++) {
            // Let the game start immediately and share the first few
            // frames with the renderer, even on a slower phone.
            await yieldFrame();
            if (disposed) return;
            const chord = chords[bar], start = 4 * bar;
            for (let i = 1; i < 5; i++) {
                const spread = i % 2 ? -0.48 : 0.48;
                note(chord[i] + spread * 0.085, start, 5.2, 0.042, 12500, 0.78, spread, 0.34);
                note(chord[i] - spread * 0.085, start, 5.2, 0.03, 9900, 0.93, -spread, 0.16);
            }
            for (const t of [0, 0.75, 1.5, 2, 2.75, 3.5])
                note(chord[0] + (t === 2.75 ? 12 : 0), start + t, 0.62, 0.126, 400, 1.9, 0, 0.37);
            const sequence = bar % 2 ? [3, 2, 4, 1] : [1, 3, 2, 4];
            for (let i = 0; i < 4; i++) {
                if (i === 3 && bar % 2) continue;
                const key = chord[sequence[i]] + 12;
                const time = start + [0.5, 1.25, 2.5, 3.25][i];
                note(key, time, 1.25, 0.053, 290, 4.7, -0.13, 0.22);
                note(key, time + 0.75, 1.3, 0.024, 470, 4.5, 0.54, 0.1);
                note(key, time + 1.5, 1.45, 0.012, 710, 4, -0.61, 0.06);
            }
        }
        // Soft pitch-dropping kick, brushed snare and offbeat hats.
        for (let pulse = 0; pulse < 32; pulse++) {
            if (pulse % 8 === 0) await yieldFrame();
            if (disposed) return;
            let pitch = 92, phase = 0, kick = 0.19, snare = pulse % 2 ? 0.105 : 0;
            let filtered = 0, hat = 0.023, previous = 0;
            for (let i = 0; i < beat; i++) {
                phase += (pitch + 46) * sine.length / rate;
                pitch *= 0.9968;
                const noise = random();
                filtered += (noise - filtered) * 0.41;
                let sample = (kick * sine[phase & 8191] + snare * filtered) * Math.min(1, i / 90);
                if (i >= beat / 2) {
                    sample += (noise - previous) * hat * Math.min(1, (i - beat / 2) / 64);
                    hat *= 0.9978;
                }
                previous = noise;
                kick *= 0.99946;
                snare *= 0.99914;
                left[pulse * beat + i] += sample;
                right[pulse * beat + i] += sample;
            }
        }
        return buffer;
    }

    function build(c) {
        function gain(value, output) {
            const node = c.createGain();
            node.gain.value = value;
            node.connect(output);
            return node;
        }
        function loop(buffer, output) {
            const node = c.createBufferSource();
            node.buffer = buffer;
            node.loop = true;
            node.connect(output);
            node.start();
        }
        master = gain(0, c.destination);
        engine = gain(0.034, master);
        motor = c.createOscillator();
        const harmonics = new Float32Array([0, 0.58, 0.34, 0.23, 0.14, 0.065, 0.08, 0.04, 0.024]);
        motor.setPeriodicWave(c.createPeriodicWave(new Float32Array(harmonics.length), harmonics));
        motor.frequency.value = 42;
        motor.connect(engine);
        motor.start();
        growl = c.createOscillator();
        growl.frequency.value = 84.9;
        growl.connect(gain(0.33, engine));
        growl.start();

        const noise = c.createBuffer(1, c.sampleRate * 2, c.sampleRate);
        const samples = noise.getChannelData(0);
        for (let i = 0; i < samples.length; i++) samples[i] = random();
        function wind(output, hz, q) {
            const filter = c.createBiquadFilter();
            filter.type = "bandpass";
            filter.frequency.value = hz;
            filter.Q.value = q;
            filter.connect(output);
            loop(noise, filter);
            return filter;
        }
        tyres = gain(0, master);
        tread = wind(tyres, 620, 0.66);
        pan = c.createStereoPanner();
        pan.connect(master);
        pass = gain(0, pan);
        air = wind(pass, 330, 1.2);
        return score(c).then(buffer => {
            if (!buffer || disposed) return;
            const music = gain(0, master);
            loop(buffer, music);
            music.gain.setTargetAtTime(0.62, c.currentTime, 0.13);
        });
    }

    function fade(level) {
        const t = context.currentTime;
        const volume = master.gain;
        volume.cancelScheduledValues(t);
        volume.setTargetAtTime(level, t, 0.018);
    }

    async function start() {
        if (disposed) return;
        clearTimeout(suspendTimer);
        const ticket = ++generation;
        if (!context) {
            const Audio = globalThis.AudioContext || globalThis.webkitAudioContext;
            if (!Audio) return;
            context = new Audio({latencyHint:"interactive"});
        }
        const ready = context.resume();
        if (!master) build(context);
        await ready;
        if (ticket !== generation || disposed) return;
        active = true;
        prior = -1;
        fade(0.5);
    }

    function stop() {
        generation++;
        active = false;
        if (!context || disposed) return;
        fade(0);
        clearTimeout(suspendTimer);
        suspendTimer = setTimeout(() => {
            if (!active && !disposed) context.suspend().catch(() => {});
        }, 145);
    }

    function update(speedKmh, elapsedSeconds, rain01, scheduledTime) {
        if (!active || disposed) return;
        const speed = clamp(speedKmh, 450), rain = clamp(rain01);
        const time = clamp(elapsedSeconds, 1e9);
        const dt = prior < 0 ? 0 : clamp(time - prior, 0.15);
        const acceleration = dt ? clamp((speed - velocity) / (dt * 42)) : 0;
        prior = time;
        velocity = speed;
        const pace = clamp(speed / 220);
        const t = scheduledTime ?? context.currentTime;
        // A short pitch drop on each change of gear, then a gradual climb.
        const gear = Math.min(5, Math.floor(speed / 55));
        const rev = 42 + 0.53 * speed + 0.64 * (speed - 55 * gear) + 5 * acceleration;
        motor.frequency.setTargetAtTime(rev, t, 0.065);
        growl.frequency.setTargetAtTime(rev * 2.017, t, 0.084);
        engine.gain.setTargetAtTime(0.03 + 0.057 * pace + 0.022 * acceleration, t, 0.1);
        tyres.gain.setTargetAtTime(0.012 * rain + (0.034 + 0.073 * rain) * pace, t, 0.17);
        tread.frequency.setTargetAtTime(410 + 920 * rain + 750 * pace, t, 0.18);

        metres += dt * speed / 3.6;
        if (metres >= nextPass && speed > 30 && t >= passEnds) {
            passEnds = t + 0.7;
            nextPass = metres + 74 + random() * 24;
            side = -side;
            const peak = t + 0.22;
            air.frequency.setValueAtTime(340 + pace * 410, t);
            air.frequency.exponentialRampToValueAtTime(220 + pace * 95, t + 0.58);
            pan.pan.setValueAtTime(0.91 * side, t);
            pan.pan.linearRampToValueAtTime(-0.74 * side, t + 0.47);
            pass.gain.setValueAtTime(0, t);
            pass.gain.linearRampToValueAtTime(0.049 + pace * 0.095, peak);
            pass.gain.linearRampToValueAtTime(0, t + 0.68);
        }
    }

    async function render(duration, speedAt, rain01) {
        if (context || disposed) throw Error("Render the score on a fresh sound instance.");
        const rate = 48000;
        context = new OfflineAudioContext(2, Math.round(duration * rate), rate);
        await build(context);
        active = true;
        fade(0.5);
        // Keep the live engine, tyre and pass-by automation at 60 Hz
        // regardless of the video export rate or how slowly it encodes.
        for (let frame = 0; frame < duration * 60; frame++) {
            const t = frame / 60;
            update(speedAt(t), t, rain01, t);
        }
        master.gain.setValueAtTime(0.5, duration - 0.1);
        master.gain.linearRampToValueAtTime(0, duration);
        const mix = await context.startRendering();
        active = false;
        disposed = true;
        // Preserve the live balance and dynamics while leaving headroom
        // for AAC peaks. The interactive master is quiet by design.
        const left = mix.getChannelData(0), right = mix.getChannelData(1);
        let peak = 0;
        for (let i = 0; i < left.length; i++)
            peak = Math.max(peak, Math.abs(left[i]), Math.abs(right[i]));
        if (!(peak > 0)) throw Error("The offline mix was silent.");
        const gain = Math.min(5, 0.7 / peak);
        for (let i = 0; i < left.length; i++) {
            left[i] *= gain;
            right[i] *= gain;
        }
        return {rate, left, right};
    }

    function dispose() {
        if (disposed) return;
        stop();
        disposed = true;
        clearTimeout(suspendTimer);
        if (context) setTimeout(() => context.close().catch(() => {}), 145);
    }
    return {start, stop, update, dispose, render};
}
