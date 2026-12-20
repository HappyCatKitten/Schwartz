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
const defaults = {lamp:"white",mix:"both",closed:false,reverse:false,compare:false};
let state = {...defaults};
let engine, rooms, animation, observer, testSignal;
let disposed = false, remaining = 0;
const canvas = $("live");

function dispose() {
    disposed = true;
    cancelAnimationFrame(animation);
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
function refresh(install=false) {
    if (!engine || !rooms || disposed) return;
    try {
        cancelAnimationFrame(animation);
        const {closed, reverse, compare, lamp, mix} = state;
        const room = closed ? rooms.closed : rooms.open;
        if (install) {
            engine.loadLevel(room.level);
            engine.setRadiance(false);
            engine.setSurfaceCache(room.cards);
        }
        const scene = actors(engine);
        scene.set(42001, {material:presets[lamp]});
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
        $("stats").textContent = stats.cards.toLocaleString("en-US")+" cards · "+stats.pitch*100+" cm";
        $("hint").textContent = closed ? "The shutter blocks all nine lights. No direct light reaches the walls." :
            reverse ? "The amber and cyan panels emit light. A small lamp lights the centre disk." :
            compare ? "Drag the divider. The left side uses screen-space lighting alone." :
            mix==="mirror" ? "Only reflections are active. Look for the off-camera panels in the mirror." :
            mix==="bounce" ? "Only diffuse bounce is active. The polished mirror stays dark." :
            lamp==="off" ? "The centre lamp is off. The two banks of coloured panels still light the room." :
            "The lights are behind you. Switch the centre lamp and watch both walls change.";
        $("closed").hidden = !closed;
        $("pair").hidden = !compare;
        $("controls").disabled = false;
        $("shutter").setAttribute("aria-checked",String(!closed));
        $("shutter").firstElementChild.textContent = closed ? "Closed" : "Open";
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
function toggleShutter() {
    state.closed = !state.closed;
    state.reverse = state.compare = false;
    refresh(true);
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
$("reverse").onclick = () => { state.reverse=!state.reverse;refresh(); };
$("compare").onclick = () => { state.compare=!state.compare;refresh(); };
$("reset").onclick = () => {
    const install = state.closed;
    state = {...defaults};
    $("split").value = 36;
    split();
    refresh(install);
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
    const [main,open,openCards,closed,closedCards] = await Promise.all([
        createEngine(canvas), decodePayload(payload.project.data), ...captureData.map(decodePayload)
    ]);
    if (disposed) return main.dispose();
    engine = main;
    engine.quality = 3;
    engine.taa = false;
    rooms = {open:{level:open,cards:openCards},closed:{level:closed,cards:closedCards}};
    resize(true);
    if (disposed) return;
    observer = new ResizeObserver(() => resize());
    observer.observe($("stage"));
    $("boot").hidden = true;
    gallery("ready");
}
start().catch(problem);
