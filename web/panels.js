// The runtime's menus use ordinary HTML controls, so they also work with
// a keyboard and assistive technology. Only the game world is drawn by GL.
const $=id=>document.getElementById(id);
const QUALITY=["Low","Medium","High","Ultra"];
const VIEWS=[0,1,2,
// @if indirect
    3,4,
// @end
    5,
// @if shadows
    6,
// @end
    7];
const DEBUG_MODES=["Lit","Albedo","Normals","Ambient occlusion","Indirect light","Depth","Sun visibility","Roughness & metal"];
// @if catalog
const LEVELS=[
    ["Sunken Relay","Collect three power cells and reach the gate."],
    ["Red Canyon","Cross the canyon and power the gate with five cells."],
    ["Physics Range","Throw balls at all five glowing targets."],
    ["Aurora Run","Fly through 15 rings in order and reach the summit gate."]
];
const LEVEL_WINS=["Relay online","Canyon crossed","All targets hit","Circuit complete"];
const PRESETS=[0,1,2,4];
// @else
const LEVELS=[["Custom world","Explore the world."]];
const LEVEL_WINS=["Challenge complete"];
// @end
const ICONS={
    play:'<path fill="currentColor" d="M5 4Q5 1 8 3L20 11Q21 12 20 13L8 21Q5 23 5 20Z"/>',
    pause:'<path stroke-width="4" d="M7.5 5v14m9-14v14"/>',
    flight:'<path d="M21 3 3 10.1l7.8 2.9L14 21zM21 3 10.8 13"/>',
// @if audio
    mute:'<path d="M3 9h4l5-4v14l-5-4H3zM16 10l5 5m0-5-5 5"/>',
    volume:'<path d="M2 9h4l5-4v14l-5-4H2zm13-1a6 6 0 0 1 0 8m3-11a10 10 0 0 1 0 14"/>',
// @end
    keys:'<rect x="1.5" y="5" width="21" height="14" rx="2.5"/><path d="M5 9h.1m3.3 0h.1m3.4 0h.1m3.4 0h.1m3.3 0h.1M5 12h.1m3.3 0h.1m3.4 0h.1m3.4 0h.1m3.3 0h.1M8 15.3h8"/>',
    settings:'<circle cx="12" cy="12" r="3.3"/><path d="m9.5 4 .8-2h3.4l.8 2 2.1 1.2 2.1-.3 1.8 3-1.4 1.8v4.6l1.4 1.8-1.8 3-2.1-.3-2.1 1.2-.8 2h-3.4l-.8-2-2.1-1.2-2.1.3-1.8-3 1.4-1.8V9.7L3.5 8l1.8-3.1 2.1.3z"/>',
    camera:'<path d="M8 7l1.6-2.5h4.8L16 7h3.5a2 2 0 0 1 2 2v8.5a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2V9a2 2 0 0 1 2-2z"/><circle cx="12" cy="13" r="3.7"/>',
    expand:'<path d="M8.5 4H4v4.5M15.5 4H20v4.5m0 7V20h-4.5m-7 0H4v-4.5"/>',
    shrink:'<path d="M4 8.5h4.5V4m7 0v4.5H20m0 7h-4.5V20m-7 0v-4.5H4"/>',
    close:'<path d="m5 5 14 14m0-14L5 19"/>',
    ball:'<circle cx="14" cy="10" r="7"/><path d="M2 16l2.5-2.5M8 22l2.5-2.5M3 21l4-4"/>',
    up:'<path d="m5 12 7-7 7 7m-7-7v15"/>',
    down:'<path d="m5 12 7 7 7-7m-7 7V4"/>',
    charge:'<path d="m12 1 9 11-9 11L3 12z"/><path fill="currentColor" d="m12 7 4 5-4 5-4-5z"/>',
    target:'<circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="5"/><circle cx="12" cy="12" r="1" fill="currentColor"/>',
    check:'<path stroke-width="2.45" d="M3 12l6 6L21 6"/>',
    speed:'<path d="M3 18a10 10 0 1 1 18 0H3ZM12 14l5-6"/><circle cx="12" cy="14" r="1"/>',
    retry:'<path d="M4 4v6h6M4 10a8.6 8.6 0 1 1 .8 6"/>',
    download:'<path d="M12 3v12m-5-5 5 5 5-5M4 16v4h16v-4"/>',
    boost:'<path d="m6 11 6-6 6 6M6 19l6-6 6 6"/>',
    activate:'<path d="M12 2v10M7 5a9 9 0 1 0 10 0"/>',
    worlds:'<path d="m1 19 8-14 5 9 3.5-5L23 19H1Zm5-9 3 2 2.5-2"/>'
};
function icon(key) {
    return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">'+ICONS[key]+'</svg>';
}
function setIcon(button,key,description) {
    button.dataset.icon=key;
    button.innerHTML=icon(key);
    if(description) {
        button.setAttribute("aria-label",description);
        button.title=description;
    }
}
function node(tag,parent,text,className){
    const e=document.createElement(tag);
    if(className)e.className=className;
    if(text!=null)e.textContent=text;
    parent.append(e);
    return e;
}
function metric(container,key,value){
    const row=node("div",container,null,"metric");
    node("dt",row,key);
    return node("dd",row,value);
}
function download(file,blob) {
    const link=document.createElement("a");
    link.href=URL.createObjectURL(blob);
    link.download=file;
    document.body.append(link);
    link.click();
    link.remove();
    setTimeout(()=>URL.revokeObjectURL(link.href),30000);
}
function action(parent,label,glyph,method,style="glass"){
    const button=node("button",parent,null,"button "+style);
    if(glyph)button.innerHTML=icon(glyph);
    node("span",button,label);
    button.onclick=method;
    return button;
}
function control(label,type,value,update,opts){
    const row=node("label",$("panel"),null,"row");
    node("span",row,label);
    const input=node(type==="select"?"select":"input",row);
    input.setAttribute("aria-label",label);
    if(type==="checkbox"){
        input.type=type;
        input.checked=value;
        input.onchange=()=>update(input.checked);
    }else if(type==="select"){
        opts.forEach((v,i)=>input.add(new Option(v,String(i))));
        input.value=value;
        input.onchange=()=>update(Number(input.value));
    }else{
        const [min,max,step,fmt=String]=opts;
        Object.assign(input,{type:"range",min,max,step,value});
        const out=node("output",row,fmt(Number(value)));
        input.oninput=()=>{
            out.textContent=fmt(Number(input.value));
            update(Number(input.value));
        };
    }
    return input;
}
function settingsPanel(app) {
    const e=app.engine, p=$("panel");
    const title=text=>node("h3",p,text);
    const setting=(label,type,value,fn,opts)=>control(label,type,value,v=>{fn(v);app.savePrefs();},opts);
    const vec=(name,index,min,max,step,fmt=x=>x.toFixed(2))=>{
        control(name,"range",e.settings[index],v=>{e.settings[index]=v;e.updateSettings();},[min,max,step,fmt]);
    };
    const degrees=x=>Math.round(x)+"°";
    title("Graphics quality");
    const segment=node("div",p,null,"segment");
    QUALITY.forEach((name,i)=>{
        const btn=node("button",segment,name);
        btn.setAttribute("aria-pressed",e.quality===i);
        btn.onclick=()=>{
            app.setQuality(i);
            for(const b of segment.children)b.setAttribute("aria-pressed",b===btn);
        };
    });
    const auto=setting("Adaptive resolution","checkbox",app.auto,v=>{
        app.auto=v;
        if(!v)e.resolution=app.scale;
        app.resetMeter();
    });
    const scale=setting("Render scale","range",Math.round(app.scale*100),v=>{
        e.resolution=app.scale=v/100;
        auto.checked=app.auto=false;
        app.resetMeter();
    },[35,100,5,x=>x+"%"]);
    scale.title="Set a fixed internal resolution";
// @if taa
    setting("Temporal anti-aliasing","checkbox",e.taa,v=>{e.taa=v;e.reset=true;});
// @end
    control("Render view","select",VIEWS.indexOf(e.debug),v=>{e.debug=VIEWS[v];e.reset=true;},VIEWS.map(id=>DEBUG_MODES[id]));
    if(app.state==="menu")action(p,"Run benchmark","speed",()=>app.startBenchmark());
    title("Player");
    setting("Field of view","range",app.fov,v=>{app.fov=v;e.reset=true;},[50,100,1,degrees]);
    setting("Look sensitivity","range",app.controls.sensitivity,v=>app.controls.sensitivity=v,[0.25,3,0.05,x=>x.toFixed(2)]);
    setting("Invert vertical look","checkbox",app.controls.invert,v=>app.controls.invert=v);
// @if audio
    const sound=control("Sound","checkbox",app.sound.enabled,async()=>{
        await app.toggleSound();
        sound.checked=app.sound.enabled;
    });
// @end
    title("Accessibility");
    setting("Motion","select",app.motion,v=>{app.motion=v;app.applyMotion();},["System","Reduced","Full"]);
    setting("High contrast","checkbox",app.highContrast,v=>{app.highContrast=v;app.applyMotion();});
    action(p,"Configure keys","keys",()=>app.openPanel("bindings"));
    title("Lighting");
    vec("Sun direction",2,-180,180,1,degrees);
    vec("Sun height",3,-12,86,1,degrees);
    vec("Sun intensity",4,0,14,0.1,x=>x.toFixed(1));
    vec("Exposure",12,-3,3,0.05,x=>x.toFixed(2));
// @if indirect
    vec("Ambient occlusion",17,0,2,0.05);
    vec("Indirect light",18,0,2,0.05);
// @end
// @if volumetrics
    vec("Light shafts",19,0,1.5,0.01);
// @end
    vec("Haze",7,0,0.018,0.0001,x=>Math.round(x*10000)/10+"‰");
// @if water
    if(e.settings[38])vec("Waves",10,0,2,0.01);
// @end
    vec("Wind",11,0,2,0.01);
// @if particles
    if(e.quality>0)vec("Airborne dust",39,0,1.5,0.01);
// @end
    title("Lens");
// @if bloom
    vec("Bloom",15,0,1.5,0.01);
// @end
    vec("Saturation",14,0,1.8,0.01);
    vec("Contrast",13,0.6,1.6,0.01);
    vec("Sharpening",31,0,1,0.01);
    vec("Aperture",36,0,10,0.1,x=>x?x.toFixed(1):"Off");
    vec("Focus distance",35,1,120,1,x=>x+" m");
    action(p,"Reset settings","retry",()=>{
        app.defaults();
        e.settings=app.initial.slice();
        e.updateSettings();
        app.savePrefs();
        app.openPanel("settings");
    });
}
function bindingsPanel(app) {
    const p=$("panel"), c=app.controls, map=c.keymap;
    node("p",p,"Choose an action and press a key. Assigning a key already in use swaps the actions. Escape cancels.");
    const status=node("p",p,"","binding-status");
    status.setAttribute("role","status");
    const rows=[];
    function draw(){
        for(const [id,label,button] of rows){
            const name=map.name(id);
            button.textContent=name;
            button.setAttribute("aria-label",label+", "+name+". Change key");
            button.setAttribute("aria-pressed","false");
        }
    }
    for(const [id,label] of COMMANDS){
        const row=node("div",p,null,"row binding");
        node("span",row,label);
        const button=node("button",row);
        button.dataset.command=id;
        rows.push([id,label,button]);
        button.onclick=()=>{
            c.capturing?.(null);
            c.clear();
            status.textContent="Press a key for "+label.toLowerCase()+".";
            button.textContent="Press a key";
            button.setAttribute("aria-pressed","true");
            button.setAttribute("aria-label",status.textContent);
            c.capturing=code=>{
                if(code&&!map.assign(id,code)){
                    status.textContent="Reserved shortcut. Try another letter, number, arrow, Shift or Space.";
                    return;
                }
                c.capturing=null;
                draw();
                if(code){
                    app.savePrefs();
                    status.textContent=label+" uses "+map.name(id)+".";
                }else status.textContent="Change cancelled.";
            };
        };
        button.onblur=()=>c.capturing?.(null);
    }
    draw();
    action(p,"Reset keys","retry",()=>{
        map.reset(); draw(); app.savePrefs(); status.textContent="Original keys restored.";
    });
    action(p,"Done",null,()=>app.closePanel(),"primary");
}
function controlsPanel(app){
    const p=$("panel");
    const keys=(action,...codes)=>{
        const row=node("div",p,null,"row");
        node("span",row,action);
        const box=node("div",row,null,"keygroup");
        codes.forEach(k=>node("kbd",box,k));
    };
    const name=code=>app.controls.keymap.name(code);
    action(p,"Configure keys","keys",()=>app.openPanel("bindings"));
    keys("Move",...["KeyW","KeyA","KeyS","KeyD"].map(name));
    const look=["ArrowUp","ArrowLeft","ArrowDown","ArrowRight"].map(name);
    keys("Look around","Mouse",...(look.join("")==="UpLeftDownRight"?["Arrows"]:look));
    keys(app.level===3?"Boost":"Sprint",name("ShiftLeft"));
    keys(app.level===3?"Ascend":"Jump or swim up",name("Space"));
    if(app.level!==3)keys("Throw a ball","Click",name("KeyX"));
    if(!app.engine.stats[63])keys("Toggle flight",name("KeyF"));
    keys("Fly up or down",name("KeyE"),name("KeyQ"));
    if(app.custom)keys("Activate switch",name("KeyE"));
    keys(app.level===3?"Return to checkpoint":"Respawn",name("KeyR"));
    keys("Pause","Esc","P");
    keys("Performance","Tab");
// @if audio
    keys("Toggle sound","M");
// @end
    keys("Save screenshot","K");
    keys("Quality or render view","G","V");
    if(app.level===2)keys("Reset completed targets",name("KeyE"));
    node("p",p,"On a touch screen, use the left pad to move and swipe to look. A standard gamepad uses the sticks, A to jump, the right trigger to throw and Y for flight.");
    action(p,"Done",null,()=>app.closePanel(),"primary");
}
function pausePanel(app){
    const p=$("panel");
    node("p",p,LEVELS[app.level][0]+"  ·  "+clockText(app.engine.stats[53]));
    action(p,"Resume","play",()=>app.resume(),"primary");
    const group=node("div",p,null,"split-actions");
    action(group,"Controls","keys",()=>app.openPanel("controls"));
    action(group,"Settings","settings",()=>app.openPanel("settings"));
// @if checkpoint
    const saves=node("div",p,null,"split-actions");
    action(saves,"Save game","download",()=>{
        try{
            const data=app.engine.saveCheckpoint(app.saveData);
            const name=LEVELS[app.level][0].replace(/[^a-z0-9_-]+/gi,"-");
            download((name||"Game")+".scsave",new Blob([data],{type:"application/octet-stream"}));
        }catch(error){app.notice(error.message);}
    });
    action(saves,"Load save",null,()=>{
        const file=document.createElement("input");
        file.type="file";
        file.accept=".scsave";
        file.onchange=async()=>{
            const entry=file.files[0];
            if(!entry)return;
            try{
                if(entry.size>33554432)throw new Error("Save file exceeds 32 MiB.");
                const data=await entry.arrayBuffer();
                if(!saves.isConnected||app.panel!=="pause")return;
                app.saveData=app.engine.loadCheckpoint(data);
                app.assisted=true;
                app.objectiveKey=null;
                app.wasFlying=undefined;
                app.winAt=0;
                app.won=!!app.engine.stats[50];
                app.resume();
                app.notice("Game restored");
            }catch(error){app.notice(error.message);}
        };
        file.click();
    });
// @end
    if(!app.engine.stats[63])action(p,app.engine.stats[55]?"Return to ground":"Free flight","flight",()=>{
        app.resume();
        app.engine.input[9]=1;
    });
    action(p,"Restart","retry",()=>app.enter(app.beganFlying));
    action(p,app.custom?"Main menu":"Choose world","worlds",()=>app.home(),"quiet");
}
function clockText(seconds){
    return Math.floor(seconds/60)+":"+String(Math.floor(seconds%60)).padStart(2,"0");
}
function raceTime(seconds){
    const t=Math.floor(seconds*100+0.001);
    return clockText(Math.floor(t/100))+"."+String(t%100).padStart(2,"0");
}
function finishPanel(app){
    const p=$("panel"),s=app.engine.stats;
    const records=node("dl",p);
    metric(records,app.level===2?"Targets hit":s[63]?"Checkpoints":"Power cells",s[48]+" / "+s[49]);
    metric(records,"Time",raceTime(s[53]));
    if(app.bests[app.level])metric(records,"Personal best",raceTime(app.bests[app.level]));
    if(s[54])metric(records,"Throws",s[54]);
    if(app.newBest)node("p",p,"New personal best in "+LEVELS[app.level][0]+".");
    const next=(app.level+1)%LEVELS.length;
    if(app.custom)action(p,"Play again","play",()=>app.enter(false),"primary");
    else action(p,"Play "+LEVELS[next][0],"play",()=>{app.home();app.switchLevel(next);app.enter(false);},"primary");
    action(p,"Keep exploring","flight",()=>app.resume());
    const group=node("div",p,null,"split-actions");
    if(!app.custom)action(group,"Restart","retry",()=>app.enter(false));
    action(group,app.custom?"Main menu":"Choose world","worlds",()=>app.home(),"quiet");
}
function benchmarkPanel(app) {
    const p=$("panel"),r=app.result;
    node("p",p,r.world+"  ·  "+r.quality+"  ·  "+r.resolution);
    const rows=node("dl",p);
    metric(rows,"Average frame rate",r.fps.toFixed(1)+" FPS");
    metric(rows,"Median frame",r.medianMs.toFixed(2)+" ms");
    metric(rows,"95th percentile",r.p95Ms.toFixed(2)+" ms");
    metric(rows,"CPU submission",r.cpuMs.toFixed(2)+" ms");
    if(r.gpuMs!==null)metric(rows,"GPU sample",r.gpuMs.toFixed(2)+" ms");
    metric(rows,"Frames",r.frames);
    node("p",p,"This measures the camera orbit at a fixed render scale. The browser’s refresh rate can limit the result.");
    action(p,"Save results","download",()=>download("schwartz-benchmark.json",new Blob([JSON.stringify(r,null,2)],{type:"application/json"})),"primary");
    const group=node("div",p,null,"split-actions");
    action(group,"Run again","retry",()=>app.startBenchmark());
    action(group,"Done",null,()=>app.closePanel());
}
const appTitle=(app,title)=>app.custom?"Challenge complete":title;
class Panels {
    constructor(){
        this.panel=null;
        document.querySelectorAll("[data-icon]").forEach(b=>setIcon(b,b.dataset.icon));
        $("close").onclick=$("backdrop").onclick=()=>this.closePanel();
    }
    openPanel(name) {
        this.controls.capturing?.(null);
        if(!this.panel)this.returnFocus=document.activeElement;
        if(name==="bindings")this.bindingOrigin=this.panel;
        for(const id of ["bar","menu","hud","stats","bench","view"])$(id).inert=true;
        this.panel=document.body.dataset.panel=name;
        const names={bindings:"Keyboard",controls:"Controls",settings:"Settings",pause:"Paused",finish:appTitle(this,LEVEL_WINS[this.level]),results:"Benchmark results"};
        $("dialog-title").textContent=names[name];
        $("panel").replaceChildren();
        ({bindings:bindingsPanel,settings:settingsPanel,controls:controlsPanel,pause:pausePanel,finish:finishPanel,results:benchmarkPanel})[name](this);
        $("dialog").hidden=$("backdrop").hidden=false;
        $("dialog").scrollTop=0;
        $("stats").hidden=true;
        const first=["pause","finish"].includes(name)?$("panel").querySelector("button"):$("close");
        first.focus({preventScroll:true});
    }
    dismiss() {
        this.controls.capturing?.(null);
        for(const id of ["bar","menu","hud","stats","bench","view"])$(id).inert=false;
        this.panel=null;
        delete document.body.dataset.panel;
        $("dialog").hidden=$("backdrop").hidden=true;
        $("stats").hidden=!this.showStats;
        if(this.returnFocus?.isConnected)this.returnFocus.focus({preventScroll:true});
        this.returnFocus=null;
    }
    closePanel(){
        if(this.panel==="bindings"){
            this.openPanel(this.bindingOrigin||"controls");
            const back=Array.from($("panel").querySelectorAll("button")).find(b=>b.textContent==="Configure keys");
            back?.focus();
            return;
        }
        if(this.panel==="pause" || this.panel==="finish")this.resume();
        else if(this.state==="paused")this.openPanel("pause");
        else this.dismiss();
    }
    trapFocus(event){
        const nodes=$("dialog").querySelectorAll("button,input,select");
        const i=event.shiftKey?0:nodes.length-1;
        if(nodes[i]===document.activeElement){
            event.preventDefault();
            nodes[nodes.length-1-i].focus();
        }
    }
}
