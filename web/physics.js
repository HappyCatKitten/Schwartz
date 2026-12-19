// The Rust solver owns the bodies. JS only validates inputs and copies rows.
const simWidth = 22;
const simMaxBodies = 512;
const simCleanup = typeof FinalizationRegistry === "function"
    ? new FinalizationRegistry(([api, handle]) => api.sim_dispose(handle)) : null;

function simNumber(value, name, min = -1e6, max = 1e6) {
    if (!Number.isFinite(value) || value < Math.min(min, Math.fround(min)) || value > Math.max(max, Math.fround(max)))
        throw new RangeError(`${name} must be a finite number in [${min}, ${max}].`);
    return Math.fround(value);
}

function simVector(value, name, n = 3, min, max) {
    if (!(Array.isArray(value) || ArrayBuffer.isView(value)) || value.length !== n)
        throw new TypeError(`${name} needs ${n} numbers.`);
    return Array.from({length: n}, (_, i) => simNumber(value[i], name, min, max));
}

function simOptions(options) {
    if (!options || typeof options !== "object" || Array.isArray(options)
        || Object.keys(options).some(k => k !== "gravity" && k !== "ground"))
        throw new TypeError("Expected { gravity, ground }.");
    const {gravity = 9.81, ground = true} = options;
    if (typeof ground !== "boolean") throw new TypeError("ground must be boolean.");
    return {gravity: simNumber(gravity, "gravity", -1000, 1000), ground};
}

function simRow(b, shape, restoreId = 0) {
    if (!b || typeof b !== "object" || Array.isArray(b))
        throw new TypeError("Expected a body description.");
    if (!["sphere", "box"].includes(shape) || (b.shape !== undefined && shape !== b.shape))
        throw new TypeError("Expected a sphere or box.");
    const size = shape === "sphere" ? "radius" : "halfExtents";
    const keys = [size, "position", "rotation", "velocity", "angularVelocity", "mass", "friction", "restitution", "enabled"];
    if (restoreId) {
        keys.push("id", "shape", "sleepTicks");
        if (b.id !== restoreId || keys.some(k => b[k] === undefined))
            throw new RangeError("Incomplete or unordered snapshot body.");
    }
    for (const key of Object.keys(b))
        if (key !== "shape" && !keys.includes(key)) throw new TypeError("Unknown body field " + key);
    const {radius = 0.5, halfExtents = [0.5, 0.5, 0.5], mass = 1, friction = 0.66, restitution = 0.18,
        position = [0, 0, 0], rotation = [0, 0, 0, 1], velocity = [0, 0, 0],
        angularVelocity = [0, 0, 0], sleepTicks = 0, enabled = true} = b;
    if (typeof enabled !== "boolean") throw new TypeError("enabled must be boolean.");
    if (!Number.isInteger(sleepTicks) || sleepTicks < 0 || sleepTicks > 50)
        throw new RangeError("Invalid sleep counter.");
    const dims = shape === "sphere" ? [1, simNumber(radius, size, 0.005, 10000), 0, 0]
        : [2, ...simVector(halfExtents, size, 3, 0.005, 10000)];
    const q = simVector(rotation, "rotation", 4);
    const norm = Math.hypot(...q);
    if (!norm || (restoreId && Math.abs(1 - norm) > 0.000004))
        throw new RangeError("Invalid rotation quaternion.");
    // Restoring a saved quaternion must preserve its f32 bits.
    if (!restoreId) for (let i = 0; i < 4; i++) q[i] /= norm;
    return [...dims, mass === 0 ? 0 : simNumber(mass, "mass", 0.001),
        simNumber(friction, "friction", 0, 4), simNumber(restitution, "restitution", 0, 1),
        ...simVector(position, "position"), ...q, ...simVector(velocity, "velocity"),
        ...simVector(angularVelocity, "angularVelocity"), sleepTicks, Number(enabled)];
}

function simBody(r, id) {
    const dims = r[0] === 1 ? {shape: "sphere", radius: r[1]}
        : {shape: "box", halfExtents: Array.from(r.subarray(1, 4))};
    return {id, ...dims, mass: r[4], friction: r[5], restitution: r[6],
        position: Array.from(r.subarray(7, 10)), rotation: Array.from(r.subarray(10, 14)),
        velocity: Array.from(r.subarray(14, 17)), angularVelocity: Array.from(r.subarray(17, 20)),
        sleepTicks: r[20], enabled: Boolean(r[21])};
}

class PhysicsWorld {
    static #compiled;
    #api;
    #handle;
    #settings;
    #tick = 0;
    #count = 0;

    static async create(options = {}) {
// @if renderer
        throw new Error("This SDK includes a renderer. Use new PhysicsWorld(engine.api, options).");
// @else
        PhysicsWorld.#compiled ??= Promise.resolve(decodePayload(payload.wasm)).then(bytes=>WebAssembly.compile(bytes));
        const instance = await WebAssembly.instantiate(await PhysicsWorld.#compiled);
        return new PhysicsWorld(instance, options);
// @end
    }

    constructor(instance, options = {}) {
        const api = instance?.exports ?? instance;
        if (!api?.memory || typeof api.sim_new !== "function")
            throw new TypeError("Expected a Schwartz Wasm instance or exports with physics_api.");
        this.#settings = simOptions(options);
        this.#handle = api.sim_new(this.#settings.gravity, Number(this.#settings.ground));
        if (!this.#handle) throw new RangeError("World limit reached. Dispose unused worlds.");
        this.#api = api;
        simCleanup?.register(this, [api, this.#handle], this);
    }

    #live() {
        if (!this.#handle) throw new Error("This PhysicsWorld has been disposed.");
        return this.#api;
    }

    // Wasm memory can grow between calls. Never retain views across a call.
    #buffer(words) {
        const api = this.#live();
        const ptr = api.sim_buffer();
        return new Float32Array(api.memory.buffer, ptr, words);
    }

    #check(id) {
        this.#live();
        if (!Number.isInteger(id) || id < 1 || id > this.#count) throw new RangeError("Unknown body ID.");
    }

    get tick() { this.#live(); return this.#tick; }
    get count() { this.#live(); return this.#count; }
    get gravity() { this.#live(); return this.#settings.gravity; }
    get ground() { this.#live(); return this.#settings.ground; }

    #add(b, shape) {
        this.#live();
        if (this.#count >= simMaxBodies) throw new RangeError("A world supports 512 bodies.");
        const row = simRow(b, shape);
        this.#buffer(simWidth).set(row);
        const id = this.#api.sim_add(this.#handle);
        if (!id) throw new RangeError("Invalid body. Static bodies must start at rest.");
        this.#count = id;
        return id;
    }

    addBody(b) { return this.#add(b, b?.shape); }
    addSphere(b = {}) { return this.#add(b, "sphere"); }
    addBox(b = {}) { return this.#add(b, "box"); }

    body(id) {
        this.#check(id);
        if (this.#api.sim_read(this.#handle, id) !== 1) throw new Error("Body unavailable.");
        return simBody(this.#buffer(simWidth), id);
    }

    #motion(id, impulse, a, b) {
        this.#check(id);
        const input = [...simVector(a, "motion"), ...simVector(b, "offset or spin")];
        this.#buffer(6).set(input);
        if (!this.#api.sim_motion(this.#handle, id, impulse))
            throw new RangeError("Static body or motion outside simulation limits.");
    }

    applyImpulse(id, impulse, offset = [0, 0, 0]) { this.#motion(id, 1, impulse, offset); }
    setVelocity(id, linear, angular = [0, 0, 0]) { this.#motion(id, 0, linear, angular); }

    setEnabled(id, enabled) {
        this.#check(id);
        if (typeof enabled !== "boolean") throw new TypeError("enabled must be boolean.");
        if (!this.#api.sim_enable(this.#handle, id, Number(enabled))) throw new Error("Body unavailable.");
    }

    step(ticks = 1) {
        const api = this.#live();
        if (!Number.isInteger(ticks) || ticks < 1 || ticks > 900 || !Number.isSafeInteger(this.#tick + ticks))
            throw new RangeError("Expected 1 to 900 whole ticks within the safe integer range.");
        const contacts = api.sim_step(this.#handle, ticks);
        if (contacts < 0) throw new Error("Simulation failed.");
        this.#tick += ticks;
        const [lastContacts, strongestImpact, x, y, z] = this.#buffer(5);
        const report = {tick: this.#tick, ticks, contacts, lastContacts, strongestImpact,
            impactPosition: strongestImpact > 0 ? [x, y, z] : null};
// @if constraints
        const count = this.#buffer(6)[5];
        report.breaks = [];
        if (count) {
            const data = this.#buffer(6+count*7);
            const ids = new Uint32Array(data.buffer,data.byteOffset,data.length);
            for (let i=6; i<data.length; i+=7)
                report.breaks.push({joint:ids[i],tick:this.#tick-ticks+1+data[i+1],
                    point:Array.from(data.subarray(i+2,i+5)),impulse:data[i+5],angularImpulse:data[i+6]});
        }
// @end
        return report;
    }

    querySphere(center, radius) {
        const c = simVector(center, "center");
        const n = this.#live().sim_query(this.#handle, ...c, simNumber(radius, "radius", 0));
        if (n < 0) throw new Error("Query failed.");
        return Array.from(this.#buffer(n));
    }

// @if constraints
    #integer(n, name, min = 1, max = 0xffffffff) {
        if (!Number.isInteger(n) || n < min || n > max) throw new RangeError("Invalid " + name);
        return n;
    }

    #anchor({body = 0, local = [0,0,0]} = {}) {
        if (body !== 0) this.#check(body);
        return [body, simVector(local, "local")];
    }

    #config(options, defaults) {
        for (const key of Object.keys(options))
            if (!Object.hasOwn(defaults, key)) throw new TypeError("Unknown field " + key);
        return Object.keys(defaults).map(key => simNumber(
            options[key] === undefined ? defaults[key] : options[key], key, -1e8, 1e8));
    }

    #hit(row) {
        return row[0] < 0 ? null : {body:row[0], point:Array.from(row.subarray(1,4)),
            normal:Array.from(row.subarray(4,7)), distance:row[7]};
    }

    castRay(origin, direction, limit, ignore = null) {
        const d = simVector(direction, "direction");
        if (Math.hypot(...d) < 1e-8) throw new RangeError("Ray needs a nonzero direction.");
        if (ignore !== null && ignore !== 0) this.#check(ignore);
        const row = [...simVector(origin, "origin"), ...d, simNumber(limit,"limit",0)];
        this.#buffer(7).set(row);
        if (!this.#live().sim_cast(this.#handle, ignore ?? -1)) throw new Error("Ray unavailable.");
        return this.#hit(this.#buffer(8));
    }

    addJoint({kind = "ball", a, b, length = 0, axis = [0,1,0],
        breakImpulse = Infinity, breakAngularImpulse = Infinity}) {
        const type = ["ball","distance","rope","hinge","weld"].indexOf(kind);
        if (type < 0) throw new TypeError("Unknown joint kind.");
        const [i, x] = this.#anchor(a), [j, y] = this.#anchor(b);
        const threshold = t => t === Infinity ? t : simNumber(t, "break threshold", 0, 3.4e38);
        const data = [...x, ...y, simNumber(length, "length", 0), ...simVector(axis, "axis"),
            threshold(breakImpulse), threshold(breakAngularImpulse)];
        this.#buffer(12).set(data);
        const id = this.#live().sim_joint(this.#handle, type, i, j) >>> 0;
        if (!id) throw new RangeError("Invalid joint, anchors or capacity.");
        return id;
    }

    #connection(id, repair) {
        if (!this.#live().sim_connection(this.#handle, this.#integer(id,"joint"), repair))
            throw new RangeError("Unknown joint.");
        const [broken, impulse, angularImpulse] = this.#buffer(3);
        return {broken:!!broken, impulse, angularImpulse};
    }

    joint(id) { return this.#connection(id, 0); }
    repairJoint(id) { return this.#connection(id, 1); }

    addVehicle(body, options = {}) {
        this.#check(body);
        const data = this.#config(options, {track:1.55, wheelbase:2.68, mountY:0, radius:0.33,
            restLength:0.35, stiffness:36000, damping:3700, grip:1.15, driveForce:9500,
            brakeForce:16500, maxSpeed:34, maxSteer:0.48});
        this.#buffer(12).set(data);
        const id = this.#live().sim_vehicle(this.#handle, body) >>> 0;
        if (!id) throw new RangeError("Invalid chassis, suspension or drive parameters.");
        return id;
    }

    drive(id, {throttle = 0, brake = 0, steer = 0} = {}) {
        const args = [this.#integer(id,"vehicle"), simNumber(throttle,"throttle",-1,1),
            simNumber(brake,"brake",0,1), simNumber(steer,"steer",-1,1)];
        if (!this.#live().sim_drive(this.#handle, ...args)) throw new RangeError("Unknown vehicle.");
    }

    vehicle(id) {
        if (!this.#live().sim_ride(this.#handle, this.#integer(id,"vehicle")))
            throw new RangeError("Unknown vehicle.");
        const r = this.#buffer(82);
        return {body:r[0], speed:r[1], wheels:Array.from({length:4}, (_, i) => {
            const w = r.subarray(2+i*20);
            return {center:Array.from(w.subarray(0,3)), rotation:Array.from(w.subarray(3,7)),
                compression:w[7], load:w[8], steer:w[9], spin:w[10], angle:w[11], contact:this.#hit(w.subarray(12))};
        })};
    }

    addCloth({origin, columnStep, rowStep, columns, rows, substeps = 2, iterations = 5, ...config}) {
        this.#integer(columns,"columns",2,8192);
        this.#integer(rows,"rows",2,8192);
        this.#integer(substeps,"substeps",1,8);
        this.#integer(iterations,"iterations",1,16);
        const data = [...simVector(origin,"origin"), ...simVector(columnStep,"columnStep"),
            ...simVector(rowStep,"rowStep"), ...this.#config(config, {pointMass:0.02, radius:0.025,
            stretch:2e-5, shear:1e-4, bend:0.018, damping:1.6, friction:0.5})];
        this.#buffer(16).set(data);
        const id = this.#live().sim_cloth(this.#handle, columns, rows, substeps, iterations) >>> 0;
        if (!id) throw new RangeError("Invalid cloth geometry, settings or capacity.");
        return id;
    }

    #clothOp(id, op, vertex, v, body = 0) {
        this.#integer(id,"cloth");
        this.#integer(vertex,"vertex",0,16383);
        const row = simVector(v,"vector");
        this.#buffer(3).set(row);
        if (!this.#live().sim_cloth_op(this.#handle,id,op,vertex,body))
            throw new RangeError("Invalid cloth, vertex or vector.");
    }

    pinCloth(id, vertex, anchor) {
        const [body, v] = this.#anchor(anchor);
        this.#clothOp(id,0,vertex,v,body);
    }
    unpinCloth(id, vertex) { this.#clothOp(id,1,vertex,[0,0,0]); }
    setClothWind(id, acceleration) { this.#clothOp(id,2,0,acceleration); }
    impulseCloth(id, vertex, impulse) { this.#clothOp(id,3,vertex,impulse); }

    cloth(id) {
        this.#integer(id,"cloth");
        const page = offset => {
            const count = this.#live().sim_fabric(this.#handle, id, offset);
            if (!count) throw new RangeError("Unknown cloth or offset.");
            return count;
        };
        let n = page(0);
        const [columns,rows,contacts,maxStrain] = this.#buffer(4);
        const size = columns * rows;
        const arrays = Array.from({length:3}, () => new Float32Array(size*3));
        for (let offset=0; offset<size; ) {
            if (offset > 0) n = page(offset);
            const data = this.#buffer(4+9*n);
            for (let k=0;k<3;k++) arrays[k].set(data.subarray(4+3*n*k,4+3*n*(k+1)),3*offset);
            offset += n;
        }
        const indices = new Uint32Array(6*(columns-1)*(rows-1));
        for (let y=0,k=0; y<rows-1; y++) for (let x=0; x<columns-1; x++) {
            const i=x+y*columns, j=i+columns;
            indices.set([i,i+1,j+1,i,j+1,j],k);
            k+=6;
        }
        return {columns, rows, contacts, maxStrain, indices, positions:arrays[0],
            velocities:arrays[1], normals:arrays[2]};
    }

    #remove(kind,id) {
        return !!this.#live().sim_constraint(this.#handle,kind,this.#integer(id,"constraint"));
    }
    removeJoint(id) { return this.#remove(1,id); }
    removeVehicle(id) { return this.#remove(2,id); }
    removeCloth(id) { return this.#remove(3,id); }
// @end

    snapshot() {
// @if constraints
        if (this.#live().sim_constraint(this.#handle,0,0))
            throw new Error("Version 1 snapshots only support unconstrained rigid bodies.");
// @end
        const n = this.#live().sim_read(this.#handle, 0);
        if (n !== this.#count) throw new Error("World unavailable.");
        const rows = this.#buffer(n * simWidth);
        const bodies = Array.from({length: n}, (_, i) =>
            simBody(rows.subarray(i * simWidth, (i + 1) * simWidth), i + 1));
        return {version: 1, tick: this.#tick, ...this.#settings, bodies};
    }

    restore(state) {
        this.#live();
        const {version, tick, gravity, ground, bodies} = state ?? {};
        if (version !== 1 || !Number.isSafeInteger(tick) || tick < 0 || gravity === undefined
            || ground === undefined || !Array.isArray(bodies) || bodies.length > simMaxBodies)
            throw new RangeError("Invalid physics snapshot.");
        const settings = simOptions({gravity, ground});
        const data = new Float32Array(bodies.length * simWidth);
        for (let i = 0; i < bodies.length; i++) {
            const b = bodies[i];
            data.set(simRow(b, b?.shape, i + 1), i * simWidth);
        }
        this.#buffer(data.length).set(data);
        if (!this.#api.sim_restore(this.#handle, settings.gravity, Number(ground), bodies.length))
            throw new RangeError("Invalid snapshot body state.");
        this.#settings = settings;
        this.#tick = tick;
        this.#count = bodies.length;
    }

    clear() { this.restore({version: 1, tick: 0, ...this.#settings, bodies: []}); }

    fork() {
        const copy = new PhysicsWorld(this.#live(), this.#settings);
        try {
            copy.restore(this.snapshot());
            return copy;
        } catch (error) {
            copy.dispose();
            throw error;
        }
    }

    dispose() {
        if (!this.#handle) return;
        simCleanup?.unregister(this);
        this.#api.sim_dispose(this.#handle);
        this.#handle = 0;
        this.#api = null;
    }
}
