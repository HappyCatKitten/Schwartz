// The same graph API is available in workers and graphical game builds.
const navCleanup = typeof FinalizationRegistry === "function"
    ? new FinalizationRegistry(([api, key]) => api.nav_drop(key)) : null;
const navStates = ["waiting", "moving", "arrived"];

function navId(n) {
    if (!Number.isInteger(n) || n < 0 || n >= 0xffffffff) throw new RangeError("Invalid navigation ID.");
    return n;
}
function navNumber(n, min = -Infinity) {
    if (!Number.isFinite(n) || !Number.isFinite(Math.fround(n)) || Math.fround(n) < min)
        throw new RangeError("Invalid navigation coordinate, distance or cost.");
    return n;
}
function navPoint(p) {
    if (!(Array.isArray(p) || ArrayBuffer.isView(p)) || p.length !== 3) throw new TypeError("Expected a 3D waypoint.");
    return [navNumber(p[0]), navNumber(p[1]), navNumber(p[2])];
}

class Navigation {
    static #code;
    #api;
    #key;
    static async create() {
// @if renderer
        throw new Error("Use new Navigation(engine.api) in a graphical SDK.");
// @else
        Navigation.#code ??= Promise.resolve(decodePayload(payload.wasm)).then(bytes => WebAssembly.compile(bytes));
        return new Navigation(await WebAssembly.instantiate(await Navigation.#code));
// @end
    }
    constructor(instance) {
        const api = instance?.exports ?? instance;
        if (typeof api?.nav_new !== "function") throw new TypeError("Enable the navigation module.");
        const key = api.nav_new();
        if (!key) throw new RangeError("Too many graphs. Dispose unused graphs.");
        this.#key = key;
        this.#api = api;
        navCleanup?.register(this, [api, key], this);
    }
    get api() {
        if (!this.#key) throw new Error("This navigation graph has been disposed.");
        return this.#api;
    }
    dispose() {
        if (this.#key) {
            navCleanup?.unregister(this);
            this.#api.nav_drop(this.#key);
            this.#key = 0;
            this.#api = undefined;
        }
    }
    addNode(point) {
        const id = this.api.nav_node(this.#key, ...navPoint(point));
        if (id < 0) throw new RangeError("Waypoint limit reached.");
        return id;
    }
    nearest(point, radius = Infinity) {
        const id = this.api.nav_nearest(this.#key, ...navPoint(point), radius === Infinity ? radius : navNumber(radius, 0));
        return id < 0 ? null : id;
    }
    connect(from, to, cost) {
        const id = this.api.nav_link(this.#key, navId(from), navId(to), navNumber(cost, 0));
        if (id < 0) throw new RangeError("Expected distinct waypoints, space for another link and positive cost.");
        return id;
    }
    setCost(link, cost) {
        if (!this.api.nav_edit(this.#key, 0, navId(link), navNumber(cost, 0))) throw new RangeError("Invalid link or cost.");
    }
    #block(kind, id, blocked) {
        if (typeof blocked !== "boolean") throw new TypeError("Expected a boolean closure state.");
        if (!this.api.nav_edit(this.#key, kind, navId(id), Number(blocked))) throw new RangeError("Unknown link or node.");
    }
    setBlocked(link, blocked) { this.#block(1, link, blocked); }
    setNodeBlocked(node, blocked) { this.#block(2, node, blocked); }
    find(from, to) {
        const api = this.api;
        const cost = api.nav_find(this.#key, navId(from), navId(to));
        if (cost < 0) return null;
        const length = api.nav_count(this.#key);
        const ptr = api.nav_path(this.#key);
        return {cost, path: Array.from(new Uint32Array(api.memory.buffer, ptr, length))};
    }
    spawn(from, to) {
        const id = this.api.nav_spawn(this.#key, navId(from), navId(to)) >>> 0;
        if (!id) throw new RangeError("Invalid endpoints or follower limit reached.");
        return id;
    }
    setGoal(agent, node) {
        if (!this.api.nav_goal(this.#key, navId(agent), navId(node))) throw new RangeError("Unknown follower or destination.");
    }
    remove(agent) {
        if (!this.api.nav_remove(this.#key, navId(agent))) throw new RangeError("Unknown follower.");
    }
    advance(agent, distance) {
        const api = this.api;
        const ptr = api.nav_advance(this.#key, navId(agent), navNumber(distance, 0));
        if (!ptr) throw new RangeError("Unknown follower.");
        const [x,y,z, status] = new Float32Array(api.memory.buffer, ptr, 4);
        return {position:[x,y,z], status:navStates[status]};
    }
}
