function mixRange(value, min, max, label) {
    if (!Number.isFinite(value) || value < min || value > max)
        throw new RangeError(label + " must be a finite number in [" + min + ", " + max + "].");
    return value;
}

function mixPoint(value) {
    if (!(Array.isArray(value) || ArrayBuffer.isView(value)) || value.length !== 3)
        throw new TypeError("Expected an [x, y, z] position.");
    return Array.from({length:3}, (_,i) => mixRange(value[i], -1e6, 1e6, "coordinate"));
}

const mixCues = ["impact", "splash", "switch", "beacon"];

// Shared by the offline mixer and the renderer-backed Web Audio output.
// Audio input has its own fixed staging area in Wasm.
class MixerControls {
    playAt(cue, position, gain = 1) {
        const id = mixCues.indexOf(cue);
        if (id < 0) throw new RangeError("Expected impact, splash, switch or beacon.");
        this.api.mixer_cue(id, ...mixPoint(position), mixRange(gain,0,2,"gain"));
    }
    setWalls(walls) {
        const api = this.api;
        if (walls === null) {
            if (!api.mixer_walls(-1)) throw new Error("Inactive mixer.");
            return;
        }
        if (!Array.isArray(walls)) throw new TypeError("Expected a list of acoustic walls.");
        if (walls.length > 32) throw new RangeError("Expected at most 32 acoustic walls.");
        const data = new Float32Array(walls.length * 10);
        for (let i=0; i<walls.length; ++i) {
            const {center, size, rotation=[0,0,0], absorption=1} = walls[i];
            data.set(mixPoint(center), 10*i);
            data.set(mixPoint(size), 10*i+3);
            data.set(mixPoint(rotation), 10*i+6);
            data[10*i+9] = mixRange(absorption,0,1,"absorption");
        }
        new Float32Array(api.memory.buffer,api.mixer_input(),data.length).set(data);
        if (!api.mixer_walls(walls.length)) throw new RangeError("Wall dimensions must be positive.");
    }
    configureMusic(capacity, gain = 1) {
        if (!Number.isInteger(capacity) || capacity < 1 || capacity > 524288)
            throw new RangeError("Expected a capacity of 1 to 524288 stereo frames.");
        if (!this.api.mixer_music_configure(capacity, mixRange(gain,0,2,"gain")))
            throw new Error("Inactive mixer.");
    }
    setMusicGain(gain) {
        if (!this.api.mixer_music_gain(mixRange(gain,0,2,"gain")))
            throw new Error("Call configureMusic before changing music gain.");
    }
    pushMusic(pcm) {
        const api = this.api;
        if (!(pcm instanceof Float32Array) || pcm.length % 2 || pcm.buffer === api.memory.buffer)
            throw new TypeError("Expected an external Float32Array with interleaved stereo frames.");
        const count = Math.min(pcm.length/2, api.mixer_music_stat(0)-api.mixer_music_stat(1));
        if (!count) return 0;
        const input = new Float32Array(api.memory.buffer, api.mixer_input(), 8192);
        let accepted = 0;
        while (accepted < count) {
            const n = Math.min(4096, count-accepted);
            input.set(n*2 === pcm.length ? pcm : pcm.subarray(2*accepted, 2*(accepted+n)));
            const sent = api.mixer_music_push(n);
            accepted += sent;
            if (sent !== n) break;
        }
        return accepted;
    }
    musicStats() {
        const read = this.api.mixer_music_stat;
        return {capacity:read(0), queued:read(1), played:read(2), underruns:read(3),
            missing:read(4), starved:!!read(5), ended:!!read(6)};
    }
    finishMusic() { this.api.mixer_music_finish(); }
    stopMusic() { this.api.mixer_music_stop(); }
}

// @if renderer
// The listener and scheduling belong to the renderer-backed Sound host.
// @else
class Mixer extends MixerControls {
    static #compiled;
    static get events() { return mixEvents; }
    #api;
    #sampleRate;
    #block;
    static async create(sampleRate = 48000) {
        Mixer.#compiled ??= Promise.resolve(decodePayload(payload.wasm)).then(bytes=>WebAssembly.compile(bytes));
        return new Mixer(await WebAssembly.instantiate(await Mixer.#compiled), sampleRate);
    }
    constructor(instance, sampleRate = 48000) {
        super();
        const api = instance?.exports ?? instance;
        if (!api?.memory || typeof api.mixer_open !== "function")
            throw new TypeError("Expected a Schwartz audio SDK instance.");
        if (!Number.isInteger(sampleRate) || sampleRate < 8000 || sampleRate > 192000)
            throw new RangeError("sampleRate must be an integer from 8000 to 192000.");
        if (!api.mixer_open(sampleRate)) throw new Error("This instance already has a mixer.");
        this.#sampleRate = sampleRate;
        this.#api = api;
    }
    get api() {
        if (!this.#api) throw new Error("The mixer has been disposed.");
        return this.#api;
    }
    get sampleRate() { return this.#sampleRate; }
    setListener(position, yaw = 0) {
        this.api.mixer_listener(...mixPoint(position), mixRange(yaw,-1e6,1e6,"yaw"));
    }
    setAmbience(wind = 0, water = 0, waterPan = 0) {
        this.api.mixer_environment(mixRange(wind,0,2,"wind"), mixRange(water,0,1,"water"),
            mixRange(waterPan,-1,1,"waterPan"));
    }
    render(frames, events = 0) {
        if (!Number.isInteger(frames) || frames < 1 || frames > 4096)
            throw new RangeError("Expected 1 to 4096 stereo frames.");
        return this.renderInto(new Float32Array(frames * 2), events);
    }
    renderInto(out, events = 0) {
        const api = this.api;
        if (!(out instanceof Float32Array) || out.length < 2 || out.length > 8192 || out.length % 2
            || out.buffer === api.memory.buffer)
            throw new TypeError("Expected an external Float32Array for 1 to 4096 stereo frames.");
        if (!Number.isInteger(events) || events < 0 || events > 127)
            throw new RangeError("Expected a combination of Mixer.events flags.");
        const ptr = api.mixer_render(out.length/2, events);
        if (!ptr) throw new Error("Inactive mixer.");
        // A single view also handles irregular block sizes. Refresh only
        // when a shared Wasm heap grows or the stream has been replaced.
        if (this.#block?.buffer !== api.memory.buffer || this.#block.byteOffset !== ptr)
            this.#block = new Float32Array(api.memory.buffer, ptr, 8192);
        if (out.length === 8192) out.set(this.#block);
        else for (let i=0; i<out.length; ++i) out[i] = this.#block[i];
        return out;
    }
    dispose() {
        this.#api?.mixer_close();
        this.#api = null;
        this.#block = null;
    }
}

const mixEvents = Object.freeze({ pickup:1, win:2, throw:4, switch:8, jump:16, splash:32, impact:64 });
// @end
