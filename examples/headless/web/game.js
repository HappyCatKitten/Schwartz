const el = id => document.getElementById(id);
const lane = new Alley(el("lane"));
const coarse = matchMedia("(pointer:coarse)");
const games = [];
const slots = [];
let sim, view = "aim", offset = 0, playback = null, animation = 0;
const duration = 3000, ticks = 270, wordsPerTick = 155;
const rounds = 5;

// At rest the pin rack matches lane() in src/lib.rs. On release the entire
// three-second trajectory, including all contact responses, comes from Wasm.
function rack(mm) {
    const bodies = [{id:0, p:[mm/1000,.16,5], q:[0,0,0,1]}];
    for (let row=0; row<4; row++) {
        for (let col=0; col<=row; col++) {
            bodies.push({id:bodies.length, p:[(col-.5*row)*.38,.30,-.34*row], q:[0,0,0,1]});
        }
    }
    return bodies;
}

function simulate(mm) {
    const score = sim.bowl(mm, 1);
    if (sim.trace_words() !== ticks*wordsPerTick) throw new Error("Unexpected solver trace layout.");
    // Copy before another call can replace the Wasm trace or grow memory.
    const trace = new Float32Array(sim.memory.buffer, sim.trace_ptr(), sim.trace_words()).slice();
    return {score, mm, trace, number:games.length+1};
}

function sample(game, milliseconds) {
    const time = clamp(milliseconds/duration*ticks, 0, ticks);
    const tick = Math.floor(time);
    const t = time - tick;
    const start = tick===0 ? rack(game.mm) : null;
    const trace = game.trace;
    return Array.from({length:11}, (_,id) => {
        // Each tick starts with the contact count. Each body has 14 words,
        // starting with XYZ and XYZW. Interpolate only for display.
        const end = Math.min(tick,ticks-1)*wordsPerTick + 1 + id*14;
        const begin = (tick-1)*wordsPerTick + 1 + id*14;
        const prev = start ? [...start[id].p,...start[id].q] : trace.subarray(begin,begin+7);
        const next = trace.subarray(end,end+7);
        const p = [0,1,2].map(n=>prev[n]+t*(next[n]-prev[n]));
        const sign = (prev[3]*next[3]+prev[4]*next[4]+prev[5]*next[5]+prev[6]*next[6]) < 0 ? -1 : 1;
        const q = unit([3,4,5,6].map(n=>prev[n]+t*(sign*next[n]-prev[n])));
        return {id,p,q};
    });
}

const total = () => games.reduce((sum,g) => sum + g.score, 0);
const previous = () => games.at(-1);
const formatMM = value => (value>0?"+":"") + value + " mm";
const resultText = n => n===10 ? "Strike!" : n===0 ? "Miss" : n===1 ? "1 pin down" : n+" pins down";
function draw() {
    if (view === "aim") lane.draw(rack(offset),true,0);
    else if (view === "result") lane.draw(sample(previous(),duration),false,3);
    else {
        const {game,ms} = playback;
        lane.draw(sample(game,ms),false,ms/1000);
        el("clock").value = Math.round(ms);
        el("clock").style.setProperty("--at",ms/duration*100 + "%");
        el("time").value = (ms/1000).toFixed(2)+" s";
    }
}

function aim(value) {
    if (view !== "aim") return;
    offset=clamp(Math.round(value),-1000,1000);
    el("offset").value=offset;
    el("mm").value=formatMM(offset);
    el("offset").setAttribute("aria-valuetext",formatMM(offset));
    el("left").disabled=offset===-1000;
    el("rightStep").disabled=offset===1000;
    draw();
}
function updateBoard() {
    el("score").textContent=total();
    const active = playback ? playback.game.number-1 : view==="aim" ? games.length : games.length-1;
    slots.forEach((slot,i) => {
        const g=games[i];
        slot.disabled=!g || !!playback;
        slot.classList.toggle("current", i===active);
        slot.classList.toggle("strike", g?.score===10);
        slot.lastElementChild.textContent = g ? g.score===10?"X":g.score : "–";
        const text="Throw "+(i+1);
        slot.title=g ? "Replay " + text.toLowerCase()+", "+g.score+" pins, "+formatMM(g.mm) : text;
        slot.setAttribute("aria-label",slot.title);
        if(i===active) slot.setAttribute("aria-current","step");
        else slot.removeAttribute("aria-current");
    });
}

function switchTo(next) {
    view=next;
    document.body.dataset.view=view;
    for (const mode of ["aim","motion","result"]) el(mode).hidden=mode!==view;
    updateBoard();
    if (view==="aim") {
        el("tip").textContent=coarse.matches ? "Drag the ball sideways to aim." :
            "Drag the ball or use the arrow keys to aim. Press Space to roll.";
        el("status").textContent="Throw "+(games.length+1)+" of 5. Aim and roll.";
        aim(offset);
    } else if (view==="result") {
        const g=previous(), done=games.length===rounds;
        el("round").textContent=done?"Final score":"Throw "+g.number+" of 5";
        el("verdict").textContent=done?total()+" / 50":resultText(g.score);
        el("nextLabel").textContent=done?"Play again":"Next throw";
        el("tip").textContent=(done?resultText(g.score)+"  ·  ":"")+"Select a completed throw to replay it.";
        el("status").textContent=resultText(g.score)+". Score "+total()+" of 50.";
        draw();
    } else {
        const {game,fresh}=playback;
        el("playing").textContent=(fresh?"Throw ":"Replay ")+game.number+" / 5";
        el("tip").textContent="Ball position "+formatMM(game.mm)+"  ·  Drag the timeline to review the throw.";
        el("status").textContent=el("playing").textContent;
        el("finish").firstChild.nodeValue=fresh?"Skip ":"Back ";
        draw();
    }
}

function roll(record) {
    if (playback || !sim || (!record && view!=="aim")) return;
    const game=record || simulate(offset);
    playback={game, fresh:!record, origin:view, ms:0, now:0, paused:true};
    switchTo("motion");
    pause(false);
}

function pause(value) {
    if (!playback) return;
    playback.paused=value;
    cancelAnimationFrame(animation);
    el("toggle").setAttribute("aria-label",value?"Play":"Pause");
    el("toggleIcon").setAttribute("href",value?"#play":"#pause");
    if (!value) {
        playback.now=performance.now();
        animation=requestAnimationFrame(advance);
    }
}
function advance(now) {
    if (!playback || playback.paused) return;
    playback.ms = Math.min(duration,playback.ms+clamp(now-playback.now,0,100));
    playback.now=now;
    if (playback.ms>=duration) finish();
    else {
        draw();
        animation=requestAnimationFrame(advance);
    }
}
function finish() {
    if (!playback) return;
    cancelAnimationFrame(animation);
    const {game,fresh,origin}=playback;
    if (fresh) games.push(game);
    playback=null;
    switchTo(fresh?"result":origin);
}
function reset() {
    cancelAnimationFrame(animation);
    playback=null;
    games.length=0;
    offset=0;
    switchTo("aim");
}
function next() {
    if (games.length===rounds) reset();
    else switchTo("aim");
}

for (let i=0;i<rounds;i++) {
    const slot=document.createElement("button");
    slot.innerHTML="<small>0"+(i+1)+"</small><span>–</span>";
    slot.onclick=()=>roll(games[i]);
    el("throws").append(slot);
    slots.push(slot);
}
el("offset").oninput=e=>aim(+e.target.value);
el("left").onclick=()=>aim(offset-10);
el("rightStep").onclick=()=>aim(offset+10);
el("roll").onclick=()=>roll();
el("next").onclick=next;
el("replay").onclick=()=>roll(previous());
el("finish").onclick=finish;
el("toggle").onclick=()=>pause(!playback.paused);
el("clock").oninput=e=>{
    pause(true);
    playback.ms=+e.target.value;
    draw();
};
let drag=null;
el("lane").onpointerdown=e=>{
    if (view!=="aim" || !e.isPrimary || e.button!==0) return;
    el("lane").setPointerCapture(e.pointerId);
    drag=e.pointerId;
    aim(lane.aimAt(e.clientX));
};
el("lane").onpointermove=e=>{
    if (e.pointerId===drag) aim(lane.aimAt(e.clientX));
};
el("lane").onlostpointercapture=()=>{drag=null;};

function modal(id) {
    const dialog=el(id);
    const resume=playback && !playback.paused;
    pause(true);
    dialog.returnValue="cancel";
    dialog.onclose=()=>{
        if(dialog.returnValue==="reset") reset();
        else if(resume && !document.hidden) pause(false);
    };
    dialog.showModal();
}
el("help").onclick=()=>modal("guide");
el("reset").onclick=()=>games.length || playback ? modal("restart") : reset();

document.addEventListener("keydown",event=>{
    if (document.querySelector("dialog[open]") || event.metaKey || event.altKey || event.ctrlKey) return;
    const key=event.key;
    if (view==="aim" && ["ArrowLeft","ArrowRight"].includes(key)){
        aim(offset+(key==="ArrowLeft"?-1:1)*(event.shiftKey?50:10));
    } else if (key===" " && !event.target.matches("button:focus-visible")) {
        if(!event.repeat) {
            if (playback) pause(!playback.paused);
            else if (view==="result") next();
            else roll();
        }
    } else if (key.toLowerCase()==="r" && previous() && !playback) roll(previous());
    else if (key==="?" && !event.repeat) modal("guide");
    else return;
    event.preventDefault();
});
document.addEventListener("visibilitychange",()=>{if(document.hidden)pause(true);});
function resize() { lane.resize(); draw(); }
window.addEventListener("resize",resize);
lane.resize();
switchTo("aim");
(async function load() {
    const data=el("wasm").textContent.trim();
    const bytes=Uint8Array.fromBase64 ? Uint8Array.fromBase64(data) :
        Uint8Array.from(atob(data),c=>c.charCodeAt(0));
    const {instance}=await WebAssembly.instantiate(bytes);
    sim=instance.exports;
    el("roll").disabled=false;
})().catch(error=>{
    el("status").className="error";
    el("status").textContent="Unable to load the simulation. Open this file in a browser with WebAssembly enabled.";
    console.error(error);
});
