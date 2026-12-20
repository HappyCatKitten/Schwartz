// The page shares the same project and capture bytes with the GPU test.
// Only that explicit test reads the HDR render targets back to the CPU.
const $ = id => document.getElementById(id);
const embedded = parent !== window;
const offline = location.protocol === "file:";
function gallery(event, extra={}) {
    if (embedded) parent.postMessage({type:"schwartz:"+event,...extra},offline?"*":location.origin);
}

const presets = {
    white:{color:[1,1,1],glow:4.4}, amber:{color:[1,.34,.045],glow:7},
    cyan:{color:[.02,.72,1],glow:7}, off:{color:[1,1,1],glow:0}
};
const defaults = {lamp:"white",mix:"both",opening:100,reverse:false,compare:false};
const query = new URLSearchParams(location.search);
const opening = query.get("opening");
let state = {...defaults};
if (/^\d{1,3}$/.test(opening) && Number(opening)<=100) state.opening = Number(opening);
let engine, rooms, animation, observer, testSignal;
let shutter, slideFrame, lastOpening, lastLamp;
let disposed = false, remaining = 0;
const canvas = $("live");

function dispose() {
    disposed = true;
    cancelAnimationFrame(animation);
    cancelAnimationFrame(slideFrame);
    observer?.disconnect();
    testSignal?.abort();
    engine?.dispose();
    engine = rooms = null;
}
function problem(error) {
    if (disposed) return;
    const message = String(error?.message ?? error);
    $("boot").hidden = false;
    $("boot").firstElementChild.textContent = "Lightwell could not start";
    $("message").textContent = message;
    gallery("error",{message});
    dispose();
}
function render() {
    if (disposed || remaining === 0 || document.hidden) return;
    engine.draw(0);
    if (--remaining > 0) animation = requestAnimationFrame(render);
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
        const {opening, reverse, compare, lamp, mix} = state;
        const closed = opening===0;
        if (install) {
            engine.setRadiance(false);
            engine.setSurfaceCache(rooms.open.cards);
            shutter = addDoor(engine, opening);
            lastOpening = opening;
        }
        const scene = actors(engine);
        if (lastLamp!==lamp) {
            scene.set(42001, {material:presets[lamp]});
            lastLamp = lamp;
        }
        if (lastOpening!==opening) {
            scene.set(shutter,{position:doorPosition(opening)});
            lastOpening = opening;
        }
        const aspect = canvas.width/canvas.height;
        // A wider vertical angle keeps the receivers in frame on phones.
        const fov = 2*Math.atan(Math.tan(29*Math.PI/180)*Math.max(1,16/9/aspect))*180/Math.PI;
        scene.camera(reverse ?
            {position:[0,1.64,-.67],target:[0,1.62,3.3],fov} :
            {position:[0,1.64,2.14],target:[0,1.38,-1.47],fov});
        if (compare) {
            // Capture the same camera with both world contributions disabled.
            // Reuse it while dragging, with no second renderer or readPixels.
            engine.configureSurfaceCache({diffuse:0,specular:0});
            engine.draw(0);
            const before = $("before");
            before.width = canvas.width;
            before.height = canvas.height;
            before.getContext("2d").drawImage(canvas,0,0);
        }
        engine.configureSurfaceCache({diffuse:Number(mix!=="mirror"),specular:Number(mix!=="bounce")});
        engine.reset = true;
        remaining = closed ? 2 : 48;
        render();
        const stats = engine.lightingStats().surfaceCache;
        $("stats").textContent = (engine.backend==="webgpu"?"WebGPU":"WebGL 2")+" · "+
            stats.cards.toLocaleString("en-US")+" cards";
        $("hint").textContent = closed ? "The shutter blocks all nine lights. No direct light reaches the walls." :
            opening!==100 ? "Slide the shutter across the lights. Watch the coloured reflections and the spill on each wall." :
            reverse ? "The amber and cyan panels emit light. A small lamp lights the centre disk." :
            compare ? "Drag the divider. The left side uses screen-space lighting alone." :
            mix==="mirror" ? "Only reflections are active. Look for the off-camera panels in the mirror." :
            mix==="bounce" ? "Only diffuse bounce is active. The polished mirror stays dark." :
            lamp==="off" ? "The centre lamp is off. The two banks of coloured panels still light the room." :
            "The lights are behind you. Switch the centre lamp and watch both walls change.";
        $("closed").hidden = !closed;
        $("pair").hidden = !compare;
        $("controls").disabled = false;
        $("slide").value = opening;
        $("aperture").value = opening+"%";
        $("shutter").textContent = closed ? "Open" : "Close";
        $("shutter").setAttribute("aria-label",closed ? "Open shutter" : "Close shutter");
        $("reverse").lastElementChild.textContent = reverse ? "See mirror" : "See lights";
        for (const id of ["reverse","compare"]) {
            $(id).disabled = closed;
            $(id).setAttribute("aria-pressed",String(state[id]));
        }
        for (const id of ["lamp","mix"]) {
            for (const button of $(id).querySelectorAll("button")) {
                button.setAttribute("aria-pressed",String(button.dataset.value===state[id]));
                button.disabled = closed || (id==="mix" && reverse);
            }
        }
        $("tests").disabled = $("reset").disabled = false;
    } catch (error) {
        problem(error);
    }
}
function resize(install=false) {
    const rect = $("stage").getBoundingClientRect();
    const scale = Math.min(1.5, Math.max(1,devicePixelRatio), 1536/rect.width);
    const width = Math.max(2,2*Math.round(rect.width*scale*.5));
    const height = Math.max(2,2*Math.round(rect.height*scale*.5));
    if (!install && width === canvas.width && height === canvas.height) return;
    canvas.width = width;
    canvas.height = height;
    refresh(install);
}
function slide(opening) {
    state.opening = opening;
    gallery("opening",{opening});
    if (opening===0) state.reverse = state.compare = false;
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
        refresh();
    }
}
function split() {
    $("pair").style.setProperty("--at",$("split").value+"%");
}
$("split").oninput = split;
$("mix").onclick = $("lamp").onclick = choose;
$("shutter").onclick = $("reopen").onclick = toggleShutter;
$("slide").oninput = event => {
    cancelAnimationFrame(slideFrame);
    const opening = event.target.valueAsNumber;
    slideFrame = requestAnimationFrame(()=>slide(opening));
};
$("reverse").onclick = () => { state.reverse=!state.reverse;refresh(); };
$("compare").onclick = () => { state.compare=!state.compare;refresh(); };
$("reset").onclick = () => {
    cancelAnimationFrame(slideFrame);
    state = {...defaults};
    gallery("opening",{opening:state.opening});
    $("split").value = 36;
    split();
    refresh();
};
$("full").onclick = async () => {
    if (embedded) return gallery("full");
    if (document.fullscreenElement) await document.exitFullscreen();
    else await document.documentElement.requestFullscreen();
};
$("full").hidden = !embedded && !document.fullscreenEnabled;

async function verify() {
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
});
window.addEventListener("keydown",event => {
    if (event.key!=="Escape" || $("results").open || document.fullscreenElement) return;
    if (state.compare) $("compare").click();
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
    rooms = {open:{level,cards},closed:{level,cards,setup:target=>addDoor(target,0)}};
    resize(true);
    if (disposed) return;
    observer = new ResizeObserver(() => resize());
    observer.observe($("stage"));
    $("boot").hidden = true;
    gallery("ready",{backend:engine.backend});
    if (query.has("capture")) window.lightwell = {
        engine, slide,
        track(enabled) {engine.setSurfaceOccluders(enabled?[shutter]:[]);},
        settle(count=48) {
            cancelAnimationFrame(animation);
            remaining = 0;
            engine.api.rewind_effects();
            engine.reset = true;
            for(let i=0;i<count;i++)engine.draw(0);
        }
    };
}
start().catch(problem);
