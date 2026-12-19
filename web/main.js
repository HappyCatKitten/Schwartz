const PROJECT=JSON.parse($("project").textContent);
const PREFS="schwartz.preferences.v1."+(PROJECT?.title??"built-ins");
const clamp=(x,lo,hi)=>Math.max(lo,Math.min(x,hi));
function mean(a) { return a.reduce((x,y)=>x+y,0)/a.length; }
function quantile(sorted,q) { return sorted[Math.ceil(sorted.length*q)-1]; }
function plot(canvas,history,large) {
    const g=canvas.getContext("2d");
    const {width:w,height:h}=canvas;
    g.clearRect(0,0,w,h);
    const step=large?3:4;
    const points=history.slice(-Math.floor(w/step));
    const max=Math.max(22,Math.min(200,mean(points)*1.8));
    const y=v=>h-3-clamp(v/max,0,1)*(h-8);
    if(large){
        g.fillStyle="#ffffff24";
        for(const ms of [16.67,33.33,66.67])if(ms<max)g.fillRect(0,y(ms),w,1);
    }
    const offset=w-(points.length-1)*step;
    g.beginPath();
    points.forEach((v,i)=>g.lineTo(offset+i*step,y(v)));
    g.lineJoin="round";
    g.lineWidth=large?2.7:2.4;
    g.strokeStyle=large?"#ffb254":"#fff";
    g.stroke();
    g.lineTo(w,h);
    g.lineTo(offset,h);
    g.closePath();
    g.fillStyle=large?"#ffb25415":"#ffffff25";
    g.fill();
}
class PlayerApp extends Panels {
    constructor(engine){
        super();
        this.engine=engine;
        this.level=0;
        this.custom=!!PROJECT;
        if(PROJECT) {
            LEVELS[0]=[PROJECT.title,PROJECT.objective];
            $("scene-title").textContent=PROJECT.title;
            $("description").textContent=PROJECT.objective;
            document.title=PROJECT.title+" · Schwartz Engine";
// @if catalog
            $("worlds").hidden=true;
// @end
        }
        this.initial=engine.settings.slice();
        this.baseCamera=engine.camera.slice();
        this.state="menu";
        this.showStats=false;
        this.controls=new Controls(this);
        this.motionQuery=matchMedia("(prefers-reduced-motion: reduce)");
        this.motionQuery.addEventListener("change",()=>this.applyMotion());
// @if audio
        this.sound=new Sound(engine);
// @end
        this.history=[];
        this.fields=[];
        this.result=null;
        this.bests=Array(LEVELS.length).fill(0);
        this.lastTime=performance.now();
        this.defaults();
        this.readPrefs();
        this.applyMotion();
        this.bind();
        this.resetMeter();
    }
    defaults(){
        const e=this.engine;
        const software=/swiftshader|llvmpipe|software renderer/i.test(e.device.name);
        e.quality=software?0:this.controls.touch?1:2;
        e.debug=0;
// @if taa
        e.taa=true;
// @else
        e.taa=false;
// @end
        e.reset=true;
        this.auto=true;
        const pixels=window.innerWidth*window.innerHeight*devicePixelRatio**2;
        const budget=software?310000:this.controls.touch?820000:2050000;
        e.resolution=this.scale=clamp(Math.round(Math.sqrt(budget/pixels)*20)/20,0.35,1);
        this.fov=68;
        this.controls.sensitivity=1;
        this.controls.invert=false;
        this.controls.keymap.reset();
        this.motion=0;
        this.highContrast=false;
        this.applyMotion();
    }
    applyMotion(){
        this.reduced=this.motion===1||(this.motion===0&&this.motionQuery.matches);
        document.body.classList.toggle("reduced-motion",this.reduced);
        document.body.classList.toggle("high-contrast",this.highContrast);
        this.engine.setReducedMotion(this.reduced);
        this.engine.reset=true;
    }
    readPrefs(){
        try{
            const p=JSON.parse(localStorage.getItem(PREFS));
            if(!p)return;
            if(Number.isInteger(p.quality)&&p.quality>=0&&p.quality<=3)this.engine.quality=p.quality;
            this.auto=p.auto!==false;
            if(!this.auto&&Number.isFinite(p.scale))this.engine.resolution=this.scale=clamp(p.scale,0.35,1);
// @if taa
            this.engine.taa=p.taa!==false;
// @end
            if(Number.isFinite(p.fov))this.fov=clamp(p.fov,50,100);
            if(Number.isFinite(p.sensitivity))this.controls.sensitivity=clamp(p.sensitivity,0.25,3);
            this.controls.invert=p.invert===true;
            this.controls.keymap.load(p.keys);
            if([0,1,2].includes(p.motion))this.motion=p.motion;
            this.highContrast=p.highContrast===true;
            if(Array.isArray(p.bests))this.bests=this.bests.map((_,i)=>Number.isFinite(p.bests[i])&&p.bests[i]>0?p.bests[i]:0);
        }catch{/* Local storage may be disabled for file URLs. */}
    }
    savePrefs(){
        try{
            localStorage.setItem(PREFS,JSON.stringify({
                keys:this.controls.keymap.keys,motion:this.motion,highContrast:this.highContrast,
                quality:this.engine.quality,auto:this.auto,scale:this.scale,taa:this.engine.taa,
                fov:this.fov,sensitivity:this.controls.sensitivity,invert:this.controls.invert,bests:this.bests
            }));
        }catch{}
    }
    bind(){
        $("home").onclick=()=>this.switchLevel(0,true);
        $("play").onclick=()=>this.enter(false);
        $("fly").onclick=()=>this.enter(true);
        $("settings").onclick=()=>this.openPanel("settings");
        $("help").onclick=()=>this.openPanel("controls");
        $("pause").onclick=()=>this.pause();
// @if audio
        $("sound").onclick=()=>this.toggleSound();
// @end
        $("capture").onclick=()=>this.capture();
        $("fps").onclick=$("dismiss-stats").onclick=()=>this.toggleStats();
// @if profiling
        $("save-profile").onclick=()=>{
            const data=this.engine.profileReport();
            if(!data?.frames)return;
            download("schwartz-profile.json",new Blob([JSON.stringify(data,null,2)],{type:"application/json"}));
            this.notice("Saved "+data.frames+" frames");
        };
// @end
        $("cancel").onclick=()=>this.cancelBenchmark();
        $("fullscreen").onclick=async()=>{
            try{
                if(document.fullscreenElement)await document.exitFullscreen();
                else await document.documentElement.requestFullscreen();
            }catch{this.notice("Fullscreen is unavailable in this browser.");}
        };
        if(!document.fullscreenEnabled)$("fullscreen").hidden=true;
        document.addEventListener("fullscreenchange",()=>{
            const full=!!document.fullscreenElement;
            setIcon($("fullscreen"),full?"shrink":"expand",full?"Exit fullscreen":"Enter fullscreen");
        });
        document.querySelectorAll("[data-level]").forEach(b=>b.onclick=()=>this.switchLevel(Number(b.dataset.level)));
        this.engine.canvas.addEventListener("webglcontextlost",event=>{
            event.preventDefault();
            this.lost=true;
            fatal(new Error("Graphics context lost. Waiting for the browser to restore it…"));
        });
        this.engine.canvas.addEventListener("webglcontextrestored",()=>location.reload());
// @if webgpu
        const backend=metric($("numbers"),"Renderer",this.engine.backend==="webgpu"?"WebGPU":"WebGL 2");
        backend.title=this.engine.fallbackReason??this.engine.device.name;
// @end
        for(const name of ["Frame rate","Frame time","CPU submission","GPU sample","Draw calls","Primary triangles","Render passes","Resolution","Wasm memory"]){
            this.fields.push(metric($("numbers"),name,"—"));
        }
    }
    notice(message){
        const b=$("notice");
        b.textContent=message;
        b.hidden=false;
        clearTimeout(this.noticeTimer);
        this.noticeTimer=setTimeout(()=>b.hidden=true,2250);
    }
    toast(message,seconds=1.6){
        $("toast").textContent=message;
        $("toast").hidden=false;
        this.toastUntil=performance.now()+seconds*1000;
    }
// @if audio
    async toggleSound(){
        try{
            await this.sound.toggle();
            const on=this.sound.enabled;
            setIcon($("sound"),on?"volume":"mute",on?"Mute sound (M)":"Enable sound (M)");
            if(this.state==="play")this.notice(on?"Sound on":"Sound off");
        }catch{this.notice("Audio is unavailable in this browser.");}
    }
// @end
    setQuality(id){
        this.engine.quality=id;
        this.engine.reset=true;
        this.resetMeter();
        this.savePrefs();
    }
    capture(){
        if(this.state==="benchmark")return;
        this.engine.draw(0);
        const title=LEVELS[this.level][0].toLowerCase().replaceAll(" ","-");
        this.engine.canvas.toBlob(blob=>{
            if(!blob){this.notice("Couldn’t save the image.");return;}
            download("schwartz-"+title+".png",blob);
            this.notice("Screenshot saved");
        },"image/png");
    }
    resetMeter(){
        this.history.length=0;
        this.lastSample=0;
        this.tuneTime=performance.now()+2200;
        this.ignore=5;
        this.lastTime=performance.now();
        $("rate").textContent="—";
    }
// @if profiling
    syncProfile(){
        if(this.showStats||this.benchmark){
            if(!this.engine.profiler){
                this.engine.startProfile();
                this.recording=this.engine.profiler;
            }
        }else if(this.recording){
            if(this.engine.profiler===this.recording)this.engine.stopProfile();
            this.recording=null;
        }
    }
// @end
    toggleStats(){
        this.showStats=!this.showStats;
// @if profiling
        this.syncProfile();
        $("save-profile").disabled=true;
// @end
        $("stats").hidden=!this.showStats;
        $("fps").setAttribute("aria-expanded",this.showStats);
    }
    sample(now,dt){
        if(this.ignore>0){this.ignore--;return;}
        if(dt<=0||dt>2000)return;
        const a=this.history, e=this.engine, s=e.stats;
        a.push(dt);
        if(a.length>180)a.shift();
        if(now-this.lastSample<280)return;
        this.lastSample=now;
        const avg=mean(a.slice(-48));
        const fps=1000/avg;
        $("rate").textContent=Math.round(fps);
        if(this.state==="menu")plot($("spark"),a,false);
        if(!$("stats").hidden) {
            plot($("plot"),a,true);
// @if profiling
            $("save-profile").disabled=!e.profiler?.seen;
// @end
            const values=[fps.toFixed(1),avg.toFixed(1)+" ms",e.cpuMs.toFixed(1)+" ms",
                e.device.gpuMs===null?"Unavailable":e.device.gpuMs.toFixed(1)+" ms",
                String(s[0]),s[4].toLocaleString("en-US"),String(s[5]),s[6]+" × "+s[7],
                (e.api.memory.buffer.byteLength/(1024*1024)).toFixed(1)+" MiB"];
            this.fields.forEach((v,i)=>v.textContent=values[i]);
        }
        // Long, asymmetric thresholds keep display-rate jitter from resizing
        // every few frames. Benchmark mode always uses a fixed resolution.
        if(this.auto&&!this.panel&&this.state!=="benchmark"&&now>this.tuneTime&&a.length>=18){
            const ms=mean(a.slice(-60));
            let next=e.resolution;
            if(ms>25)next-=ms>48?0.2:0.1;
            else if(ms<17.5)next+=0.05;
            next=clamp(Math.round(next*20)/20,0.35,this.scale);
            if(next!==e.resolution){
                e.resolution=next;
                e.reset=true;
                this.ignore=4;
                a.length=0;
            }
            this.tuneTime=now+(ms<17.5?5900:2900);
        }
    }
    setState(next){
        this.state=document.body.dataset.state=next;
        $("hud").hidden=next!=="play";
        $("bench").hidden=next!=="benchmark";
// @if audio
        this.sound.paused=next==="paused";
// @end
        if(next!=="play"&&this.controls.locked)document.exitPointerLock();
        this.lastTime=performance.now();
    }
    switchLevel(i,force=false){
// @if catalog
        if(this.custom || !Number.isInteger(i) || i<0 || i>=LEVELS.length)return;
        if(i===this.level&&!force)return;
        this.level=i;
        this.engine.preset(PRESETS[i]);
        this.initial=this.engine.settings.slice();
        this.baseCamera=this.engine.camera.slice();
        $("scene-title").textContent=LEVELS[i][0];
        $("description").textContent=LEVELS[i][1];
        for(const btn of document.querySelectorAll("[data-level]"))btn.setAttribute("aria-pressed",Number(btn.dataset.level)===i);
        this.menuCamera();
        this.resetMeter();
// @end
    }
    menuCamera(){
        const c=this.engine.camera;
        const ratio=this.engine.canvas.clientWidth/Math.max(1,this.engine.canvas.clientHeight);
        const portrait=clamp((1.22-ratio)/0.67,0,1);
        c[5]=this.baseCamera[5]+portrait*21;
        c[4]=this.baseCamera[4]-portrait*0.145;
        c[3]=this.baseCamera[3]-(this.level===0&&!this.custom?0.16:0)*portrait;
    }
    enter(fly){
        this.dismiss();
        this.beganFlying=fly;
        this.assisted=fly;
        this.winAt=0;
        this.won=false;
        this.objectiveKey=null;
        this.controls.clear();
// @if checkpoint
        this.saveData=undefined;
// @end
        this.engine.play(fly?2:1);
        this.engine.fov=this.fov;
        this.setState("play");
        this.engine.canvas.focus({preventScroll:true});
        this.controls.lock();
        this.raceHud(this.engine.stats);
        this.resetMeter();
        this.lastSwitch=performance.now();
        this.hints(!!this.engine.stats[55]);
        $("toast").hidden=true;
    }
    hints(fly){
        const name=k=>this.controls.keymap.name(k);
        const movement=["KeyW","KeyA","KeyS","KeyD"].map(name);
        const move=movement.join("")==="WASD"?"WASD":movement.join(" ");
        const choices=this.engine.stats[63]?[[move,"Fly"],[name("ShiftLeft"),"Boost"],[name("KeyR"),"Return"],["Esc","Pause"]]:fly?[[move,"Move"],[name("KeyQ")+" / "+name("KeyE"),"Height"],[name("KeyF"),"Land"],["Esc","Pause"]]:
            [[move,"Move"],[name("Space"),"Jump"],[name("KeyX"),"Throw"],["Esc","Pause"]];
        $("hints").replaceChildren();
        choices.forEach(([key,desc])=>{
            const el=node("span",$("hints"));
            node("kbd",el,key);
            el.append(desc);
        });
        $("hints").hidden=false;
        this.hintUntil=performance.now()+6800;
    }
    pause(){
        if(this.state!=="play")return;
        this.setState("paused");
        this.controls.clear();
        this.engine.play(3);
        this.openPanel("pause");
    }
    resume(){
        this.dismiss();
        this.objectiveKey=null;
        if(performance.now()<this.hintUntil)this.hints(!!this.engine.stats[55]);
        this.engine.play(4);
        this.setState("play");
        this.engine.canvas.focus({preventScroll:true});
        this.controls.lock();
    }
    home(){
        this.dismiss();
        this.controls.clear();
        this.engine.play(0);
        this.engine.fov=0;
        this.setState("menu");
        this.menuCamera();
        this.resetMeter();
    }
    raceHud(s){
        const enabled=!!s[63]&&!s[50];
        $("course").hidden=!enabled;
        if(!enabled)return;
        $("elapsed").textContent=raceTime(s[53]);
        $("speed").textContent=Math.round(s[58])+" m/s";
        const el=$("waypoint");
        const [x,y,d,angle]=this.engine.waypoint;
        el.hidden=d<5 && angle<0;
        el.style.left=50*(1+x)+"%";
        el.style.top=50*(1+y)+"%";
        el.classList.toggle("outside",angle>=0);
        el.firstElementChild.style.transform="rotate("+Math.max(0,angle)+"rad)";
        el.lastElementChild.textContent=Math.round(d)+" m";
    }
    hud(now){
        const s=this.engine.stats;
        const fly=!!s[55],running=!!s[50],range=this.level===2;
        const racing=!!s[63];
        this.raceHud(s);
        if(fly&&!racing)this.assisted=true;
        const key=[s[48],s[49],s[50],s[51],s[55],s[57]].join(".");
        if(this.objectiveKey!==key){
            const complete=s[48]===s[49];
            const el=$("objective");
            el.innerHTML=icon(running?"check":fly?"flight":range?"target":"charge");
            const explore=!s[61]&&!s[49];
            const label=running?"Challenge complete":racing?(complete?"Summit gate":"Checkpoints"):
                fly?"Free flight":s[51]?(this.controls.touch?"Activate switch":"Press "+this.controls.keymap.name("KeyE")+" to activate"):
                explore?"Explore":range?"Targets":complete?"Reach the gate":"Power cells";
            node("span",el,label);
            if((!fly||racing)&&!running&&!complete)node("strong",el,s[48]+" / "+s[49]);
            if(this.wasFlying!==fly){this.wasFlying=fly;this.hints(fly);}
            $("down").hidden=!fly;
            if(racing)setIcon($("throw"),"boost","Hold to boost");
            else if(s[51])setIcon($("throw"),"activate","Activate switch");
            else setIcon($("throw"),"ball","Throw");
            $("jump").setAttribute("aria-label",fly?"Ascend":"Jump");
            this.objectiveKey=key;
            if(s[57])this.toast("Jump to swim up");
            else if((s[52]&1)&&!running)this.toast(range?"Target hit":complete?"Gate powered":racing?"Checkpoint "+s[48]:"Power cell collected");
        }
        if(now>this.hintUntil)$("hints").hidden=true;
        if(now>this.toastUntil)$("toast").hidden=true;
        if(!running&&this.won){this.won=false;this.winAt=0;}
        if(running&&!this.won) {
            this.won=true;
            this.winAt=now+1200;
            this.newBest=!this.assisted&&(!this.bests[this.level]||s[53]<this.bests[this.level]);
            if(this.newBest){this.bests[this.level]=s[53];this.savePrefs();}
            this.toast(appTitle(this,LEVEL_WINS[this.level]));
        }
        if(this.winAt&&now>=this.winAt){
            this.winAt=0;
            this.pause();
            this.openPanel("finish");
        }
    }
    startBenchmark(){
        this.dismiss();
        this.setState("benchmark");
        this.resetMeter();
        this.benchmark={start:performance.now()+1200,ms:[],cpu:[],gpu:[],duration:12000};
// @if profiling
        this.syncProfile();
// @end
        this.engine.api.rewind_effects();
        this.engine.replay=0;
        this.engine.reset=true;
        $("bench-time").textContent="Warming up";
        $("progress").value=0;
    }
    measure(now){
        const b=this.benchmark, e=this.engine;
        const elapsed=now-b.start;
        if(elapsed<0)return;
        if(b.width!==undefined&&(e.canvas.width!==b.width||e.canvas.height!==b.height)){
            this.cancelBenchmark();
            this.notice("Benchmark cancelled after resize.");
            return;
        }
        b.width=e.canvas.width;b.height=e.canvas.height;
        if(b.previous!==undefined&&now>b.previous){
            b.ms.push(now-b.previous);
            b.cpu.push(e.cpuMs);
            if(e.device.gpuMs!==null&&b.lastGpu!==e.device.gpuMs)b.gpu.push(b.lastGpu=e.device.gpuMs);
        }
        b.previous=now;
        e.replay=$("progress").value=Math.min(1,elapsed/b.duration);
        $("bench-time").textContent=Math.ceil(Math.max(0,b.duration-elapsed)/1000)+" s";
        if(elapsed>=b.duration&&b.ms.length){
            const sorted=b.ms.slice().sort((a,b)=>a-b);
            this.result={
                world:LEVELS[this.level][0],quality:QUALITY[e.quality],view:DEBUG_MODES[e.debug],
                resolution:e.stats[6]+" × "+e.stats[7],renderScale:e.resolution,taa:e.taa,
                frames:b.ms.length,fps:1000/mean(b.ms),medianMs:quantile(sorted,0.5),p95Ms:quantile(sorted,0.95),
                cpuMs:mean(b.cpu),gpuMs:b.gpu.length?mean(b.gpu):null,device:e.device.name,
// @if webgpu
                backend:e.backend,fallback:e.fallbackReason,
// @end
                hdr:e.device.hdr,worldSettings:e.settings.slice(),frameIntervalsMs:b.ms
            };
            this.cancelBenchmark();
            this.openPanel("results");
        }
    }
    cancelBenchmark(){
        this.benchmark=null;
// @if profiling
        this.syncProfile();
// @end
        this.engine.replay=null;
        this.engine.reset=true;
        this.setState("menu");
        this.resetMeter();
    }
    run(){
        const frame=now=>{
            if(this.lost)return;
            try{
                const delay=now-this.lastTime;
                this.lastTime=now;
                const dt=clamp(delay/1000,0,0.125);
                this.engine.resize();
                if(this.state==="menu")this.menuCamera();
                if(this.state==="benchmark")this.measure(now);
                if(this.state==="paused"&&!this.engine.reset&&this.panel!=="settings"){
// @if audio
                    this.sound.pump();
// @end
                    requestAnimationFrame(frame);
                    return;
                }
                this.controls.sample(dt);
                this.engine.fov=this.fov;
                const freeze=this.state==="paused"||(this.state==="menu"&&this.reduced);
                this.engine.draw(freeze?0:dt);
                if(this.state==="play")this.hud(now);
// @if audio
                this.sound.pump();
// @end
                this.sample(now,delay);
                $("boot").hidden=true;
                requestAnimationFrame(frame);
            }catch(error){fatal(error);}
        };
        requestAnimationFrame(frame);
    }
}
function fatal(error){
    $("boot").hidden=false;
    $("boot").querySelector(".loader").hidden=true;
    $("loading-label").textContent=String(error);
// @if webgpu
    if(engine?.backend==="webgpu"){
        const retry=document.createElement("a");
        const url=new URL(location.href);
        url.searchParams.set("backend","webgl2");
        retry.href=url.href;
        retry.style.color="inherit";
        retry.textContent="Restart in WebGL 2";
        $("loading-label").append(document.createElement("br"),retry);
    }
// @end
    console.error(error);
}
let engine,app;
async function start(){
// @if webgpu
    const backend=new URLSearchParams(location.search).get("backend")==="webgl2"?"webgl2":"auto";
    engine=new Schwartz($("view"),{backend});
// @else
    engine=new Schwartz($("view"));
// @end
    await engine.init(PROJECT?3:0,null,PROJECT);
    engine.resize();
    app=new PlayerApp(engine);
    app.run();
}
start().catch(fatal);
