// Companion to check_modules.py. Supply the common stem of a generated
// .mjs SDK, .html player and .json report to audit a bundle manually.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";
import { Script } from "node:vm";
import { gunzipSync } from "node:zlib";

const stem = process.argv[2];
assert(stem, "Usage: node tools/audit.mjs PATH_WITHOUT_EXTENSION [--origin=http://127.0.0.1:PORT]");
const report = JSON.parse(readFileSync(stem + ".json", "utf8"));
const has = name => report.modules.includes(name);
const advanced = ["radiance", "shadow_pages", "upscale", "rect_lights", "reflection_maps"].some(has);
const rgbaUpload = ["radiance", "texture_stream", "reflection_maps"].some(has);
const exercisePages = process.argv.includes("--exercise-pages");
const sdk = readFileSync(stem + ".mjs", "utf8");
const [host, packed] = sdk.replaceAll("\r\n", "\n").split("\nconst payload=");
const payload = JSON.parse(packed.slice(0, packed.indexOf(";\n")));
const unpack = text => report.compact ? gunzipSync(Buffer.from(text,"base64")) : Buffer.from(text,"base64");
const wasm = unpack(payload.wasm);
assert.equal(Buffer.from(payload.wasm,"base64").length,report.embedded_wasm_bytes);
// Node loads the SDK from disk. For a streamed bundle only, emulate its
// deployment URL during module initialization. The actual HTTP range reader,
// SDK factory and Wasm runtime are unchanged.
async function importSDK() {
    const file = pathToFileURL(stem + ".mjs");
    if (!report.external) return import(file.href);
    const origin = process.argv.find(arg => arg.startsWith("--origin="))?.slice(9);
    assert(origin && /^http:\/\/127\.0\.0\.1:\d+\/?$/.test(origin),
        "For a streamed game, serve its directory with tools/serve.py and pass --origin=http://127.0.0.1:PORT");
    const ActualURL = globalThis.URL;
    const served = new ActualURL(file.pathname.split("/").at(-1), origin).href;
    globalThis.URL = class extends ActualURL {
        constructor(path, base) { super(path, base === file.href ? served : base); }
    };
    try { return await import(file.href); }
    finally { globalThis.URL = ActualURL; }
}
const api = await importSDK();
assert.equal(Buffer.byteLength(sdk), report.sdk_bytes);
assert.equal(Buffer.byteLength(host), report.sdk_host_js_bytes);
assert.equal(wasm.length, report.wasm_bytes);
assert.deepEqual(api.modules, report.modules);
assert.equal(typeof api.createEngine === "function", has("renderer"));
assert.equal(typeof api.Sound === "function", has("audio") && has("renderer"));
assert.equal(typeof api.Mixer === "function", has("audio") && !has("renderer"));
assert.equal(typeof api.PhysicsWorld === "function", has("physics_api"));

assert.equal(typeof api.MatchServer === "function", has("multiplayer"));
assert.equal(typeof api.MatchClient === "function", has("multiplayer"));
assert.equal(typeof api.Navigation === "function", has("navigation"));
for (const name of ["PageJobs", "PageSource"]) assert.equal(typeof api[name] === "function", has("jobs"), name);
if (has("jobs")) {
    const pool = new api.PageJobs({workers:0});
    try {
        const file = pool.embedded("AAECAwQF");
        assert(file instanceof api.PageSource);
        assert.deepEqual([...await file.get(2, 3)], [2,3,4]);
        assert.equal(pool.stats().completed, 1);
    } finally { pool.close(); }
    assert.equal(pool.stats().mode, "closed");
}
const binary = await WebAssembly.compile(wasm);
const exported = new Set(WebAssembly.Module.exports(binary).filter(e => e.kind === "function").map(e => e.name));
const exportsByModule = {
    renderer: ["init", "frame", "transfer", "read_scene", "make_actor", "set_actor", "set_actors",
        "settings", "elevation", "rewind_effects", "modules_ptr", "modules_len"],
    multiplayer: ["net_host", "net_connect", "net_predict", "net_receive", "net_reconcile", "net_snapshot", "net_drop"],
    navigation: ["nav_new", "nav_node", "nav_link", "nav_find", "nav_advance", "nav_drop"],
    occlusion: ["set_occlusion", "occlusion_stats"],
    horizon_ao: ["set_horizon_ao"], storm_sky: ["set_lightning"],
    weather: ["weather_control", "weather_state"], probes: ["set_probe", "probe_stats"],
    tiled_lights: ["set_tiled_lights", "set_light_profile"],
    local_shadows: ["set_local_shadow_budget", "local_shadow_stats"],
    rect_lights: ["set_rect_lights"], reflection_maps: ["set_reflection_maps"],
    surface_cache: ["set_surface_cache", "configure_surface_cache"],
    adaptive_probes: ["set_adaptive_probes"],
    card_occluders: ["set_surface_occluders"],
    radiosity: ["set_radiosity"],
    transport_links: ["set_transport_links"],
    exposure: ["set_exposure"], canopy: ["set_canopy"], aerial: ["set_aerial"],
    stellar: ["set_stellar"], satellite: ["set_satellite"], swell: ["set_swell", "sample_swell"],
    buoyancy: ["boat_init", "boat_step", "set_wake"],
    contact_shadows:["set_contact_shadows"],
    checkpoint:["cp_buffer", "cp_apply", "cp_clear"],
    partition: ["wp_directory", "wp_mount", "wp_unmount", "wp_config", "wp_requests", "wp_pending",
        "wp_reply", "wp_find", "wp_edit", "wp_save", "wp_restore", "wp_stats"],
    texture_stream: ["vt_directory", "vt_validate", "vt_mount", "vt_unmount", "vt_config",
        "vt_requests", "vt_pending", "vt_reply", "vt_stats"],
    gameplay: ["play", "waypoint", "reduced_motion"], levels: ["load_level"], models: ["load_model"],
    upscale: ["set_render_scale"], radiance: ["set_radiance"], shadow_pages: ["set_shadow_pages"],
    shadow_feedback: ["set_shadow_feedback", "receive_shadow_feedback"],
    virtual_geometry: ["vg_directory", "vg_mount", "vg_config", "vg_mode", "vg_requests", "vg_reply", "vg_stats"],
    worlds: ["preset"], terrain: ["paint", "terrain_ray"], flora: ["foliage"], audio: has("renderer") ? ["mixer_init", "mix_audio"] :
        ["mixer_open", "mixer_close", "mixer_cue", "mixer_listener", "mixer_environment", "mixer_render"],
    physics_api: ["sim_new", "sim_dispose", "sim_add", "sim_step", "sim_read", "sim_query",
        "sim_enable", "sim_buffer", "sim_motion", "sim_restore"],
};
for (const [module, names] of Object.entries(exportsByModule)) {
    for (const name of names) assert.equal(exported.has(name), has(module), "Wasm " + name);
}

for (const name of ["cast", "constraint", "joint", "connection", "vehicle", "drive", "ride", "cloth", "cloth_op", "fabric"])
    assert.equal(exported.has("sim_" + name), has("constraints") && has("physics_api"), "sim_" + name);

for (const name of ["input", "walls", "music_configure", "music_push", "music_gain", "music_finish", "music_stop", "music_stat"])
    assert.equal(exported.has("mixer_" + name), has("audio"), "mixer_" + name);

assert.equal(exported.has("lighting_stats"), advanced, "Wasm lighting_stats");
assert.equal(exported.has("vg_mount_detail"), has("instancing") && has("virtual_geometry"), "Wasm vg_mount_detail");
const imports = WebAssembly.Module.imports(binary);
assert.equal(imports.some(i=>i.module==="gpu"&&i.name==="light_grid"),has("tiled_lights"));
assert.equal(imports.some(i=>i.module==="gpu"&&i.name==="geometry_feedback"),has("geometry_feedback"));
assert.equal(imports.some(i=>i.module==="gpu"&&i.name==="geometry_traversal"),has("geometry_traversal"));
assert.equal(imports.some(i=>i.module==="gpu"&&i.name==="geometry_residency"),has("geometry_residency"));
assert.equal(imports.some(i => i.module === "gpu" && i.name === "upload_rgba8"),
    rgbaUpload, "RGBA8 upload import");
assert.equal(imports.some(i => i.module === "gpu" && i.name === "max_texture_size"),
    has("reflection_maps") || has("surface_cache"), "Atlas size query");
assert.equal(imports.some(i => i.module === "gpu" && i.name === "card_boxes"),
    has("card_occluders"), "Moving card uniform");
assert.equal(imports.some(i => i.module === "gpu" && i.name === "card_guides"),
    has("card_guides"), "Emitter proposal uniform");
assert.equal(imports.some(i => i.module === "gpu" && i.name === "transport_links"),
    has("transport_links"), "Transport storage");
for (const name of ["tile_field", "tile_upload"])
    assert.equal(imports.some(i => i.module === "gpu" && i.name === name), has("texture_stream"), "Tile import " + name);

function checkMatch(server) {
    const {packet,owner}=server.join();
    const player=new api.MatchClient(server.api,packet);
    assert.equal(player.owner,owner);
    for(let i=0;i<30;i++){
        assert(server.receive(owner,player.predict(1,0)).accepted>0);
        server.step();
        if(server.snapshotDue)assert(player.reconcile(server.snapshot()));
    }
    assert(player.local().position[0]>1);
    assert.deepEqual(server.state(),player.state());
    server.dispose();
    player.dispose();
}

function checkNavigation(graph) {
    const a=graph.addNode([0,0,0]), b=graph.addNode([2,0,0]), c=graph.addNode([0,0,1]);
    const edge=graph.connect(a,b,1);
    graph.connect(a,c,2);
    graph.connect(c,b,2);
    const runner=graph.spawn(a,b);
    assert.deepEqual(graph.advance(runner,1).position,[1,0,0]);
    graph.setBlocked(edge,true);
    assert.deepEqual(graph.find(a,b),{cost:4,path:[a,c,b]});
    assert.deepEqual(graph.advance(runner,2).position,[0,0,1]);
    assert.deepEqual(graph.advance(runner,3),{position:[2,0,0],status:"arrived"});
    graph.dispose();
    assert.throws(()=>graph.find(a,b),/disposed/);
}

function checkPhysics(world) {
    const id = world.addSphere({ position: [0, 2, 0] });
    const start = world.snapshot();
    world.step(12);
    assert(world.body(id).position[1] < 2, "Stationary falling body");
    world.restore(start);
    assert.deepEqual(world.snapshot(), start);
    world.dispose();
}

if (!has("renderer")) {
    assert.deepEqual(WebAssembly.Module.imports(binary), []);
    assert(has("audio") || has("jobs") || has("physics_api") || has("navigation") || has("multiplayer"));
    assert.deepEqual(api.modules, ["audio", "constraints", "jobs", "multiplayer", "navigation", "physics", "physics_api", "scene"].filter(has));
    assert(!exported.has("init") && !exported.has("frame"));
    assert.equal(report.host_js_bytes, report.sdk_host_js_bytes);
    assert(!wasm.includes("void main(") && !sdk.includes("WebDevice") && !sdk.includes("AudioContext"),
        "Device code in a headless SDK");
    assert.deepEqual(payload.textures, {});
    if (has("multiplayer")) checkMatch(await api.MatchServer.create());
    if (has("navigation")) checkNavigation(await api.Navigation.create());
    if (has("physics_api")) checkPhysics(await api.PhysicsWorld.create());
    if (has("audio")) {
        const mixer = await api.Mixer.create();
        mixer.playAt("beacon", [4, 0, -1]);
        const block = mixer.render(2048);
        assert.equal(block.length, 4096);
        assert(block.every(x => Number.isFinite(x) && Math.abs(x) <= 1));
        assert(block.some(x => Math.abs(x) > 0.001), "Silent mixer");
        if (has("physics_api")) checkPhysics(new api.PhysicsWorld(mixer.api));
        mixer.dispose();
        assert.throws(() => mixer.render(128), /disposed/);
    }
    console.log("0 / 0");
} else {
    await checkRenderer();
}

function checkPlayer() {
    const html = readFileSync(stem + ".html", "utf8");
    const script = id => {
        const tag = new RegExp('<script id="' + id + '"[^>]*>([\\s\\S]*?)</script>').exec(html);
        assert(tag, "Missing script " + id);
        return tag[1];
    };
    const runtime = script("runtime");
    const project = JSON.parse(script("project"));
    const shared = Buffer.from(host).subarray(0, report.host_js_bytes).toString();
    assert.equal(Buffer.byteLength(html), report.html_bytes);
    assert.equal(Buffer.byteLength(shared), report.host_js_bytes);
    if (!has("physics_api") && !has("navigation") && !has("multiplayer")) assert.equal(report.sdk_host_js_bytes, report.host_js_bytes);
    assert(payload.wasm === script("wasm") && JSON.stringify(payload.textures) === script("assets"),
        "SDK/player payload mismatch");
    assert(runtime.replaceAll("\r\n", "\n").includes(shared), "SDK/player host mismatch");
    assert(!/(?:\/\/|<!--) @(?:if|else|end)\b/.test(html), "Unprocessed host directive");
    assert.equal(html.includes('id="sound"'), has("audio"));
    assert.equal(html.includes('id="play"'), has("gameplay"));
    assert.equal(project === null, report.catalog);
    new Script(runtime, { filename: stem + ".html" }); // Parse without running the DOM code.

    const assets = JSON.parse(script("assets"));
    const names = [];
    if (has("textures")) for (let i = 0; i < 7; i++) names.push("a" + i, "n" + i);
    if (has("skies")) names.push("sky0", "sky1");
    assert.deepEqual(Object.keys(assets).sort(), names.sort());
    assert.equal(names.length, report.webp_layers);
    assert.equal(names.reduce((n, k) => n + Buffer.byteLength(assets[k], "base64"), 0), report.webp_bytes);
    const attachments = project?.geometry ?? [];
    assert.equal(attachments.length, report.geometry?.length ?? 0);
    for (const [i, item] of attachments.entries()) {
        const record = report.geometry[i];
        assert.equal(item.slot, record.slot);
        assert.equal(record.filename, "mesh-" + record.sha256.slice(0, 20) + ".scmesh");
        if (report.external) assert.deepEqual(item, { slot: record.slot, url: record.filename });
        else {
            assert(!item.url && item.data, "Expected embedded SCMESH payload");
            const bytes = Buffer.from(item.data, "base64");
            assert.equal(bytes.length, record.bytes);
            assert.equal(createHash("sha256").update(bytes).digest("hex"), record.sha256);
        }
    }
    assert.equal(Boolean(project?.texture), Boolean(report.texture), "SCTILE attachment");
    if (report.texture) {
        const { filename, sha256, bytes } = report.texture;
        assert(has("texture_stream"));
        assert.equal(filename, "texture-" + sha256.slice(0, 20) + ".sctex");
        assert.deepEqual(payload.project.texture, project.texture, "SDK/player SCTILE mismatch");
        if (report.external) assert.deepEqual(project.texture, { url: filename });
        else {
            const data = Buffer.from(project.texture.data, "base64");
            assert.equal(data.length, bytes);
            assert.equal(createHash("sha256").update(data).digest("hex"), sha256);
        }
    }
    return { project, layers: names.length };
}

// The generated fixture is one visible 24x24 grid. Force the two children
// to arrive in separate frames and verify their parent still covers both.
async function checkPages(engine, frame) {
    const [asset] = report.geometry;
    const read = () => {
        const s = engine.geometryStats();
        assert.equal(s.lastError, null);
        assert.equal(s.faults, 0);
        assert(s.gpuBytes <= s.budget.bytes && s.resident <= s.budget.pages, "Geometry budget exceeded");
        return s;
    };
    async function settle() {
        const timeout = performance.now() + 5000;
        while (read().pending > 0) {
            assert(performance.now() < timeout, "Timed out waiting for geometry pages");
            await new Promise(resolve => setTimeout(resolve, 1));
        }
    }
    const rootBytes = read().gpuBytes;
    assert.throws(() => engine.setGeometryMode(1), TypeError);
    assert.throws(() => engine.setGeometryBudget({ bytes: rootBytes - 1 }), RangeError);
    await assert.rejects(engine.mountGeometry(asset.slot, new Uint8Array(64)), /directory header/);
    engine.setGeometryBudget({ pages: 1, errorPx: 0 });
    frame();
    const root = read();
    assert(root.triangles > 0 && root.triangles < asset.triangles, "Coarse page not visible");
    assert.equal(root.sourceTriangles, asset.triangles);
    assert.equal(root.pending, 0);
    assert.equal(root.reads, 3);

    engine.setGeometryBudget({ pages: 3, uploads: 1 });
    for (let i = 0; i < 2; i++) {
        frame();
        const s = read();
        assert.equal(s.pending, 1);
        assert.equal(s.fallbacks, 1);
        assert.equal(s.triangles, root.triangles, "Partial child set replaced its parent");
        await settle();
        assert.equal(read().resident, 2 + i);
    }
    frame();
    assert.equal(read().pages, 2, "Both child pages must replace the parent together");
    engine.setGeometryBudget({ pages: asset.pages, uploads: 16 });
    for (let i = 0; i < 16; i++) {
        frame();
        const s = read();
        assert(s.triangles >= root.triangles && s.triangles <= asset.triangles, "Missing or doubled coverage");
        if (!s.pending) break;
        await settle();
    }
    const full = read();
    assert.equal(full.resident, asset.pages);
    assert.equal(full.triangles, asset.triangles);
    assert.equal(full.errorPx, 0);
    assert.equal(full.received, asset.bytes, "Each byte should have been fetched once");
    assert.equal(full.totalRead, full.received, "Rust and host byte counts");
    assert(full.reads < asset.pages, "Consecutive pages were not batched");

    // Identical instances share every resident mesh and one draw per page.
    const copy = engine.actors[0].slice();
    copy[0]++;
    engine.addActor(copy);
    engine.updateActors();
    engine.setGeometryBudget({ pages: asset.pages * 2 });
    frame();
    const shared = read();
    assert.equal(shared.instances, 2);
    assert.equal(shared.calls, full.calls);
    assert.equal(shared.triangles, full.triangles * 2);
    assert.equal(shared.received, full.received);
    engine.actors.pop();
    engine.updateActors();

    engine.setGeometryBudget({ bytes: rootBytes });
    frame();
    const limited = read();
    assert.equal(limited.triangles, root.triangles);
    assert.equal(limited.resident, 1);
    assert.equal(limited.totalEvictions, asset.pages - 1);
    assert.equal(limited.pending, 0, "Ineligible children should not be requested");
    engine.setGeometryMode(false);
    frame();
    assert.equal(read().instances, 0);
    engine.setGeometryMode(true, true, true);
    frame();
    assert.equal(read().triangles, root.triangles);
}

// Shared GLSL libraries declare samplers in passes that do not call their
// helpers. Count only the references reachable from either shader's main().
// Keep both bodies of overloads and conditional variants in the estimate.
function sampledTextures(source) {
    const text = source.replace(/\/\/[^\n]*|\/\*[\s\S]*?\*\//g, "");
    const bodies = new Map();
    const definitions = /^\s*\w+\s+(\w+)\s*\([^;{}]*\)\s*\{/gm;
    for (const match of text.matchAll(definitions)) {
        const start = match.index + match[0].length;
        let end = start, depth = 1;
        while (depth && end < text.length) {
            if (text[end] === "{") depth++;
            if (text[end] === "}") depth--;
            end++;
        }
        assert(!depth, "Unbalanced shader function " + match[1]);
        bodies.set(match[1], (bodies.get(match[1]) ?? "") + text.slice(start, end));
    }
    assert(bodies.has("main"), "Missing shader entry point");
    const textures = new Set(), calls = new Set(["main"]);
    for (const name of calls) {
        const body = bodies.get(name);
        for (const [, call] of body.matchAll(/\b(\w+)\s*\(/g)) if (bodies.has(call)) calls.add(call);
        for (const sampler of body.match(/\bt\d+\b/g) ?? []) textures.add(sampler);
    }
    return textures;
}

async function checkRenderer() {
    const { project, layers } = checkPlayer();
    // Keep the production WebDevice and its GPU imports. Replace only
    // the browser's image decoder, drawing surface and driver. No pixels or
    // GLSL compilation are simulated. Record the programs actually submitted.
    const submissions = [];
    let framebuffer = null, bound2D = null, boundArray = null, activeUnit = 0;
    let readFramebuffer = null, renderbuffer = null, glassCopies = 0, glassClears = 0;
    let depthWritable = false, depthTest = false, blending = false;
    let viewport, scissor, scissorEnabled = false;
    const tileClears = [];
    let triangles = 0;
    let array;
    const buffers = {};
    const live = new Set();
    const allocate = () => {
        const handle = {};
        live.add(handle);
        return handle;
    };
    const release = handle => assert(live.delete(handle), "Invalid or duplicate GPU release");
    const noop = () => {};
    const gl = new Proxy({
        createProgram: () => Object.assign(allocate(), { source: "" }),
        createShader: allocate, createTexture: allocate, createFramebuffer: allocate,
        createRenderbuffer: allocate, deleteRenderbuffer: release,
        createBuffer: allocate, createVertexArray: allocate,
        deleteProgram: release, deleteShader: release, deleteTexture: texture => { if(texture !== null) release(texture); },
        deleteFramebuffer: release, deleteBuffer: release, deleteVertexArray: release,
        getExtension: () => null,
        getParameter: name => name === gl.MAX_TEXTURE_SIZE ? 8192 : name === gl.MAX_ARRAY_TEXTURE_LAYERS ? 256 : null,
        getError: () => gl.NO_ERROR,
        getProgramParameter: () => true,
        checkFramebufferStatus: () => gl.FRAMEBUFFER_COMPLETE,
        shaderSource(shader, source) {
            assert(/\bvoid\s+main\s*\(/.test(source), "Missing shader main()");
            assert(!source.includes("// @"), "Unprocessed shader directive");
            shader.source = source;
        },
        attachShader(program, shader) { program.source += shader.source; },
        getUniformLocation(program, name) {
            if (/^t\d+$/.test(name)) {
                program.textures ??= sampledTextures(program.source);
                return program.textures.has(name) ? name : null;
            }
            return new RegExp("\\b" + name + "\\b").test(program.source) ? name : null;
        },
        useProgram(program) { submissions.push([program, framebuffer, viewport, []]); },
        uniform4f(name, ...values) {
            if (name === "uPass") submissions.at(-1)[4] = values;
        },
        viewport(...rect) { viewport = rect; },
        enable(cap) {
            if (cap === gl.SCISSOR_TEST) scissorEnabled = true;
            if (cap === gl.DEPTH_TEST) depthTest = true;
            if (cap === gl.BLEND) blending = true;
        },
        disable(cap) {
            if (cap === gl.SCISSOR_TEST) scissorEnabled = false;
            if (cap === gl.DEPTH_TEST) depthTest = false;
            if (cap === gl.BLEND) blending = false;
        },
        depthMask(value) { depthWritable = value; },
        scissor(...rect) { scissor = rect; },
        DEPTH_BUFFER_BIT: 256, COLOR_BUFFER_BIT: 16384,
        clear(mask) {
            if (framebuffer?.glassDepth) {
                assert.equal(mask, gl.DEPTH_BUFFER_BIT, "Glass must keep the original HDR colour");
                assert.equal(glassCopies, 1, "Only the first glass layer may clear depth");
                assert(depthWritable && !scissorEnabled);
                glassClears++;
            }
            if (!scissorEnabled) return;
            if (mask===(gl.COLOR_BUFFER_BIT|gl.DEPTH_BUFFER_BIT)) {
                assert(has("probes") && framebuffer === engine.device.targets[31].fbo, "Unexpected partial colour clear");
                assert.deepEqual(scissor,viewport,"Probe clear rectangles");
                return;
            }
            assert.equal(mask, gl.DEPTH_BUFFER_BIT, "Atlas clears must touch only depth");
            assert.deepEqual(scissor, viewport, "Shadow atlas viewport/scissor mismatch");
            tileClears.push([framebuffer, scissor]);
        },
        bindFramebuffer(type, handle) {
            if (type !== gl.READ_FRAMEBUFFER) framebuffer = handle;
            if (type !== gl.DRAW_FRAMEBUFFER) readFramebuffer = handle;
        },
        bindRenderbuffer(type, handle) {
            assert.equal(type, gl.RENDERBUFFER);
            renderbuffer = handle;
        },
        renderbufferStorage(type, format, width, height) {
            assert.equal(type, gl.RENDERBUFFER);
            assert(live.has(renderbuffer));
            renderbuffer.storage = [format, width, height];
        },
        framebufferRenderbuffer(type, attachment, kind, depth) {
            assert.deepEqual([type, attachment, kind], [gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.RENDERBUFFER]);
            assert(has("transmission") && framebuffer === targets[19].fbo);
            framebuffer.glassDepth = depth;
        },
        blitFramebuffer(...args) {
            const {width, height, fbo} = targets[19];
            assert.equal(readFramebuffer, fbo);
            assert.equal(framebuffer, targets[45].fbo);
            assert.notEqual(framebuffer, fbo);
            assert(!scissorEnabled && live.has(fbo.glassDepth));
            assert.deepEqual(fbo.glassDepth.storage, [gl.DEPTH_COMPONENT24, width, height]);
            assert.deepEqual(args, [0,0,width,height,0,0,width,height,gl.COLOR_BUFFER_BIT,gl.NEAREST]);
            assert.equal(submissions.at(-1)[0], programs[glassCopies ? 15 : 6].handle, "Glass copy order");
            glassCopies++;
        },
        TEXTURE0: 0x84c0,
        activeTexture(unit) { activeUnit = unit - gl.TEXTURE0; },
        bindTexture(type, texture) {
            if (submissions.length) submissions.at(-1)[3][activeUnit] = texture;
            assert(live.has(texture), "Missing texture binding");
            if (type === gl.TEXTURE_2D) bound2D = texture;
            if (type === gl.TEXTURE_2D_ARRAY) boundArray = texture;
        },
        texStorage2D(type, levels, format, width, height) {
            assert.equal(type, gl.TEXTURE_2D);
            assert(width > 0 && height > 0);
            bound2D.storage = [levels, format, width, height];
        },
        texParameteri(type, name, value) {
            if (type === gl.TEXTURE_2D) bound2D[name] = value;
        },
        texSubImage2D(type, level, x, y, width, height, format, kind, pixels) {
            assert(rgbaUpload, "Unexpected 2D texture upload");
            assert.deepEqual([type, level, x, y, format, kind], [gl.TEXTURE_2D, 0, 0, 0, gl.RGBA, gl.UNSIGNED_BYTE]);
            assert.deepEqual(bound2D.storage, [1, gl.RGBA8, width, height]);
            assert(pixels instanceof Uint8Array && pixels.byteLength === 4 * width * height, "Invalid RGBA8 upload");
            bound2D.uploadedBytes = pixels.byteLength;
            bound2D.uploadCount = (bound2D.uploadCount ?? 0) + 1;
        },
        texStorage3D(type, levels, format, width, height, layers) {
            assert.equal(type, gl.TEXTURE_2D_ARRAY);
            assert(width > 0 && height > 0 && layers > 0);
            boundArray.storage = [levels, format, width, height, layers];
        },
        texSubImage3D(type, level, x, y, z, width, height, depth, format, kind, pixels) {
            assert.deepEqual([type, level, depth, format, kind],
                [gl.TEXTURE_2D_ARRAY, 0, 1, gl.RGBA, gl.UNSIGNED_BYTE]);
            assert(x >= 0 && y >= 0 && x + width <= boundArray.storage[2] && y + height <= boundArray.storage[3]);
            assert(z >= 0 && z < boundArray.storage[4], "Tile outside its texture array");
            if (pixels instanceof Uint8Array)
                assert.equal(pixels.byteLength, 4 * width * height, "Wrong texture layer byte count");
            boundArray.uploadCount = (boundArray.uploadCount ?? 0) + 1;
            if (x === 0 && y === 0 && z === 0) boundArray.rootUploaded = true;
        },
        bindVertexArray(handle) { array = handle; },
        bindBuffer(type, handle) {
            assert(live.has(handle), "Missing GPU buffer");
            buffers[type] = handle;
            if (type === gl.ELEMENT_ARRAY_BUFFER) array.index = handle;
        },
        bufferData(type, data) {
            buffers[type].size = typeof data === "number" ? data : data.byteLength;
        },
        bufferSubData(type, offset, data) {
            const buffer = buffers[type];
            buffer.written = offset + data.byteLength;
            assert(buffer.written <= buffer.size, "Upload exceeds GPU allocation");
            if (type === gl.UNIFORM_BUFFER) {
                assert(buffer.written <= 16384 && buffer.written % 16 === 0, "WebGL 2 uniform block size");
                if (has("canopy") || has("aerial") || has("stellar"))
                    buffer.values = new Float32Array(data.slice().buffer);
            }
        },
        vertexAttribPointer(loc, size, type, norm, stride, offset) {
            if (loc === 4) {
                array.instances = buffers[gl.ARRAY_BUFFER];
                array.first = offset;
                array.stride = stride;
            }
        },
        drawElementsInstanced(mode, count, type, offset, instances) {
            if (framebuffer?.glassDepth) {
                assert(depthWritable && depthTest && !blending, "Incorrect glass depth or blending");
                assert.equal(glassClears, 1);
            }
            assert(live.has(array) && live.has(array.index) && live.has(array.instances), "Missing draw buffers");
            assert(offset + count * 4 <= array.index.size, "Draw exceeds index buffer");
            assert(array.first + instances * array.stride <= array.instances.written, "Draw exceeds instance data");
            assert(count % 3 === 0 && instances > 0, "Invalid indexed draw");
            triangles += count / 3 * instances;
        },
    }, {
        get(obj, name) {
            if (name in obj) return obj[name];
            return /^[A-Z0-9_]+$/.test(name) ? name : noop;
        },
    });
    globalThis.devicePixelRatio = 1;
    let decoded = 0;
    globalThis.createImageBitmap = async blob => {
        const bytes = Buffer.from(await blob.arrayBuffer());
        assert.equal(bytes.toString("ascii", 8, 12), "WEBP");
        decoded++;
        return { width: 512, height: 512, close: noop };
    };
    const canvas = { clientWidth: 640, clientHeight: 360, getContext: type => type === "webgl2" ? gl : null };
    const engine = await api.createEngine(canvas);
    if (has("surfaces")) {
        await engine.mountSurfaces({version:1, layers:[], materials:[[1,1,1,-1,.2,0,0,0,0,0,0,0]]},
            () => assert.fail("Solid test material requested an image"));
    }
    const wgsl=has("webgpu")&&!report.webgpu_unsupported.length;
    assert.equal(sdk.includes("class WebGpuDevice"), wgsl, "Unexpected WebGPU host");
    assert.equal(sdk.includes("@vertex fn mesh"), wgsl, "Unexpected shader");
    assert.equal(sdk.includes("class WebGpuTimers"), wgsl && has("profiling"));
    for (const [module, marker] of Object.entries({
        gpu_geometry:"class GpuGeometryJobs", taa:"@fragment fn temporal", upscale:"g.motion[",
        geometry_feedback:"fn requestPages(",
        geometry_traversal:"fn traversePages(",
        visibility_buffer:"class VisibilityBuffer", visibility_batching:"class VisibilityBatching",
        tiled_lights:"fn tiledCutoff(",
        local_shadows:"fn localVisibility(",
        rect_lights:"fn panelLight(", reflection_maps:"fn captureReflection(",
        probes:"@vertex fn probeVertex(",
        radiosity:"@fragment fn cardBounce(",
        transport_links:"@fragment fn recordLinks(",
        exposure:"fn adapt(@builtin(local_invocation_index)", cinematic:"fn shutter(s: Screen,",
        stellar:"fn stellarSky(", satellite:"fn moonSurface(", surfaces:"class GpuSurfaces", landscapes:"fn skyIrradiance(",
        volumetrics:"@fragment fn scatter(", aerial:"fn marchAir(", water:"fn lakeColor(", ocean:"fn seaHit(", swell:"fn swellHit(",
        transmission:"@fragment fn glass(", finishes:"fn finishSurface(", coatings:"fn coatSurface(",
        contact_shadows:"fn contactVisibility(", horizon_ao:"@fragment fn horizonAO(",
        particles:"@vertex fn particleVertex(", weather:"fn weatherSky(", storm_sky:"fn stormFlash(",
        flora:"fn shadePlant(", worlds:"fn polarSky(",
        hierarchical_reflections:"fn walkReflection(",
        shadow_feedback:"fn shadowReceivers(",
        shadow_pages:"@vertex fn pageDepth", texture_stream:"fn streamedColor(", indirect:"@fragment fn indirect",
    })) assert.equal(sdk.includes(marker), wgsl && has(module), "WebGPU module " + module);
    if(has("transport_links")){
        assert.throws(()=>engine.setTransportLinks(1),TypeError);
        assert.throws(()=>engine.setTransportLinks(true,{maxBytes:0}),RangeError);
        assert.throws(()=>engine.setTransportLinks(true,{maxLookups:41943041}),RangeError);
        assert.equal(engine.setTransportLinks(true),false);
        const t=engine.lightingStats().transportLinks;
        assert(!t.supported&&!t.enabled&&!t.allocatedBytes);
    }
    assert.equal(sdk.includes("class RenderGraph"), wgsl && has("render_graph"));
    if(has("render_graph")){
        assert.throws(()=>engine.setRenderGraph(1),TypeError);
        assert.throws(()=>engine.setRenderGraph(true,[0]),RangeError);
        engine.setRenderGraph(true,[11]);
        assert.throws(()=>engine.setRenderGraphBatching(1),TypeError);
        engine.setRenderGraphBatching(true);
        assert.equal(engine.renderGraphStats().supported,false);
    }
    assert.equal(sdk.includes("class ReflectionDepth"), wgsl && has("hierarchical_reflections"));
    assert.equal(sdk.includes("fn reflectionFine("), wgsl && has("hierarchical_reflections"));
    if(has("hierarchical_reflections")){
        assert.throws(()=>engine.setHierarchicalReflections(1),TypeError);
        engine.setHierarchicalReflections(true);
        assert.equal(engine.hierarchicalReflectionStats().allocatedBytes,0);
    }
    assert.equal(sdk.includes("class ShadowFeedback"), wgsl && has("shadow_feedback"));
    assert.equal(sdk.includes("@fragment fn visibilityMaterial"), wgsl && has("visibility_buffer"));
    assert.equal(sdk.includes("fn packVisibility("), wgsl && has("visibility_batching"));
    assert.equal(sdk.includes("fn emitVisibility("), wgsl && has("visibility_batching"));
    if(has("visibility_batching")){
        assert.throws(()=>engine.setVisibilityBatching(1),TypeError);
        engine.setVisibilityBatching(true);
        assert.equal(engine.visibilityBufferStats().batching.active,false);
        assert.equal(engine.visibilityBufferStats().batching.workspaceBytes,0);
    }
    assert.equal(sdk.includes("class GeometryFeedback"), wgsl && has("geometry_feedback"));
    assert.equal(sdk.includes("class GeometryTraversal"), wgsl && has("geometry_traversal"));
    if(has("geometry_residency")){
        assert.throws(()=>engine.setGeometryResidency(1),TypeError);
        engine.setGeometryResidency(true);
        assert.equal(engine.gpuGeometryStats().enabled,false);
    }
    if(has("geometry_traversal")){
        assert.throws(()=>engine.setGeometryTraversal("yes"),TypeError);
        engine.setGeometryTraversal(true);
        assert.equal(engine.gpuGeometryStats().enabled,false);
    }
    if(has("geometry_feedback")){
        assert.throws(()=>engine.setGeometryFeedback(1),TypeError);
        engine.setGeometryFeedback(true);
        assert.equal(engine.gpuGeometryStats().enabled,false);
    }
    const microRaster=wgsl && has("microtriangles") && !has("surfaces") && !has("flora");
    assert.equal(sdk.includes("class MicroTriangles"), microRaster);
    assert.equal(sdk.includes("fn rasterMicroTriangles("), microRaster);
    if(has("microtriangles")){
        assert.throws(()=>engine.setMicroTriangles(1), TypeError);
        engine.setMicroTriangles(true);
        assert.equal(engine.microTriangleStats().workspaceBytes, 0);
        assert.equal(await engine.readMicroTriangles(), null);
    }
    assert.equal(sdk.includes("fn chooseProbe("), wgsl && has("adaptive_probes"));
    assert.equal(sdk.includes("fn pairedCard("), wgsl && has("layered_cards"));
    for (const stage of ["cardLight","screenProbe","probeFilter","cardView","worldGloss"]) {
        const present=wgsl && has("surface_cache") && (stage!=="worldGloss" || has("reflections"));
        assert.equal(sdk.includes("@fragment fn "+stage+"("), present, "WebGPU surface stage "+stage);
    }
    if(has("visibility_buffer")){
        assert.throws(()=>engine.setVisibilityBuffer(1), TypeError);
        engine.setVisibilityBuffer(true);
        assert.equal(engine.visibilityBufferStats().active, false);
        assert.equal(engine.visibilityBufferStats().workspaceBytes, 0);
    }
    if(has("webgpu")){
        assert.equal(engine.backend,"webgl2","Node host must use WebGL fallback");
        assert(engine.fallbackReason,"Missing diagnostic");
        await assert.rejects(api.createEngine(canvas,0,{backend:"unknown"}), /Choose auto/);
        await assert.rejects(api.createEngine(canvas,0,{backend:"webgpu"}), /WebGL 2 required|WebGPU/);
    }
    if (has("texture_stream")) {
        const startup = engine.textureStats();
        assert.equal(startup.mounted, Boolean(report.texture));
        assert.equal(startup.resident, Number(Boolean(report.texture)));
        assert.equal(startup.received, report.texture?.initial_bytes ?? 0);
        assert.equal(startup.totalRead, startup.received);
        assert.equal(startup.reads, report.texture ? 2 : 0, "SCTILE header, then directory and root");
        assert.equal(startup.pending, 0);
        if (report.texture) {
            assert.equal(startup.pages, report.texture.pages);
            assert.equal(startup.bytes, report.texture.page_bytes);
            assert.throws(() => engine.setTextureBudget({ slots: 0 }), RangeError);
            await assert.rejects(engine.mountTexture(new Uint8Array(64)), /SCTILE header/);
            assert.equal(engine.textureStats().generation, startup.generation, "Lost active texture on rejection");
        }
    }
    if (project?.data) {
        assert.deepEqual(payload.project, project);
        assert(engine.actors.length, "Empty scene after direct asset startup");
    }
    if (has("virtual_geometry")) {
        const startup = engine.geometryStats();
        const count = project?.geometry?.length ?? 0;
        assert.equal(startup.models, count);
        assert.equal(startup.resident, count);
        assert.equal(startup.reads, 3 * count, "Startup should read header, directory and root");
        assert.equal(startup.received, (report.geometry ?? []).reduce((n, r) => n + r.initial_bytes, 0));
        assert.equal(startup.pending, 0);
    }
    assert.equal(decoded, layers);
    assert.deepEqual(engine.modules, report.modules, "Wasm module graph");
    if(has("local_shadows")){
        for(const n of [-1,0.25,17,NaN])assert.throws(()=>engine.setLocalShadowBudget(n),RangeError);
        engine.setLocalShadowBudget(7);
        engine.draw(0);
        const s=engine.localShadowStats();
        assert.equal(s.budget,7);
        assert.equal(s.resident,s.points*6+s.spots+s.panels);
        assert(s.refreshed<=s.resident&&s.resident<=s.budget);
        engine.setLocalShadowBudget(16);
    }
    if(has("tiled_lights")){
        assert.equal(engine.setTiledLights(),false);
        assert.equal(engine.tiledLightStats().supported,false);
        assert.throws(()=>engine.setTiledLights(1),TypeError);
        assert.throws(()=>engine.setLightProfile(0,{}),RangeError);
        assert.throws(()=>engine.setLightProfile(1,{falloff:0}),RangeError);
        assert.throws(()=>engine.setLightProfile(1,{candela:[1]}),RangeError);
        assert.throws(()=>engine.setLightProfile(1,{candela:[0,0]}),RangeError);
        engine.setLightProfile(2,{falloff:4,candela:new Float32Array([18,0])},7);
        engine.setLightProfile(2,null,7);
    }
    assert.equal(engine.taa, has("taa"));
    if (has("multiplayer")) checkMatch(new api.MatchServer(engine.api));
    if (has("navigation")) checkNavigation(new api.Navigation(engine.api));
    if (has("physics_api")) checkPhysics(new api.PhysicsWorld(engine.api));
    for (const [name, module] of Object.entries({
        setHorizonAO: "horizon_ao",
        setOcclusion: "occlusion", occlusionStats: "occlusion",
        startProfile: "profiling", stopProfile: "profiling", profileReport: "profiling",
        setGpuGeometry: "gpu_geometry", gpuGeometryStats: "gpu_geometry", readGpuGeometry: "gpu_geometry",
        setGeometryFeedback: "geometry_feedback",
        setGeometryTraversal: "geometry_traversal",
        setGeometryResidency: "geometry_residency",
        setRenderGraph: "render_graph", renderGraphStats: "render_graph", setRenderGraphBatching: "render_graph",
        setVisibilityBuffer: "visibility_buffer", visibilityBufferStats: "visibility_buffer",
        setVisibilityBatching: "visibility_batching",
        setMicroTriangles: "microtriangles", microTriangleStats: "microtriangles", readMicroTriangles: "microtriangles",
        jobStats: "jobs",
        mountPartition: "partition", partitionStats: "partition", setPartitionBudget: "partition",
        mountTexture: "texture_stream", textureStats: "texture_stream", setTextureBudget: "texture_stream",
        editCell: "partition", savePartition: "partition", restorePartition: "partition", findCell: "partition",
        saveCheckpoint: "checkpoint", loadCheckpoint: "checkpoint",
        play: "gameplay", setReducedMotion:"gameplay", loadLevel: "levels", importModel: "models", preset: "worlds",
        mountGeometry: "virtual_geometry", geometryStats: "virtual_geometry", setGeometryBudget: "virtual_geometry",
        setGeometryMode: "virtual_geometry", setRenderScale: "upscale", setSupersampling: "supersample", setRadiance: "radiance",
        setShadowPages: "shadow_pages", setShadowFeedback: "shadow_feedback", setWeather: "weather", weatherState: "weather", setLightning: "storm_sky",
        setProbe: "probes", probeStats: "probes", setContactShadows: "contact_shadows",
        setTiledLights:"tiled_lights", setLightProfile:"tiled_lights", tiledLightStats:"tiled_lights",
        setRectLights: "rect_lights", setReflectionMaps: "reflection_maps",
        setLocalShadowBudget: "local_shadows", localShadowStats: "local_shadows",
        setSurfaceCache: "surface_cache", configureSurfaceCache: "surface_cache",
        setAdaptiveProbes: "adaptive_probes",
        setSurfaceOccluders: "card_occluders",
        setRadiosity: "radiosity",
        setTransportLinks: "transport_links",
        setHierarchicalReflections: "hierarchical_reflections", hierarchicalReflectionStats: "hierarchical_reflections",
        setExposure: "exposure", setCanopy: "canopy", setAerial: "aerial",
        setStellar: "stellar", setSatellite: "satellite", setSwell: "swell", sampleSwell: "swell",
        createBoat: "buoyancy", setWake: "buoyancy",
    })) assert.equal(typeof engine[name] === "function", has(module), "SDK " + name);

    assert.equal(typeof engine.lightingStats === "function", advanced, "SDK lightingStats");
    assert.equal(typeof engine.mountDetailGeometry === "function", has("instancing") && has("virtual_geometry"),
        "SDK mountDetailGeometry");
    const { programs, targets } = engine.device;
    const ids = items => items.flatMap((item, id) => item ? [id] : []);
    const expected = groups => Object.entries(groups).flatMap(([name, values]) => has(name) ? values : [])
        .sort((a, b) => a - b);
    const programIds = expected({
        renderer: [3, 6, 9, 11], water: [1], shadows: [2], indirect: [4], volumetrics: [5],
        taa: [7], bloom: [8], terrain: [10], flora: [12], particles: [13], probes: [14],
        transmission: [15], exposure: [16, 17],
        surface_cache: [18, 19, 20, ...(has("reflections") ? [21] : []), 22],
        radiosity: [23], horizon_ao: [24],
    });
    const targetIds = expected({
        renderer: [6, 11, 19], shadows: [4, 5, 20], indirect: [10], volumetrics: [13],
        bloom: [14, 15, 16], taa: [17, 18], water: [21, 22], shadow_pages: [27], probes: [31],
        rect_lights: [43], exposure: [46, 47, 48],
        surface_cache: [54, 55, 56, 57, ...(has("reflections") ? [58] : [])],
        radiosity: [59,60], horizon_ao: [62],
    });
    const extraTextures = expected({ textures: [0, 1], skies: [2], flora: [3], renderer: [7, 8, 9],
        surface_cache: [49, 50, 51, 52, 53],
        surfaces: [33, 34, 35, 36, 37, 38, 39, ...(has("water") ? [40] : [])], landscapes: [41, 42],
        water: [23, 24, 25], radiance: [26], texture_stream: [28, 29], probes: [32], reflection_maps: [44] });
    const textureIds = [...targetIds, ...extraTextures].sort((a, b) => a - b);
    assert.deepEqual(ids(programs), programIds, "Compiled programs");
    const sources = programs.map(p => p.handle.source).join("\n");
    // A disabled effect must be absent even from the Wasm data segments.
    for (const [module, needle] of Object.entries({
        radiance: "sampler2D t26;", shadow_pages: "sampler2DShadow t27;", upscale: "vec4 uMotion[576];",
        texture_stream: "sampler2DArray t29;", cinematic: "vec3 shutter(",
        worlds: "vec3 polarSky(", textures: "Sample surfaceSample(", finishes: "void finishSurface(", skies: "sampler2DArray t2;",
        flora: "sampler2DArray t3;", terrain: "#define LAND_ONLY", shadows: "float compareShadow(",
        water: "vec3 waterNormal(", reflections: "vec4 traceReflection(", indirect: "vec4 filterIndirect(",
        volumetrics: "sampler2D t13;", bloom: "sampler2D t16;", taa: "sampler2D t19;", particles: "flat out vec4 vEnergy;",
        weather: "float pool=", storm_sky: "vec3 stormFlash(", probes: "sampler2D t31;", contact_shadows: "float contactVisibility(", coatings: "void coatSurface(", spotlights: "float coneGain(",
        rect_lights: "sampler2D t43;", reflection_maps: "sampler2D t44;",
        transmission: "sampler2D t45;", exposure: "sampler2D t46;",
        horizon_ao: "vec4 uHorizon;",
        adaptive_probes: "float chooseProbe(",
        surface_cache: "vec4 traceSurface(",
        radiosity: "vec4 uCardBounce;",
        layered_cards: "ivec2 pairedCard(",
        canopy: "vec4 uCanopy;", aerial: "vec4 uAerial, uAerialWind;",
        stellar: "vec4 uStar, uPlasma;", satellite: "vec4 uSatellite;", swell: "uvec4 uSwell;",
        buoyancy: "uvec4 uWake, uTrail;",
    })) {
        assert.equal(sources.includes(needle), has(module), "Submitted GLSL for " + module);
        assert.equal(wasm.includes(needle), has(module), "Embedded GLSL for " + module);
    }
    assert.equal(sources.includes("Sample terrain("), has("textures") && has("terrain"), "Nested terrain shader gate");

    for (const [slot, feature] of [[26, "radiance"], [27, "shadow_pages"], [31,"probes"],
            [43, "rect_lights"], [44, "reflection_maps"], [62,"horizon_ao"]])
        assert.equal(programs[3].samplers.includes(slot), has(feature), "Lighting texture slot " + slot);
    for (const slot of [28, 29])
        assert.equal(programs[11].samplers.includes(slot), has("texture_stream"), "Texture stream sampler " + slot);

    if (project?.data && !project.geometry && !project.partition && !project.texture) {
        const bytes = unpack(project.data);
        if (project.model) assert.equal(engine.importModel(bytes, 0, true), 100);
        else engine.loadLevel(bytes);
        assert(engine.actors.length, "Empty test asset");
    }
    if (!engine.actors.length) {
        engine.addActor(engine.createActor(0, [0, 1, 0]));
        engine.updateActors();
        engine.readScene();
        assert.equal(engine.actors.length, 1);
    }
    // Ensure optional passes have work, even in a blank stage.
    for (const key of [15, 17, 19, 38, 39]) engine.settings[key] = 1;
    if (has("shadow_pages")) engine.settings.splice(2, 3, 45, 50, 5);
    if(!has("water")){
        assert.throws(()=>engine.updateSettings(),/Invalid world settings/);
        engine.settings[38]=0;
    }
    engine.updateSettings();
    if(!has("scans"))assert.throws(()=>engine.createActor(5),/scans/);
    if(!has("flora"))assert.throws(()=>engine.createActor(8),/flora/);
    const used = new Set();
    // Keys are program IDs in src/render.rs. Target zero is the visible canvas.
    const outputs = {
        1: [22], 2: [4, 5, 20, 27, 43], 3: [11, 21], 4: [10], 5: [13], 6: [19], 7: [17, 18],
        8: [14, 15, 16], 9: [0], 10: [6], 11: [6], 12: [6], 13: [19], 14: [31],
        15: [19], 16: [46], 17: [47, 48],
        18: [54], 19: [55], 20: [56, 57], 21: [58], 22: [19], 23:[59,60], 24:[62],
    };
    let scale = has("upscale") ? 75 : 100;
    let metering = false, previousExposure = null, horizon = 0;
    function checkMeter() {
        const samples = submissions.filter(([p]) => p === programs[16].handle);
        const adapts = submissions.filter(([p]) => p === programs[17].handle);
        assert.equal(samples.length, Number(metering), "Exposure meter pass count");
        assert.equal(adapts.length, Number(metering), "Exposure adaptation pass count");
        if (!metering) {
            previousExposure = null;
            return;
        }
        const measure = samples[0], adapt = adapts[0], present = submissions.at(-1);
        assert(submissions.indexOf(measure) < submissions.indexOf(adapt));
        const output = targets.findIndex(t => t?.fbo === adapt[1]);
        assert([47, 48].includes(output) && output !== previousExposure, "Exposure history not alternating");
        assert.equal(adapt[4][0], 95 - output, "History must read the opposite side");
        assert.equal(present[4][1], output, "Presentation read stale exposure");
        const current = present[4][0];
        assert((has("taa") ? [17, 18] : [19]).includes(current));
        assert.equal(measure[4][0], current, "Meter and presentation must use the same frame");
        for (const [id, pass] of [[16,measure], [17,adapt], [9,present]]) {
            const unit = programs[id].samplers.indexOf(30);
            assert(unit >= 0);
            assert.equal(pass[3][unit], engine.device.textures[pass[4][0]], "Incorrect dynamic input for pass " + id);
        }
        previousExposure = output;
    }
    function frame() {
        const surface = [canvas.width, canvas.height];
        const display = surface.map(n => 2 * Math.ceil(n / 2));
        const internal = display.map(n => Math.max(16, 2 * Math.round(n * scale / 200)));
        submissions.length = tileClears.length = 0;
        triangles = glassClears = glassCopies = 0;
        engine.draw(1 / 60);
        if (has("exposure")) checkMeter();
        if (has("transmission")) {
            const groups = submissions.filter(([p]) => p === programs[15].handle).length;
            assert.equal(glassCopies, groups, "Each glass group needs its own HDR copy");
            assert.equal(glassClears, Number(groups > 0), "Glass depth must clear once per frame");
            if (groups && !targetIds.includes(45)) {
                targetIds.push(45);
                textureIds.push(45);
                targetIds.sort((a,b) => a-b);
                textureIds.sort((a,b) => a-b);
            }
        }
        assert(engine.stats.every(Number.isFinite), "Non-finite telemetry");
        assert(triangles > 0 && engine.stats[1] >= Math.fround(triangles), "Empty frame or inconsistent triangle count");
        assert.deepEqual(Array.from(engine.stats.slice(6, 8)), internal, "Internal render resolution");
        assert.deepEqual(ids(targets), targetIds, "Render targets");
        assert.deepEqual(ids(engine.device.textures), textureIds, "Texture slots");
        for (const id of targetIds) {
            const { format, width, height } = targets[id];
            const shadow = [4, 5, 20, 27].includes(id);
            for (const slot of targets[id].slots) {
                assert.deepEqual(engine.device.textures[slot].storage.slice(2), [width, height], "Attachment " + slot);
            }
            if(id===31){
                assert.equal(format,5);
                const side=engine.probeStats().side;
                assert.deepEqual([width,height],[3*side,2*side]);
                continue;
            }
            if(id===43){
                assert.equal(format,6);
                const side=4*engine.lightingStats().panels.tileSize||1;
                assert.deepEqual([width,height],[side,side]);
                continue;
            }
            if(id===62){
                const active=horizon>0&&engine.quality>0&&engine.settings[17]>0;
                assert.equal(format,4);
                assert.deepEqual([width,height],active?internal.map(n=>n/horizon):[1,1]);
                assert.equal(submissions.some(([p])=>p===programs[24].handle),active);
                continue;
            }
            if (id >= 54 && id <= 58) {
                const field=engine.lightingStats().surfaceCache;
                let expected=[1,1];
                if (field.cards) {
                    if(id===54)expected=[1024,Math.ceil(field.cards/512)*2];
                    else if(id===58)expected=internal.map(n=>n/2);
                    else {
                        const p=engine.lightingStats().adaptiveProbes;
                        const extra=p?.active?Math.ceil(p.capacity/field.probeHeight):0;
                        expected=[field.probeWidth+(id===55?extra:2*extra),field.probeHeight];
                    }
                }
                assert.equal(format,id===54?4:1,"Surface cache attachment format");
                assert.deepEqual([width,height],expected,"Surface cache attachment "+id);
                continue;
            }
            if(id===59||id===60){
                const rows=engine.lightingStats().radiosity.rows;
                assert.equal(format,4,"Diffuse transfer format");
                assert.deepEqual([width,height],rows?[512,rows]:[1,1]);
                continue;
            }
            assert.equal(format, shadow ? 2 : [6, 22].includes(id) ? 3 : 1, "Target format " + id);
            if ([46,47,48].includes(id)) {
                assert.deepEqual([width,height], id === 46 ? [32,18] : [1,1], "Exposure target dimensions");
                continue;
            }
            if (shadow) assert(width === height && width > 0, "Invalid shadow map");
            else {
                const mirrorDiv = [4, 3, 2, 2][engine.quality];
                const div = [13, 14, 15, 16].includes(id) ? 4 : [21, 22].includes(id) ? mirrorDiv : id === 10 ? 2 : 1;
                // The bloom input is already resolved to the display grid.
                const post = [17, 18].includes(id) || (scale > 100 && [14, 15, 16].includes(id));
                const size = post ? display : internal;
                assert.deepEqual([width, height], size.map(n => Math.floor(n / div)), "Target dimensions " + id);
            }
        }
        assert(!scissorEnabled, "Leaked shadow scissor");
        const lit = advanced && engine.lightingStats();
        if (advanced) {
            assert.deepEqual([lit.width, lit.height, lit.outputWidth, lit.outputHeight, lit.scale],
                [...internal, ...display, scale], "Lighting telemetry");
        }
        if (has("radiance")) {
            const field = engine.device.textures[26];
            assert(field.uploadedBytes > 0, "No data bound on t26");
            if (lit.radiance.bytes) assert.equal(field.uploadedBytes, lit.radiance.bytes, "Radiance atlas size");
        }
        if (has("texture_stream")) {
            const table = engine.device.textures[28];
            const tiles = engine.device.textures[29];
            const s = engine.textureStats();
            assert(table.uploadedBytes > 0 && tiles.storage, "No page table or texture array");
            assert(s.resident <= s.budget.slots && s.pending + s.ready <= s.budget.pending, "Texture residency");
            assert(s.uploads <= s.budget.uploads && s.requested*69696 <= s.budget.transferBytes, "Texture rate");
            if (s.mounted) {
                assert(tiles.rootUploaded, "Pinned root tile was never uploaded");
                assert.equal(s.bytes, s.resident*s.image.pageBytes);
                const [, , width, height, layers] = tiles.storage;
                assert(width % 132 === 0 && height % 132 === 0 && width*height*layers >= 132*132*s.resident);
                assert.equal(table.uploadedBytes, 4*(s.image.width/128)*(s.image.height/128)*s.image.mips);
            }
        }
        const atlas = targets[27];
        const writes = atlas ? submissions.filter(([, fbo]) => fbo === atlas.fbo).length : 0;
        assert.equal(tileClears.length, writes, "Atlas tile with a full-target clear");
        assert.equal(writes, atlas ? lit.shadowPages.drawn : 0, "Atlas write count");
        const written = new Set();
        for (const [fbo, [x, y, w, h]] of tileClears) {
            assert.equal(fbo, atlas.fbo);
            assert.equal(w, atlas.width / 8);
            assert.equal(h, atlas.height / 8);
            assert(x >= 0 && y >= 0 && x + w <= atlas.width && y + h <= atlas.height);
            assert(x % w === 0 && y % h === 0, "Unaligned atlas update");
            written.add(x + y * atlas.width);
        }
        assert.equal(written.size, writes, "Shadow atlas tile written twice");
        for (const [program, fbo, viewport, bindings] of submissions) {
            const id = programs.findIndex(p => p?.handle === program);
            const out = fbo === null ? 0 : targets.findIndex(t => t?.fbo === fbo);
            assert(outputs[id]?.includes(out), "Invalid target " + out + " for pass " + id);
            const size = out ? [targets[out].width, targets[out].height] : surface;
            assert.deepEqual(viewport, [0, 0, ...size], "Initial viewport for pass " + id);
            const samplers = programs[id].samplers;
            assert.equal(bindings.length, samplers.length, "Input count for pass " + id);
            assert(samplers.length <= 16, "Sampler budget exceeded for pass " + id);
            for (const slot of targets[out]?.slots ?? [])
                assert(!bindings.includes(engine.device.textures[slot]), "Texture feedback on t" + slot + " in " + id);
            for (const slot of [26, 27, 28, 29, 31, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 58]) {
                const unit = samplers.indexOf(slot);
                if (unit >= 0) assert.equal(bindings[unit], engine.device.textures[slot], "Wrong sampler " + slot);
            }
            used.add(id);
        }
        assert(submissions.at(-1)?.[0] === programs[9].handle, "Frame did not reach the canvas");
    }
    if (exercisePages) await checkPages(engine, frame);
    if(has("storm_sky")){
        assert.throws(()=>engine.setLightning(false),TypeError);
        assert.throws(()=>engine.setLightning({azimuth:0,age:NaN}),RangeError);
        assert.throws(()=>engine.setLightning({azimuth:0,age:0,strength:-1}),RangeError);
        engine.setLightning({azimuth:-20,age:.05}); frame();
        engine.setLightning(null);
    }
    if(has("weather")){
        assert.throws(()=>engine.setWeather({rain:-.1}),RangeError);
        assert.throws(()=>engine.setWeather({wind:[0,Infinity]}),RangeError);
        assert.throws(()=>engine.setWeather({mist:.5},-1),RangeError);
        engine.setWeather({rain:0,wetness:1,mist:0,clouds:.25,wind:[-1,2]});
        frame();
        assert.equal(engine.weatherState().rain,0);
        engine.setWeather({rain:1},.05);
        frame();
        const rain=engine.weatherState().rain;
        assert(rain>0&&rain<1,"Weather transition did not advance");
        engine.setWeather(null);
    }
    if(has("horizon_ao")){
        assert.throws(()=>engine.setHorizonAO({radius:NaN}),RangeError);
        assert.throws(()=>engine.setHorizonAO({strength:2.01}),RangeError);
        assert.throws(()=>engine.setHorizonAO({thickness:.001}),RangeError);
        assert.throws(()=>engine.setHorizonAO({full:1}),RangeError);
        engine.setHorizonAO({}); horizon=2; frame();
        engine.setHorizonAO({full:true}); horizon=1; frame();
        engine.setHorizonAO(null); horizon=0; frame();
    }
    if(has("contact_shadows")){
        assert.throws(()=>engine.setContactShadows(1),TypeError);
        engine.setContactShadows(false); frame(); engine.setContactShadows(true);
    }
    if (has("surface_cache")) {
        const stats=()=>engine.lightingStats().surfaceCache;
        const quality=engine.quality, bounce=engine.settings[18];
        engine.quality=2;
        engine.settings[18]=1;
        engine.updateSettings();
        const bytes=new Uint8Array(64+4*(2048+512*13));
        bytes.set(new TextEncoder().encode("SCCARDS1"));
        new Uint32Array(bytes.buffer,8,4).set([1,1,1,1]);
        new Float32Array(bytes.buffer,24,4).set([0,0,0,.5]);
        bytes[64]=1;
        bytes[64+4*(2048+512)+3]=127;
        bytes[64+4*(2048+512+2048)+2]=255;
        assert.equal(stats().cards,0);
        assert.throws(()=>engine.configureSurfaceCache({specular:NaN}),RangeError);
        assert.throws(()=>engine.configureSurfaceCache({view:5}),RangeError);
        assert.throws(()=>engine.configureSurfaceCache({emission:Infinity}),RangeError);
        assert.throws(()=>engine.setSurfaceCache(bytes.buffer),TypeError);
        engine.setSurfaceCache(bytes);
        const grid=engine.device.textures[49];
        assert.equal(grid.uploadedBytes,8192);
        assert.equal(stats().staticBytes,bytes.length-64);
        frame();
        assert.equal(stats().history,false);
        assert.equal(stats().updates,1);
        frame();
        assert.equal(stats().history,true);
        assert.equal(grid.uploadCount,1);
        if(has("adaptive_probes")){
            const adaptive=()=>engine.lightingStats().adaptiveProbes;
            assert.equal(adaptive().active,false);
            assert.throws(()=>engine.setAdaptiveProbes(1),TypeError);
            for(const max of [0,2.5,NaN,262145])assert.throws(()=>engine.setAdaptiveProbes(true,max),RangeError);
            engine.setAdaptiveProbes(true,23);
            frame();
            assert.equal(adaptive().capacity,23);
            assert.equal(adaptive().rayLimit,23*12);
            assert.equal(stats().history,false);
            frame();
            assert.equal(adaptive().rayLimit,23*6);
            assert.equal(stats().history,true);
            assert.equal(adaptive().extraBytes,40*stats().probeHeight*Math.ceil(23/stats().probeHeight));
            engine.setAdaptiveProbes(false);
            frame();
            assert.equal(adaptive().extraBytes,0);
            assert.equal(stats().updates,1);
        }
        if(has("radiosity")){
            const energy=()=>engine.lightingStats().radiosity;
            assert.equal(energy().bytes,0);
            assert.throws(()=>engine.setRadiosity(5),RangeError);
            assert.throws(()=>engine.setRadiosity(1,1),RangeError);
            assert.throws(()=>engine.setRadiosity(1.5),RangeError);
            engine.setRadiosity(2);
            frame();assert.equal(energy().visible,0);
            assert.equal(energy().bytes,4096);
            frame();assert.equal(energy().visible,1);
            frame();assert.equal(energy().visible,2);
            assert.equal(energy().passes,2);
            assert.equal(energy().written,0);
            assert.equal(stats().updates,1);
            engine.setRadiosity(0);
            frame();assert.equal(energy().bytes,0);
        }
        bytes[64]=2;
        assert.throws(()=>engine.setSurfaceCache(bytes),/SCCARDS1/);
        assert.equal(stats().cards,1);
        assert.equal(engine.device.textures[49],grid);
        engine.configureSurfaceCache({view:3});
        frame();
        assert.equal(stats().history,false);
        engine.setSurfaceCache(null);
        assert.equal(stats().cards,0);
        assert(!live.has(grid),"Previous surface data still resident");
        bytes[7]=50;
        bytes[20]=2;
        bytes[40]=1;
        bytes[64]=1;
        bytes[66]=128;
        if(has("layered_cards")){
            engine.setSurfaceCache(bytes);
            frame();
            assert.equal(stats().cards,2);
            bytes[67]=1;
            assert.throws(()=>engine.setSurfaceCache(bytes),/SCCARDS2/);
            assert.equal(stats().cards,2);
            engine.setSurfaceCache(null);
        }else{
            assert.throws(()=>engine.setSurfaceCache(bytes),/layered_cards/);
        }
        bytes[7]=51;
        assert.throws(()=>engine.setSurfaceCache(bytes),/Unsupported/);
        engine.quality=quality;
        engine.settings[18]=bounce;
        engine.updateSettings();
    }
    if (has("reflection_maps")) {
        const stats = () => engine.lightingStats().reflectionMaps;
        assert.deepEqual(stats(), { count:0, edge:0, gain:0, width:1, height:1, allocatedBytes:4 });
        const bytes = new Uint8Array(48 + 792 * 264 * 4);
        bytes.set([83, 67, 82, 69]);
        new Uint32Array(bytes.buffer, 4, 3).set([1, 1, 128]);
        new Float32Array(bytes.buffer, 16, 8).set([0, 3, 0, 12, 4, 3, 6, 0.4]);
        engine.setReflectionMaps(bytes);
        const atlas = engine.device.textures[44];
        assert.deepEqual(atlas.storage, [1, gl.RGBA8, 792, 264]);
        assert.equal(atlas[gl.TEXTURE_MIN_FILTER], gl.LINEAR);
        assert.equal(atlas[gl.TEXTURE_MAG_FILTER], gl.LINEAR);
        assert.equal(atlas.uploadedBytes, bytes.length - 48);
        frame();
        assert.equal(atlas.uploadCount, 1, "Static atlas re-uploaded on draw");
        engine.setReflectionMaps(bytes, 0.5);
        assert.throws(() => engine.setReflectionMaps(bytes.subarray(0, -4)), /SCRE/);
        assert.throws(() => engine.setReflectionMaps(bytes, NaN), RangeError);
        assert.throws(() => engine.setReflectionMaps(bytes.buffer), TypeError);
        assert.equal(engine.device.textures[44], atlas, "Reallocated a same-sized atlas");
        assert.equal(atlas.uploadCount, 2);
        assert.deepEqual(stats(), { count:1, edge:128, gain:0.5, width:792, height:264, allocatedBytes:792*264*4 });
        engine.setReflectionMaps(null);
        assert.equal(stats().allocatedBytes, 4);
        assert(!live.has(atlas), "Old reflection atlas still resident");
    }
    if(has("probes")){
        const a=engine.createActor(0,engine.camera.slice(0,3));
        a[2]|=8|32;
        engine.addActor(a); engine.updateActors();
        assert.throws(()=>engine.setProbe(1),TypeError);
        engine.setProbe(true);frame();
        assert.equal(engine.probeStats().faces,6,"Initial probe faces");
        frame();
        assert.equal(engine.probeStats().faces,0,"Probe cache reuse");
        engine.setProbe(false);frame();
        assert.equal(engine.probeStats().active,false);
        engine.setProbe(true);
    }
    frame();
    frame(); // temporal history and cached passes
    if (has("shadow_feedback")) {
        assert.throws(() => engine.setShadowFeedback(1), TypeError);
        engine.setShadowFeedback(true);
        assert.equal(engine.lightingStats().shadowFeedback.bytes, 0, "WebGL allocates no feedback buffers");
        engine.setShadowFeedback(false);
    }
    if (has("shadow_pages")) {
        const pages = engine.lightingStats().shadowPages;
        assert(pages.requested && pages.resident && pages.hits, "Shadow cache did not reuse pages");
        assert.throws(() => engine.setShadowPages(1), TypeError);
        engine.setShadowPages(false);
        frame();
        assert.equal(engine.lightingStats().shadowPages.requested, 0);
        engine.setShadowPages(true);
        frame();
        assert(engine.lightingStats().shadowPages.drawn > 0, "Shadow cache failed to rebuild");
        for (const quality of [0, 1, 3, 2]) {
            engine.quality = quality;
            frame();
            assert.equal(targets[27].width, [1024, 1536, 2048, 3072][quality], "Shadow atlas quality");
        }
    }
    if (has("radiance")) {
        assert.throws(() => engine.setRadiance(1), TypeError);
        const fieldUploads = () => engine.device.textures[26].uploadCount;
        assert(fieldUploads() > 0, "Radiance field not uploaded");
        if (!project?.data && !has("worlds")) {
            const field = engine.lightingStats().radiance;
            assert(field.active > 0 && field.occupied > 0 && field.bytes > 4, "No radiance cache on the test box");
        }
        const prior = fieldUploads();
        engine.setRadiance(false);
        frame();
        assert.equal(engine.lightingStats().radiance.active, 0);
        assert.equal(fieldUploads(), prior, "Disabled field uploaded");
        engine.setRadiance(true);
        frame();
    }
    if (has("upscale")) {
        for (const invalid of [49, 100.5, 65.5, 101, NaN])
            assert.throws(() => engine.setRenderScale(invalid), RangeError);
        for (scale of [50, 61, 100, 75]) {
            engine.setRenderScale(scale);
            frame();
        }
        if (has("supersample")) {
            for (const invalid of [99, 150.25, 201, NaN])
                assert.throws(() => engine.setSupersampling(invalid), RangeError);
            for (scale of [125, 150, 200, 100]) {
                engine.setSupersampling(scale);
                frame();
            }
            engine.setRenderScale(scale = 75);
        }
        // Resizing by two pixels can leave the internal size unchanged.
        // TAA history must still follow the new output resolution.
        for (const width of [641, 644, 646, 640]) {
            canvas.clientWidth = width;
            engine.resize();
            frame();
        }
    }
    if (has("gameplay")) {
        engine.play(1);
        frame();
        assert.equal(engine.stats[15], 1);
        const time = engine.stats[14];
        engine.play(3);
        frame();
        assert.equal(engine.stats[14], time, "Game advanced while paused");
        engine.play(0);
        assert.equal(engine.stats[15], 0);
    }
    if (has("audio")) {
        engine.api.mixer_init(48000);
        const ptr = engine.api.mix_audio(512, 1);
        assert(ptr);
        const samples = new Float32Array(engine.api.memory.buffer, ptr, 1024);
        assert(samples.every(Number.isFinite) && samples.some(v => v !== 0), "Invalid mixer output");
    }
    if (has("worlds")) {
        for (const index of [1, 2, 4]) {
            engine.preset(index);
            assert(engine.actors.length, "Empty world " + index);
            frame();
        }
    }
    if (has("stellar")) {
        const checkStar = values => {
            frame();
            const following = (has("canopy") ? 4 : 0) + (has("aerial") ? 8 : 0);
            const block = buffers[gl.UNIFORM_BUFFER].values;
            const start = block.length - following - 12 - (has("satellite") ? 4 : 0);
            assert.deepEqual([...block.slice(start, start + 12)], values.map(Math.fround));
        };
        checkStar(Array(12).fill(0));
        if (has("satellite")) {
            const checkMoon = values => {
                frame();
                const following = (has("canopy") ? 4 : 0) + (has("aerial") ? 8 : 0);
                const block = buffers[gl.UNIFORM_BUFFER].values;
                const start = block.length - following - 4;
                assert.deepEqual([...block.slice(start, start + 4)], values.map(Math.fround));
            };
            checkMoon([0,0,0,0]);
            engine.setSatellite({center:[5,6,7],radius:13});
            assert.throws(() => engine.setSatellite({center:[5,6,7],radius:-1}),RangeError);
            checkMoon([5,6,7,13]);
            engine.setSatellite(null);
            checkMoon([0,0,0,0]);
        }
        engine.setStellar({});
        checkStar([0,0,0,1,1,1,1,1,-1,1,0,1]);
        for (const bad of [false, 0, "sky", [], {size:4}]) assert.throws(() => engine.setStellar(bad), TypeError);
        for (const bad of [{center:[]}, {center:[1,,3]}, {radius:0}, {dust:9}, {time:-.01}, {time:NaN},
            {rotation:-Infinity}, {output:-2}]) assert.throws(() => engine.setStellar(bad), RangeError);
        checkStar([0,0,0,1,1,1,1,1,-1,1,0,1]);
        engine.setStellar({center:[5,-7,.6],radius:39,brightness:.9,corona:0,stars:.5,
            activity:5,time:1.75,output:.15,rotation:-.07,dust:.28});
        checkStar([5,-7,.6,39,.9,0,.5,5,1.75,.15,-.07,.28]);
        engine.setStellar(null);
        checkStar(Array(12).fill(0));
    }
    if (has("canopy") || has("aerial")) {
        const [shafts, mist] = [engine.settings[19], engine.settings[37]];
        engine.settings[19] = engine.settings[37] = 0;
        engine.updateSettings();
        const checkAtmosphere = (canopy = [0,0,0,0], aerial = Array(8).fill(0)) => {
            frame();
            const tail = [...(has("canopy") ? canopy : []), ...(has("aerial") ? aerial : [])];
            assert.deepEqual([...buffers[gl.UNIFORM_BUFFER].values.slice(-tail.length)], tail.map(Math.fround),
                "Canopy or aerial uniforms differ from the requested settings");
            if (has("aerial")) assert.equal(submissions.filter(([p]) => p === programs[5].handle).length,
                Number(aerial[0] > 0), "Expected independent scattering when shafts and mist are off");
        };
        checkAtmosphere();
        if (has("canopy")) {
            for (const options of [undefined, [], false, {gust:1}])
                assert.throws(() => engine.setCanopy(options), TypeError);
            engine.setCanopy({});
            for (const options of [{speed:3.00000001}, {motion:-1}, {transmission:Infinity}, {edge:null}])
                assert.throws(() => engine.setCanopy(options), RangeError);
            engine.buffer().set([1, 0, 0, NaN]);
            assert.equal(engine.api.set_canopy(1), 0);
            assert.equal(engine.api.set_canopy(2), 0);
            checkAtmosphere([1,1,1,1]);
            engine.setCanopy({motion:0, edge:0, transmission:0});
            checkAtmosphere();
            engine.setCanopy({transmission:.25, motion:0, speed:.5, edge:3});
            checkAtmosphere([.25,0,.5,3]);
            engine.setCanopy(null);
        }
        if (has("aerial")) {
            for (const options of [undefined, [], false, {haze:1}])
                assert.throws(() => engine.setAerial(options), TypeError);
            engine.setAerial({});
            for (const options of [{strength:3.00000001}, {aerosol:-1}, {anisotropy:.950000001}, {height:0},
                    {height:5001}, {wind:[1]}, {wind:[0,20.00000001]}, {wind:[NaN,0]}, {wind:Array(2)},
                    {turbulence:Infinity}, {shadows:null}])
                assert.throws(() => engine.setAerial(options), RangeError);
            engine.buffer().set([1, 1, .7, 60, .2, .1, NaN, .8]);
            assert.equal(engine.api.set_aerial(1), 0);
            assert.equal(engine.api.set_aerial(2), 0);
            checkAtmosphere(undefined, [1,1,.7,60,.2,.1,.45,.8]);
            engine.setAerial({strength:0});
            checkAtmosphere();
            engine.setAerial({strength:3, aerosol:0, anisotropy:.95, height:5000, wind:[-20,20],
                turbulence:3, shadows:0});
            checkAtmosphere(undefined, [3,0,.95,5000,-20,20,3,0]);
            engine.setAerial(null);
        }
        checkAtmosphere();
        engine.settings[19] = shafts;
        engine.settings[37] = mist;
        engine.updateSettings();
    }
    if (has("exposure")) {
        assert(programs[9].samplers.includes(47) && programs[9].samplers.includes(48));
        assert(programs[17].samplers.includes(46));
        for (const options of [undefined, [], true, 0, {maxEv:1}])
            assert.throws(() => engine.setExposure(options), TypeError);
        engine.setExposure({});
        metering = true;
        frame();
        for (const options of [{key:0}, {key:2.00000001}, {minEV:-9}, {maxEV:9}, {minEV:0,maxEV:-1},
                {strength:NaN}, {brighten:0}, {darken:21}, {grade:Infinity}, {warmth:1.1}, {tint:-2}, {toe:null},
                {shadows:[0,1]}, {midtones:[0,-2.1,0]}, {highlights:[0,0,NaN]}])
            assert.throws(() => engine.setExposure(options), RangeError);
        engine.buffer().set([.18,-2,2,1,1.5,3,1,0,0,NaN]);
        assert.equal(engine.api.set_exposure(1), 0, "Invalid native exposure accepted");
        assert.equal(engine.api.set_exposure(2), 0, "Invalid exposure switch accepted");
        frame();
        engine.setExposure({strength:0, grade:1});
        metering = false;
        frame();
        engine.setExposure({key:.001,minEV:-8,maxEV:8,brighten:.01,darken:20,warmth:1,tint:-1,toe:1});
        metering = true;
        frame();
        engine.setExposure(null);
        metering = false;
        frame();
    }
    if (has("transmission")) {
        assert(programs[15].samplers.includes(9) && programs[15].samplers.includes(45));
        if (!used.has(15)) assert(!targets[45] && !targets[19].glassDepth, "Unused glass storage");
        engine.actors = [];
        engine.camera = [0,100,6,0,0,46];
        engine.quality = 3;
        engine.addActor(engine.createActor(0, [0,100,-2]));
        for (const z of [0, 2]) {
            const pane = engine.createActor(0, [0,100,z]);
            pane[2] = 1024 | 4;
            pane.splice(9,10, 4,3,.02, .85,.98,.98, .12,.55,1.52,-1);
            pane[27] = 20;
            engine.addActor(pane);
        }
        engine.updateActors();
        frame();
        assert(glassCopies > 0, "No glass drawn");
        const depth = targets[19].fbo.glassDepth;
        frame();
        assert.equal(targets[19].fbo.glassDepth, depth, "Reallocated glass depth");
        canvas.clientWidth += 80;
        engine.resize();
        frame();
        assert(glassCopies > 0 && !live.has(depth), "Glass depth did not resize");
        engine.actors.length = 1;
        engine.updateActors();
        frame();
        assert.equal(glassCopies, 0, "Unnecessary HDR copy");
    }
    for (const id of programIds) {
        if ((id === 10 || id === 12) && !has("worlds")) continue; // stage has no trees or landscape
        assert(used.has(id), "Unused pass " + id);
    }
    const boat = has("buoyancy") ? engine.createBoat() : null;
    if (boat) {
        assert.deepEqual(boat.forward,[1,0,0]);
        assert.equal(boat.rotation[1],90);
        const home = boat.position.slice();
        const near = (a,b) => assert(Math.abs(a-b) < 1e-4, a + " vs " + b);
        home.forEach((v,i) => near(v,[-16.2,4,23.8][i]));
        assert.throws(() => engine.createBoat({points:[]}), RangeError);
        assert.throws(() => engine.createBoat({inertia:[0,1,1]}), RangeError);
        assert.throws(() => engine.createBoat({drag:0}), TypeError);
        assert.throws(() => boat.step(-1), RangeError);
        assert.throws(() => boat.step(0,0,Number.NaN), RangeError);
        assert.deepEqual(boat.position,home);
        const other = engine.createBoat({seaLevel:12,heading:Math.PI/2,engineForce:0,
            points:[[-2,0,1],[-2,0,-1],[2,0,1],[2,0,-1]]});
        near(other.forward[2],1);
        near(other.position[1],12);
        engine.setSwell(null);
        engine.api.memory.grow(0); // invalidate cached views between steps
        for(let i=1;i<=240;i++){
            boat.step(1/60,i/60,1,1);
            other.step(1/60,i/60,1,0);
        }
        assert(boat.speed>2 && boat.heading>0.4);
        near(other.velocity[2],0);
        assert(other.position[1]>11 && other.position[1]<11.8);
        boat.position[0]=5;
        boat.velocity=[-1,2,-3];
        boat.heading=0;
        boat.step(0,4);
        assert.equal(boat.position[0],5);
        assert.deepEqual(boat.velocity,[-1,2,-3]);
        assert.deepEqual(boat.reset().position,home);
        engine.setSwell({amplitude:2,time:12});
        const twin = engine.createBoat();
        boat.step(0.25);
        twin.step(0.25,12);
        assert.deepEqual(boat.position,twin.position);
        assert(Math.abs(boat.roll)>1e-4);
        const prop={origin:[0,1],heading:0,speed:2,halfWidth:1.4,trail:[[-1,1],[-3,1],[-5,1.1],[-7,1.5]]};
        engine.setWake(prop);
        assert.throws(()=>engine.setWake({...prop,speed:-1}),RangeError);
        assert.throws(()=>engine.setWake({...prop,trail:prop.trail.slice(1)}),TypeError);
        assert.throws(()=>engine.setWake({...prop,origin:[512,0]}),RangeError);
        engine.setWake(null);
        engine.setSwell(null);
    }
    const info = engine.resources();
    assert.equal(info.programs, programIds.length);
    assert.equal(info.targets, targetIds.length);
    assert.equal(info.textureArrays, textureIds.filter(id => id < 4).length);
    assert.equal(info.wasmMemoryBytes, engine.api.memory.buffer.byteLength);
    engine.dispose();
    engine.dispose(); // safe after the first shutdown
    assert.equal(live.size, 0, "Driver resources still live after dispose()");
    assert.equal(engine.resources().wasmMemoryBytes, 0);
    assert.throws(() => engine.draw(0), /disposed/);
    if (boat) assert.throws(() => boat.step(0), /disposed/);
    const cancelled = new api.Schwartz(canvas);
    const pending = cancelled.init(0, payload, project);
    cancelled.dispose();
    await assert.rejects(pending, /disposed/);
    assert.equal(live.size, 0, "Driver resources still live after cancelled startup");
    assert.equal(cancelled.resources().wasmMemoryBytes, 0);
    console.log(programIds.length + " / " + targetIds.length);
}
