// No device is opened. Render stereo blocks for a host, a worker or a file.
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

class Mixer {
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
    playAt(cue, position, gain = 1) {
        const id = mixCues.indexOf(cue);
        if (id < 0) throw new RangeError("Expected impact, splash, switch or beacon.");
        this.api.mixer_cue(id, ...mixPoint(position), mixRange(gain,0,2,"gain"));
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
        // Physics can grow a shared Wasm memory between two render calls.
        if (this.#block?.buffer !== api.memory.buffer || this.#block.byteOffset !== ptr
            || this.#block.length !== out.length)
            this.#block = new Float32Array(api.memory.buffer, ptr, out.length);
        out.set(this.#block);
        return out;
    }
    dispose() {
        this.#api?.mixer_close();
        this.#api = null;
        this.#block = null;
    }
}

const mixCues = ["impact", "splash", "switch", "beacon"];
const mixEvents = Object.freeze({ pickup:1, win:2, throw:4, switch:8, jump:16, splash:32, impact:64 });
