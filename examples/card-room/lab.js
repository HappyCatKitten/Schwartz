// The page shares the same project and capture bytes with the GPU test.
// Only that explicit test reads the HDR render targets back to the CPU.
const $ = id => document.getElementById(id);
const embedded = parent !== window;
const offline = location.protocol === "file:";
function gallery(event, extra={}) {
    if (embedded) parent.postMessage({type:"schwartz:"+event,...extra},offline?"*":location.origin);
}
function reportControls(snapshot=false) {
    const {opening,view,bounces,reverse,probes,moving,reuse}=state;
    gallery("opening",{opening,view,bounces:Number(bounces),detail:view==="globe"&&reverse,
        tilt:view==="rails"&&reverse,probes,moving,reuse,snapshot});
}

const presets = {
    white:{color:[1,1,1],glow:4.4}, amber:{color:[1,.34,.045],glow:7},
    cyan:{color:[.02,.72,1],glow:7}, off:{color:[1,1,1],glow:0}
};
const defaults = {lamp:"white",mix:"both",opening:100,reverse:false,compare:false,
    view:"mirror",bounces:"4",probes:"adaptive",moving:false,reuse:true};
const query = new URLSearchParams(location.search);
const opening = query.get("opening");
let state = {...defaults};
if (query.get("view")==="globe") {
    state.view = "globe";
    state.reverse = query.get("mode")==="detail";
    state.moving = query.get("mode")==="motion";
    state.reuse = query.get("links")!=="0";
} else if (query.get("view")==="rails") {
    state.view = "rails";
    state.reverse = query.get("mode")==="tilt";
    if (["regular","reference"].includes(query.get("probes"))) state.probes = query.get("probes");
}
if (["0","1","2","4"].includes(query.get("bounces"))) state.bounces = query.get("bounces");
if (/^\d{1,3}$/.test(opening) && Number(opening)<=100) state.opening = Number(opening);
if (!state.opening) state.reverse = state.moving = false;
let engine, rooms, animation, observer, testSignal;
let shutter, slideFrame, lastOpening, lastLamp;
let disposed = false, remaining = 0;
let exhibit, installed, beforeFrames = 0;
let elapsed = 0, lastTick = 0;
const canvas = $("live");

function dispose() {
    disposed = true;
    cancelAnimationFrame(animation);
    cancelAnimationFrame(slideFrame);
    observer?.disconnect();
    testSignal?.abort();
    engine?.dispose();
    engine = rooms = exhibit = null;
}
function problem(error) {
    if (disposed) return;
    const message = String(error?.message ?? error);
    $("boot").dataset.failed = "";
    $("boot").hidden = false;
    $("boot").firstElementChild.textContent = "Lightwell could not start";
    $("message").textContent = message;
    gallery("error",{message});
    dispose();
}
function freezeBefore() {
    const before = $("before");
    before.width = canvas.width;
    before.height = canvas.height;
    before.getContext("2d").drawImage(canvas,0,0);
    $("pair").hidden = false;
}
function render(tick=0) {
    if (disposed || remaining === 0 || document.hidden) return;
    if (state.moving) {
        if (tick && lastTick) elapsed = (elapsed+Math.min(.1,(tick-lastTick)*.001))%8;
        lastTick = tick;
        sweepLamp(actors(engine),elapsed,presets[state.lamp],canvas.width/canvas.height);
        lastLamp = null;
        remaining = 2;
    }
    engine.draw(0);
    const {surfaceCache:cards,radiosity:r,adaptiveProbes:extra,transportLinks:links} = engine.lightingStats();
    const globe = state.view==="globe", rails = state.view==="rails";
    if (beforeFrames && --beforeFrames===0) {
        freezeBefore();
        if (rails) engine.setAdaptiveProbes(true);
        else engine.setRadiosity(Number(state.bounces));
        engine.api.rewind_effects();
        engine.reset = true;
        remaining = rails ? 25 : 49;
    } else if (globe && state.opening && r.active && r.visible<r.bounces) {
        // A transfer is visible only after its last slice. Allow the
        // screen history to settle after that final lighting change.
        remaining = 49;
    }
    const status = (engine.backend==="webgpu"?"WebGPU":"WebGL 2")+" · "+
        (state.moving && links?.state==="recording" ? "Saving ray hits" :
            rails ? canvas.width+" × "+canvas.height+(extra.active?" · "+extra.extraBytes/1024+" KiB extra":"") :
            globe && state.opening ? (beforeFrames ? "Baseline" : r.visible+" / "+state.bounces+" bounces") :
            cards.cards.toLocaleString("en-US")+" cards");
    if ($("stats").textContent!==status) $("stats").textContent = status;
    if (--remaining > 0 && !(state.moving && query.has("capture"))) animation = requestAnimationFrame(render);
}
function doorPosition(opening) {
    // At 50% the edge crosses the optical axis. The near face is
    // behind the eye and in front of both banks of emitters.
    return [8.4*opening/100,1.8,2.46];
}
function addDoor(target, opening) {
    const id = actors(target).add("box", {
        position:doorPosition(opening), size:[8.4,3.8,.18],
        material:{color:[0,0,0],texture:-1,glow:0,roughness:1}
    });
    target.setSurfaceOccluders([id]);
    return id;
}
function refresh(install=false) {
    if (!engine || !rooms || disposed) return;
    try {
        cancelAnimationFrame(animation);
        const {opening, reverse, compare, lamp, mix, view, bounces, probes} = state;
        const globe = view==="globe", rails = view==="rails";
        const layout = rails && reverse ? "tilt" : view;
        const closed = opening===0;
        beforeFrames = 0;
        lastTick = 0;
        if (install || installed!==layout) {
            const room = globe ? rooms.globe : rooms.open;
            if (installed || globe) engine.loadLevel(room.level);
            engine.quality = rails ? 2 : 3;
            engine.setRadiance(false);
            engine.setSurfaceCache(room.cards);
            engine.taa = globe;
            if (rails) installRails(engine, reverse);
            else engine.setAdaptiveProbes(false);
            shutter = addDoor(engine, opening);
            lastLamp = null;
            lastOpening = opening;
            installed = layout;
        }
        const scene = actors(engine);
        if (lastLamp!==lamp) {
            scene.set(42001, {position:[0,1.62,2.82],material:presets[lamp]});
            lastLamp = lamp;
        }
        if (lastOpening!==opening) {
            scene.set(shutter,{position:doorPosition(opening)});
            lastOpening = opening;
        }
        const aspect = canvas.width/canvas.height;
        // A wider vertical angle keeps the receivers in frame on phones.
        const fov = 2*Math.atan(Math.tan(29*Math.PI/180)*Math.max(1,16/9/aspect))*180/Math.PI;
        $("pair").hidden = true;
        engine.setTransportLinks?.(state.moving&&state.reuse,{maxLookups:12<<20});
        if (rails) {
            engine.camera = [0,1.64,2.14,0,0,58];
            engine.configureSurfaceCache({specular:0});
            engine.setRadiosity(0);
            engine.setAdaptiveProbes(probes==="adaptive" && !compare);
            if (compare) beforeFrames = 24;
        } else if (globe) {
            scene.camera(reverse ?
                {position:[-.86,1.34,-.67],target:[-.07,1.56,1.12],fov:39} :
                {position:[0,1.45,-1.26],target:[0,1.48,1.1],fov:54});
            engine.configureSurfaceCache();
            engine.setRadiosity(compare||closed?0:Number(bounces));
            if (compare) beforeFrames = 32;
        } else {
            scene.camera(reverse ?
                {position:[0,1.64,-.67],target:[0,1.62,3.3],fov} :
                {position:[0,1.64,2.14],target:[0,1.38,-1.47],fov});
            engine.setRadiosity(0);
            if (compare) {
                engine.configureSurfaceCache({diffuse:0,specular:0});
                engine.draw(0);
                freezeBefore();
            }
            engine.configureSurfaceCache({diffuse:Number(mix!=="mirror"),specular:Number(mix!=="bounce")});
        }
        canvas.setAttribute("aria-label",rails?"Twenty narrow rails in indirect light":globe?"Backlit armillary sphere":"Circular mirror between two matte panels");
        $("before").setAttribute("aria-label",rails?"Regular probe grid":globe?"No extra light bounces":"Same view with the surface cache disabled");
        $("pair").querySelector(".start").textContent = rails?"Regular":globe?"0 extra":"Before · Cache off";
        $("pair").querySelector(".end").textContent = rails?"Adaptive":globe?bounces+" extra":"After · Cache on";
        engine.api.rewind_effects();
        engine.reset = true;
        remaining = closed ? 2 : rails ? 24 : 48;
        render();
        $("hint").textContent = closed ? "The shutter blocks all nine lights. No direct light reaches the walls." :
            state.moving ? (engine.backend!=="webgpu" ? "Stop the lamp to let the extra bounces settle. Reusing ray hits requires WebGPU." :
                state.reuse ? "Turn off Reuse hits to see which light disappears while the lamp moves." :
                "The full trace waits for a still lamp. Reuse hits updates the bounced light on every move.") :
            rails ? (compare ? "Drag the divider. Both grids sample the same twenty rails at 640 × 360." :
                probes==="reference" ? "This regular grid uses three times the width and height. The rails and lighting are unchanged." :
                "The regular grid can miss thin surfaces. Adaptive adds samples where the rails would stay dark. Both run at 640 × 360.") :
            globe ? (compare ? "Drag the divider. Only the number of extra light bounces changes." :
                bounces==="0" ? "The globe is backlit. Add a bounce to bring light onto its front." :
                "The lamps are behind the globe. Look for light reflected onto its face and the engraved scales.") :
            opening!==100 ? "Slide the shutter across the lights. Watch the coloured reflections and the spill on each wall." :
            reverse ? "The amber and cyan panels emit light. A small lamp lights the centre disk." :
            compare ? "Drag the divider. The left side uses screen-space lighting alone." :
            mix==="mirror" ? "Only reflections are active. Look for the off-camera panels in the mirror." :
            mix==="bounce" ? "Only diffuse bounce is active. The polished mirror stays dark." :
            lamp==="off" ? "The centre lamp is off. The two banks of coloured panels still light the room." :
            "The lights are behind you. Switch the centre lamp and watch both walls change.";
        $("closed").hidden = !closed;
        $("mix-group").hidden = globe || rails;
        $("bounce-group").hidden = !globe;
        $("probe-group").hidden = !rails;
        $("controls").disabled = false;
        $("slide").value = opening;
        $("aperture").value = opening+"%";
        $("shutter").textContent = closed ? "Open" : "Close";
        $("shutter").setAttribute("aria-label",closed ? "Open shutter" : "Close shutter");
        $("swing").hidden = !globe;
        $("swing").textContent = state.moving ? "Reset lamp" : "Move lamp";
        $("swing").disabled = closed || lamp==="off";
        $("swing").setAttribute("aria-pressed",String(state.moving));
        $("reuse").hidden = !state.moving || engine.backend!=="webgpu";
        $("reuse").disabled = bounces==="0";
        $("reuse").setAttribute("aria-pressed",String(state.reuse && bounces!=="0"));
        $("reverse").hidden = $("compare").hidden = state.moving;
        $("reverse").lastElementChild.textContent = rails ? (reverse?"Front":"Tilt") :
            globe ? (reverse?"Overview":"Detail") : (reverse?"See mirror":"See lights");
        for (const id of ["reverse","compare"]) {
            $(id).disabled = closed || (id==="compare" && ((globe && bounces==="0") || (rails && probes!=="adaptive")));
            $(id).setAttribute("aria-pressed",String(state[id]));
        }
        for (const id of ["room","lamp","mix","bounces","probes"]) {
            for (const button of $(id).querySelectorAll("button")) {
                button.setAttribute("aria-pressed",String(button.dataset.value===(id==="room"?view:state[id])));
                button.disabled = id!=="room" && (closed || (id==="mix" && reverse));
            }
        }
        reportControls();
        $("tests").disabled = $("reset").disabled = false;
    } catch (error) {
        problem(error);
    }
}
function resize(install=false) {
    const rails = state.view==="rails";
    $("stage").classList.toggle("rails",rails);
    const rect = $("stage").getBoundingClientRect();
    const scale = Math.min(1.5, Math.max(1,devicePixelRatio), 1536/rect.width);
    // Resizing the window must not move any probe relative to a rail.
    const factor = state.probes==="reference" ? 3 : 1;
    const width = rails ? 640*factor : Math.max(2,2*Math.round(rect.width*scale*.5));
    const height = rails ? 360*factor : Math.max(2,2*Math.round(rect.height*scale*.5));
    if (!install && width === canvas.width && height === canvas.height) return;
    canvas.width = width;
    canvas.height = height;
    refresh(install);
}
function slide(opening) {
    state.opening = opening;
    if (opening===0) state.reverse = state.compare = state.moving = false;
    refresh();
}
function toggleShutter() {
    cancelAnimationFrame(slideFrame);
    const from = state.opening, to = from===0 ? 100 : 0;
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) return slide(to);
    const start = performance.now();
    function advance(now) {
        const t = Math.min(1,Math.max(0,(now-start)/650));
        const x = Math.round(from+(to-from)*t*t*(3-2*t));
        if (x!==state.opening) slide(x);
        if (!disposed && t<1) slideFrame = requestAnimationFrame(advance);
    }
    slideFrame = requestAnimationFrame(advance);
}
function choose(event) {
    const button = event.target.closest("button");
    if (button && !button.disabled) {
        state[event.currentTarget.id] = button.dataset.value;
        if (state.lamp==="off") state.moving = false;
        if (state.view==="globe" && state.bounces==="0") state.compare = false;
        if (event.currentTarget.id==="probes") {
            if (state.probes!=="adaptive") state.compare = false;
            return resize(true);
        }
        refresh();
    }
}
function split() {
    $("pair").style.setProperty("--at",$("split").value+"%");
}
$("split").oninput = split;
$("mix").onclick = $("lamp").onclick = $("bounces").onclick = $("probes").onclick = choose;
async function loadGlobe() {
    exhibit ??= Promise.all([decodePayload(globeLevel),decodePayload(globeCards)]);
    const [level,cards] = await exhibit;
    if (!disposed) rooms.globe = {level,cards};
}
$("room").onclick = async event => {
    const view = event.target.closest("button")?.dataset.value;
    if (!view || view===state.view || disposed) return;
    cancelAnimationFrame(slideFrame);
    try {
        if (view==="globe" && !rooms.globe) {
            $("boot").hidden = false;
            await loadGlobe();
        }
        if (disposed) return;
        Object.assign(state,{view,reverse:false,compare:false,opening:100,moving:false});
        resize(true);
        if (!disposed) $("boot").hidden = true;
    } catch (error) { problem(error); }
};
$("shutter").onclick = $("reopen").onclick = toggleShutter;
$("slide").oninput = event => {
    cancelAnimationFrame(slideFrame);
    const opening = event.target.valueAsNumber;
    slideFrame = requestAnimationFrame(()=>slide(opening));
};
$("reverse").onclick = () => { state.reverse=!state.reverse;refresh(); };
$("swing").onclick = () => {
    state.moving=!state.moving;
    if (state.moving && state.bounces==="0") state.bounces="2";
    state.compare=false;
    elapsed=0;
    refresh();
};
$("reuse").onclick = () => { state.reuse=!state.reuse;refresh(); };
$("compare").onclick = () => { state.compare=!state.compare;refresh(); };
$("reset").onclick = () => {
    cancelAnimationFrame(slideFrame);
    state = {...defaults,view:state.view};
    $("split").value = 36;
    split();
    resize(true);
};
$("full").onclick = async () => {
    if (embedded) return gallery("full");
    if (document.fullscreenElement) await document.exitFullscreen();
    else await document.documentElement.requestFullscreen();
};
$("full").hidden = !embedded && !document.fullscreenEnabled;

async function verify() {
    if (state.moving) $("swing").click();
    const dialog = $("results");
    const controller = testSignal = new AbortController();
    $("report").hidden = true;
    $("outcome").textContent = "Starting a separate 640 × 360 render…";
    dialog.showModal();
    try {
        const run = await verifyCardRoom({createEngine}, rooms, {
            signal:controller.signal,
            progress:name => { $("outcome").textContent = "Testing " + name + "…"; }
        });
        if (controller.signal.aborted) return;
        $("outcome").textContent = "Passed all " + Object.keys(run.frames).length + " render cases.";
        const rows = {disabled:"Before",open:"After",diffuse:"Diffuse",glossy:"Reflection",red:"Red lamp",blue:"Blue lamp",blocked:"Shutter closed"};
        $("metrics").replaceChildren();
        for (const [key,label] of Object.entries(rows)) {
            const row = $("metrics").insertRow();
            row.insertCell().textContent = label;
            for (const region of ["left","mirror"])
                row.insertCell().textContent = run.frames[key][region].map(x=>x.toFixed(2)).join(" ");
        }
        const peak = Math.max(...Object.values(run.frames).map(f=>f.direct));
        $("peak").textContent = "Peak direct light was " + peak.toFixed(4) + ". The shutter blocked both indirect paths.";
        $("device").textContent = run.device;
        $("report").hidden = false;
    } catch (error) {
        if (!controller.signal.aborted) $("outcome").textContent = error.message;
    }
}
$("tests").onclick = verify;
$("results").onclose = () => testSignal?.abort();
document.addEventListener("visibilitychange",() => {
    if (!document.hidden && !disposed && engine && remaining > 0) {
        cancelAnimationFrame(animation);
        render();
    }
});
window.addEventListener("message",event => {
    if (!embedded || event.source!==parent || (!offline && event.origin!==location.origin)) return;
    if (event.data?.type==="schwartz:dispose") dispose();
    if (event.data?.type==="schwartz:controls" && !disposed) reportControls(true);
});
window.addEventListener("keydown",event => {
    if (event.key!=="Escape" || $("results").open || document.fullscreenElement) return;
    event.preventDefault();
    if (state.moving) $("swing").click();
    else if (state.compare) $("compare").click();
    else if (state.reverse) $("reverse").click();
    else gallery("back");
});
window.addEventListener("pagehide",e => { if (!e.persisted) dispose(); });
canvas.addEventListener("webglcontextlost",() => problem("Graphics context lost. Reload the page to try again."));

async function start() {
    const [main,level,cards] = await Promise.all([
        createEngine(canvas), decodePayload(payload.project.data), decodePayload(captureData)
    ]);
    if (disposed) return main.dispose();
    engine = main;
    engine.quality = 3;
    engine.taa = false;
    engine.setRenderGraph?.(true);
    rooms = {open:{level,cards},closed:{level,cards,setup:target=>addDoor(target,0)}};
    if (state.view==="globe") await loadGlobe();
    if (disposed) return;
    resize(true);
    if (disposed) return;
    // Capture clients set the canvas dimensions for each view themselves.
    if (!query.has("capture")) {
        observer = new ResizeObserver(() => resize());
        observer.observe($("stage"));
    }
    $("boot").hidden = true;
    gallery("ready",{backend:engine.backend});
    if (query.has("capture") && state.moving && engine.backend==="webgpu")
        window.film = sweepCapture(engine,actors(engine),presets[state.lamp],state.reuse?"cached":"ordinary");
    if (query.has("capture")) window.lightwell = {
        engine, slide,
        probes(enabled) {
            if (state.view!=="rails") throw Error("Rails view required");
            state.probes = enabled?"adaptive":"regular";
            refresh();
        },
        bounces(value) {
            if (state.view!=="globe" || ![0,1,2,4].includes(value)) throw Error("Invalid globe setting");
            state.bounces = String(value);
            refresh();
        },
        track(enabled) {engine.setSurfaceOccluders(enabled?[shutter]:[]);},
        settle(count=48) {
            cancelAnimationFrame(animation);
            remaining = 0;
            for(let i=0;i<128;i++) {
                const r=engine.lightingStats().radiosity;
                if (!r.bounces || r.visible===r.bounces) break;
                engine.draw(0);
                if(i===127)throw Error("Interreflection did not settle");
            }
            engine.api.rewind_effects();
            engine.reset = true;
            for(let i=0;i<count;i++)engine.draw(0);
        }
    };
}
start().catch(problem);
