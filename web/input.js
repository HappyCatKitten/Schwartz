class Controls {
    constructor(app) {
        this.app=app;
        this.canvas=app.engine.canvas;
        this.keys=new Set();
        this.stick=[0,0];
        this.buttons=0;
        this.sensitivity=1;
        this.invert=false;
        this.padButtons=0;
        this.drag=null;
        this.lastPointer=null;
        this.pointerLockUnavailable=false;
        this.touch=matchMedia("(pointer:coarse)").matches;
        window.addEventListener("keydown",event=>this.key(event));
        window.addEventListener("keyup",event=>this.keys.delete(event.code));
        window.addEventListener("blur",()=>{this.clear();if(this.active)this.app.pause();});
        document.addEventListener("visibilitychange",()=>{
            if(document.hidden && this.active) this.app.pause();
            if(document.hidden && this.app.state==="benchmark") this.app.cancelBenchmark();
            this.app.lastTime=performance.now();
        });
        document.addEventListener("pointerlockchange",()=>{
            document.body.classList.toggle("locked",this.locked);
            if(this.hadLock && !this.locked && this.active) this.app.pause();
            this.hadLock=this.locked;
        });
        document.addEventListener("pointerlockerror",()=>this.fallback());
        this.canvas.addEventListener("pointerdown",event=>{
            if(!this.active)return;
            if(this.locked || event.button===2) {
                this.app.engine.input[7]=1;
                return;
            }
            this.canvas.setPointerCapture(event.pointerId);
            this.drag={id:event.pointerId,x:event.clientX,y:event.clientY,moved:false};
        });
        this.canvas.addEventListener("pointermove",event=>{
            if (!this.active || this.locked || this.drag?.id!==event.pointerId) return;
            const x=event.clientX-this.drag.x, y=event.clientY-this.drag.y;
            this.drag.x=event.clientX;
            this.drag.y=event.clientY;
            if(Math.abs(x)+Math.abs(y)>0) this.drag.moved=true;
            this.look(x,y,this.touch?1.52:1);
        });
        this.canvas.addEventListener("pointerup",event=>{
            if (this.drag?.id!==event.pointerId) return;
            if(this.active && !this.drag.moved) this.app.engine.input[7]=1;
            this.drag=null;
        });
        this.canvas.addEventListener("pointercancel",()=>{this.drag=null;});
        this.canvas.addEventListener("contextmenu",event=>event.preventDefault());
        document.addEventListener("mousemove",event=>{
            if(this.active && this.locked) this.look(event.movementX,event.movementY,1);
        });
        const pad=document.getElementById("pad");
        const movePad=event=>{
            if(!pad.hasPointerCapture(event.pointerId))return;
            const b=pad.getBoundingClientRect();
            const x=event.clientX-b.left-0.5*b.width;
            const y=event.clientY-b.top-0.5*b.height;
            const length=Math.max(32,Math.hypot(x,y));
            this.stick=[x/length,-y/length];
            pad.firstElementChild.style.transform="translate("+(32*x/length)+"px,"+(32*y/length)+"px)";
        };
        pad.onpointerdown=event=>{pad.setPointerCapture(event.pointerId);movePad(event);};
        pad.onpointermove=movePad;
        pad.onlostpointercapture=()=>{this.stick=[0,0];pad.firstElementChild.style.transform="";};
        for(const [id,button] of [["jump",1],["throw",2],["down",4]]) {
            const node=document.getElementById(id);
            node.onpointerdown=event=>{
                node.setPointerCapture(event.pointerId);
                this.buttons|=button;
                if(button===1) this.app.engine.input[6]=1;
                if(button===2) {
                    const e=this.app.engine;
                    if(e.stats[63])e.input[5]=1;
                    else e.input[e.stats[51]?8:7]=1;
                }
            };
            node.onlostpointercapture=()=>this.buttons&=~button;
        }
    }
    get active(){return this.app.state==="play" && !this.app.panel;}
    get locked(){return document.pointerLockElement===this.canvas;}
    clear(){
        this.keys.clear();
        this.buttons=0;
        this.drag=null;
        this.stick=[0,0];
        this.app.engine.input.fill(0,6);
    }
    fallback() {
        this.pointerLockUnavailable=true;
        if(this.active)this.app.notice(this.app.engine.stats[63]?"Drag to steer. Hold W to fly.":"Drag to look around. Click to throw.");
    }
    lock() {
        if(this.touch || this.pointerLockUnavailable || !this.canvas.requestPointerLock)return;
        try {
            const op=this.canvas.requestPointerLock();
            if(op?.catch) op.catch(()=>this.fallback());
        } catch {this.fallback();}
    }
    look(dx,dy,scale) {
        const input=this.app.engine.input;
        const k=scale*0.0024*this.sensitivity;
        input[3]+=dx*k;
        input[4]=Math.max(-1.555,Math.min(1.555,input[4]+dy*k*(this.invert?1:-1)));
    }
    key(event) {
        if(event.metaKey || event.ctrlKey || event.altKey || event.repeat)return;
        const app=this.app;
        const code=event.code;
        if(code==="Escape"){
            if(app.panel)app.closePanel();
            else if(app.state==="benchmark") app.cancelBenchmark();
            else if(this.active)app.pause();
            else if(app.state==="paused")app.resume();
            return;
        }
        if(app.panel) {
            if(code==="Tab")app.trapFocus(event);
            if(code==="KeyP"&&app.panel==="pause"){event.preventDefault();app.resume();}
            return;
        }
        if(code==="Tab" && this.active){event.preventDefault();app.toggleStats();return;}
        if(["INPUT","SELECT","TEXTAREA"].includes(event.target?.tagName))return;
// @if audio
        if(code==="KeyM")app.toggleSound();
// @end
        if(code==="KeyK")app.capture();
        if(code==="KeyH" && app.state==="menu")app.openPanel("controls");
        if(code==="Backquote")app.toggleStats();
        if(app.state==="menu") {
// @if catalog
            if(code==="ArrowLeft" || code==="ArrowRight") {
                event.preventDefault();
                app.switchLevel((app.level+(code==="ArrowLeft"?LEVELS.length-1:1))%LEVELS.length);
            }
// @end
            if(code==="Enter" && event.target.tagName!=="BUTTON")app.enter(false);
            if(code==="KeyF")app.enter(true);
        }
        if(!this.active)return;
        if(code==="KeyP"){app.pause();return;}
        if(code==="KeyV") {app.engine.debug=VIEWS[(VIEWS.indexOf(app.engine.debug)+1)%VIEWS.length];app.notice(DEBUG_MODES[app.engine.debug]);}
        if(code==="KeyG"){app.setQuality((app.engine.quality+1)%4);app.notice(QUALITY[app.engine.quality]);}
        const impulse={Space:6,KeyE:8,KeyF:9,KeyR:10,KeyX:7}[code];
        if(impulse!==undefined)app.engine.input[impulse]=1;
        this.keys.add(code);
        event.preventDefault();
    }
    sample(dt) {
        if(!this.active)return;
        const input=this.app.engine.input;
        const held=k=>Number(this.keys.has(k));
        input[0]=held("KeyD")-held("KeyA")+this.stick[0];
        input[1]=held("KeyW")-held("KeyS")+this.stick[1];
        input[2]=held("KeyE")+held("Space")-held("KeyQ")+Number(!!(this.buttons&1))-Number(!!(this.buttons&4));
        input[5]=held("ShiftLeft")||held("ShiftRight")||Number(this.app.engine.stats[63]>0 && !!(this.buttons&2));
        this.look(held("ArrowRight")-held("ArrowLeft"),held("ArrowDown")-held("ArrowUp"),dt*643);
        if(navigator.getGamepads) {
            const pad=navigator.getGamepads()[0];
            if(pad && pad.mapping==="standard"){
                const dead=x=>Math.abs(x)<0.14?0:x;
                input[0]+=dead(pad.axes[0]);input[1]-=dead(pad.axes[1]);
                this.look(dead(pad.axes[2]),dead(pad.axes[3]),dt*940);
                let keys=0;
                for(let i=0;i<pad.buttons.length && i<18;i++) if(pad.buttons[i].pressed)keys|=1<<i;
                const edge=keys&~this.padButtons;
                if(edge&1)input[6]=1;
                if(edge&128)input[7]=1;
                if(edge&4)input[8]=1;
                if(edge&8)input[9]=1;
                if(edge&512)this.app.pause();
                input[2]+=Number(!!(keys&1))-Number(!!(keys&2));
                if(keys&1024)input[5]=1;
                this.padButtons=keys;
            }
        }
    }
}
