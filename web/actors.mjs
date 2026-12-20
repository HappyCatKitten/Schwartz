// Optional names for Schwartz scene records. The SDK and Wasm stay independent
// of this adapter. Layout and bounds follow Actor::decode in src/scene.rs.
const kinds = "box sphere cylinder cone ring boulder slab cliff fir gate pylon crate platform charge lamp point spawn wind grass flowers beam stair barrel".split(" ");
const pointKind = kinds.indexOf("point"), rectLightFlag = 512, glassFlag = 1024;
const fields = {
    position: [3,-5000,5000,3], rotation: [6,-36000,36000,3], size: [9,0.005,1000,3],
    body: [19,["ghost","fixed","dynamic"]], mass: [20,0.01,10000], bounce: [21,0,1], friction: [22,0,2],
    action: [23,"still spin hover patrol pickup pulse lift switch goal target".split(" ")],
    speed: [24,-100,100], amplitude: [25,-250,250], phase: [26,-3600,3600], range: [27,0.05,500],
    link: [28,0,60000,1], axis: [29,["x","y","z"]], group: [30,0,16777215,1],
    shape: [31,["auto","box","sphere"]]
};
const material = {color: [12,0,2,3], roughness: [15,0.025,1], metal: [16,0,1], glow: [17,0,250], texture: [18,-6,6,1]};
const glassMaterial = {color: [12,0,1,3], roughness:material.roughness, opacity:[16,0,1],
    ior:[17,1,2.5], thicknessMm:fields.range};
const view = {position: [0,-6000,6000,3], yaw: [3,-1e5,1e5], pitch: [4,-1.567,1.567], fov: [5,15,110]};
const sessions = new WeakMap();

function entries(value) {
    if (!value || typeof value !== "object" || ![Object.prototype, null].includes(Object.getPrototypeOf(value)))
        throw new TypeError("Expected an object with named fields.");
    return Object.entries(value);
}

function write(row, schema, key, value) {
    if (!Object.hasOwn(schema,key)) throw new TypeError("Unknown field " + key);
    const [offset,lo,hi,width] = schema[key];
    if (Array.isArray(lo)) {
        const index = lo.indexOf(value);
        if (index < 0) throw new RangeError(key + " must be one of " + lo.join(", "));
        row[offset] = index;
        return;
    }
    const number = n => {
        if (!Number.isFinite(n) || n < Math.min(lo,Math.fround(lo)) || n > Math.max(hi,Math.fround(hi))
            || (width === 1 && !Number.isInteger(n))) throw new RangeError("Invalid " + key);
        return Math.fround(n);
    };
    if (width === 3) {
        if (!(Array.isArray(value) || ArrayBuffer.isView(value)) || value.length !== 3)
            throw new TypeError(key + " needs three numbers.");
        for (let i=0; i<3; i++) row[offset+i] = number(value[i]);
    } else row[offset] = number(value);
}

function read(row, schema) {
    const out = {};
    for (const [key,[i,values,,width]] of Object.entries(schema))
        out[key] = width === 3 ? row.slice(i,i+3) : Array.isArray(values) ? values[row[i]] : row[i];
    return out;
}

function camera(current, options) {
    const row = current.slice();
    for (const [key,value] of entries(options)) if (key !== "target") write(row,view,key,value);
    if (Object.hasOwn(options,"target")) {
        if ("yaw" in options || "pitch" in options) throw new TypeError("Use target or angles.");
        const target = [];
        write(target,view,"position",options.target);
        const [x,y,z] = target.map((n,i) => n-row[i]);
        if (!x && !y && !z) throw new RangeError("Camera position and target must differ.");
        row[3] = Math.atan2(x,-z);
        row[4] = Math.max(-1.567,Math.min(1.567,Math.atan2(y,Math.hypot(x,z))));
    }
    return row;
}

export function actors(engine) {
    const requireModule = name => {
        if (!engine?.modules?.includes(name)) throw new Error("Enable the " + name + " module.");
    };
    requireModule("renderer");
    if (!engine.api || engine.disposed) throw new Error("Initialize a live engine first.");
    if (sessions.has(engine)) return sessions.get(engine);
    let next = 1, busy = false, previous;
    const reserved = new Set();

    function apply(row, patch) {
        const glass = Boolean(row[2] & glassFlag);
        for (const [key,value] of entries(patch)) {
            if (key === "material") {
                for (const [k,v] of entries(value)) {
                    write(row,glass ? glassMaterial : material,k,v);
                    if (k === "texture" && v >= 0) requireModule("textures");
                    if (k === "texture" && v === -6) requireModule("texture_stream");
                    else if (k === "texture" && v < -1) requireModule("finishes");
                }
            } else if (key === "visible" || key === "castShadow") {
                if (typeof value !== "boolean") throw new TypeError(key + " must be boolean.");
                if (glass && key === "castShadow" && value)
                    throw new TypeError("Glass cannot cast an opaque shadow.");
                const mask = key === "visible" ? 1 : 4;
                row[2] = value ? row[2] & ~mask : row[2] | mask;
            } else {
                if (glass && key === "range") throw new TypeError("Use material.thicknessMm for glass.");
                write(row,fields,key,value);
                if ((key === "action" && value !== "still") || (key === "body" && value === "dynamic"))
                    requireModule("gameplay");
            }
        }
        // A rectangle occupies a point-light record. Its local XY plane
        // has full dimensions in metres and emits along local -Z.
        if (row[1] === pointKind && (row[2] & rectLightFlag) && row[11] !== 1)
            throw new RangeError("rectLight size must be [width, height, 1].");
        return row;
    }

    // Only copy rows touched by the edit. The SDK's Wasm setters validate
    // the whole submission before replacing any live actors.
    function batch(edit) {
        if (engine.disposed || !engine.api) throw new Error("Schwartz engine is unavailable or disposed.");
        if (busy) throw new Error("Use the draft passed to batch().");
        if (typeof edit !== "function" || edit.constructor.name === "AsyncFunction")
            throw new TypeError("batch needs a synchronous function.");
        const original = engine.actors;
        if (previous !== original) {
            for (const row of original) reserved.add(row[0]);
            previous = original;
        }
        let rows, active = true, lens = engine.camera, cursor = next;
        const changed = new Set();
        function check() {
            if (!active) throw new Error("This batch has closed.");
        }
        function table() {
            check();
            return rows ??= new Map(original.map(r => [r[0],r]));
        }
        function find(id) {
            const row = table().get(id);
            if (!row) throw new RangeError("Unknown actor ID " + id);
            return row;
        }
        const draft = {
            ids() { return Array.from(table().keys()); },
            add(kind, props = {}) {
                if (table().size >= 4096) throw new RangeError("Scene limit is 4096 actors.");
                const panel = kind === "rectLight", glass = kind === "glass";
                if (panel) requireModule("rect_lights");
                if (glass) requireModule("transmission");
                const code = glass ? 0 : panel ? pointKind : typeof kind === "string" ? kinds.indexOf(kind) : kind;
                if (code === 16) requireModule("gameplay");
                if (code >= 100) requireModule("levels");
                const row = engine.createActor(code);
                if (panel) row[2] |= rectLightFlag;
                if (glass) {
                    row[2] |= glassFlag | 4;
                    apply(row,{size:[1,1,.006],material:{color:[1,1,1],roughness:.08,opacity:.15,ior:1.52}});
                    row[18] = -1;
                }
                apply(row,props);
                if (glass && !Object.hasOwn(props.material ?? {}, "thicknessMm")) {
                    const mm = 1000 * Math.min(row[9],row[10],row[11]);
                    row[27] = Math.fround(Math.min(500,Math.max(.05,mm)));
                }
                while (reserved.has(cursor) || rows.has(cursor)) cursor++;
                if (cursor > 60000) throw new RangeError("Actor IDs exhausted.");
                row[0] = cursor++;
                rows.set(row[0],row);
                changed.add(row[0]);
                return row[0];
            },
            get(id) {
                const r = find(id);
                const glass = Boolean(r[2] & glassFlag);
                const kind = r[1] === 0 && glass ? "glass" :
                    r[1] === pointKind && (r[2] & rectLightFlag) ? "rectLight" : kinds[r[1]] ?? r[1];
                const props = read(r,fields);
                if (glass) delete props.range;
                return {id, kind, visible:!(r[2]&1), castShadow:!glass && !(r[2]&4),
                    ...props, material:read(r,glass ? glassMaterial : material)};
            },
            set(id, patch) {
                const row = apply(find(id).slice(),patch);
                rows.set(id,row);
                changed.add(id);
            },
            remove(id) {
                find(id);
                rows.delete(id);
                changed.add(id);
            },
            camera(options) {
                check();
                if (options !== undefined) lens = camera(lens,options);
                return read(lens,view);
            }
        };
        busy = true;
        try {
            const result = edit(draft);
            if (typeof result?.then === "function") throw new TypeError("batch cannot await promises.");
            if (engine.disposed || original !== engine.actors) throw new Error("Scene changed during batch.");
            if ((changed.size || lens !== engine.camera) && engine.stats[15])
                throw new Error("Stop gameplay with engine.play(0) before editing the scene.");
            if (changed.size) {
                for (const r of rows.values()) if (r[28] && !rows.has(r[28]))
                    throw new RangeError("Missing linked actor " + r[28]);
                if (changed.size === 1 && rows.size === original.length) {
                    const [id] = changed;
                    const index = original.findIndex(r => r[0] === id);
                    if (index !== -1) {
                        engine.buffer().set(rows.get(id));
                        if (!engine.api.set_actor(index)) throw new Error("Wasm rejected actor " + id);
                        original[index] = rows.get(id);
                    }
                } else {
                    engine.actors = [];
                    try {
                        for (const row of rows.values()) engine.addActor(row);
                        engine.updateActors();
                    } catch (error) {
                        engine.actors = original;
                        throw error;
                    }
                }
            }
            engine.camera = lens;
            next = cursor;
            return result;
        } finally {
            busy = active = false;
        }
    }

    const scene = {batch};
    for (const method of ["add","get","set","remove","camera","ids"])
        scene[method] = (...args) => batch(draft => draft[method](...args));
    sessions.set(engine,Object.freeze(scene));
    return scene;
}
