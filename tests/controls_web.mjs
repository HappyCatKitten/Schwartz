// Serve Highline's HTML and SDK from the same directory with --modules checkpoint.
function verify(result,what){if(!result)throw new Error(what);}
const equal=(a,b)=>a.length===b.length&&a.every((v,i)=>v===b[i]);

export async function testMotion(sdk){
    const create=async()=>{
        const canvas=document.createElement("canvas");
        canvas.width=320;canvas.height=180;
        return sdk.createEngine(canvas);
    };
    const normal=await create(), reduced=await create();
    try{
        normal.play(1);reduced.play(1);
        normal.setReducedMotion(false);
        reduced.setReducedMotion(true);
        let maxOffset=0,changed=0;
        for(let i=0;i<60;i++){
            for(const e of [normal,reduced]){
                e.input[1]=0.8;
                e.draw(1/60);
            }
            const diff=Math.abs(normal.stats[9]-reduced.stats[9]);
            maxOffset=Math.max(maxOffset,diff);
            if(diff>1e-5)changed++;
            verify(normal.stats[8]===reduced.stats[8]&&normal.stats[10]===reduced.stats[10],"Unexpected horizontal drift");
            if(i%10===9)verify(equal(normal.saveCheckpoint(),reduced.saveCheckpoint()),"Motion preference changed gameplay");
        }
        verify(changed>12&&maxOffset<0.020&&maxOffset>0.005,"Camera bob limit");
        return {changed,maxOffset};
    }finally{
        normal.dispose();
        reduced.dispose();
    }
}

// Use a fresh browser origin. Only this test game's initial local preferences
// are restored. The iframe is removed even if a check fails.
export async function testControls(playerUrl){
    const frame=document.createElement("iframe");
    frame.width="360";frame.height="540";frame.src=playerUrl;
    document.body.append(frame);
    const key="schwartz.preferences.v1.Highline";
    const previous=localStorage.getItem(key);
    try{
        const ready=async()=>{
            const start=performance.now();
            while(!frame.contentDocument?.getElementById("boot")?.hidden){
                verify(performance.now()-start<30000,"Player did not start");
                await new Promise(resolve=>setTimeout(resolve,16));
            }
        };
        await ready();
        const win=frame.contentWindow;
        const el=s=>frame.contentDocument.querySelector(s);
        const fire=(code,shiftKey=false)=>{
            const event=new win.KeyboardEvent("keydown",{code,shiftKey,bubbles:true,cancelable:true});
            frame.contentDocument.activeElement.dispatchEvent(event);
        };
        const item=s=>Array.from(el("#panel").querySelectorAll("button")).find(b=>b.textContent===s);
        el("#help").focus();
        el("#help").click();
        verify(frame.contentDocument.activeElement===el("#close"),"Dialog did not claim keyboard focus");
        fire("Tab",true);
        verify(frame.contentDocument.activeElement===item("Done"),"Focus moved outside dialog");
        item("Configure keys").click();
        item("Reset keys").click();
        const binding=code=>el('[data-command="'+code+'"]');
        binding("KeyW").click();fire("KeyS");
        verify(binding("KeyW").textContent==="S"&&binding("KeyS").textContent==="W","Key swap");
        binding("Space").click();fire("KeyP");
        verify(binding("Space").getAttribute("aria-pressed")==="true","Reserved key was accepted");
        fire("Escape");
        verify(binding("Space").textContent==="Space","Cancelled key changed");
        binding("Space").click();fire("KeyJ");
        verify(el("#dialog").scrollWidth===el("#dialog").clientWidth,"Horizontal overflow");
        fire("Escape"); fire("Escape");
        verify(frame.contentDocument.activeElement===el("#help"),"Focus did not return");
        const loaded=new Promise(resolve=>frame.addEventListener("load",resolve,{once:true}));
        win.location.reload();
        await loaded;await ready();
        el("#help").click();item("Configure keys").click();
        verify(binding("Space").textContent==="J"&&binding("KeyW").textContent==="S","Preferences were lost");
        item("Reset keys").click();
        verify(binding("Space").textContent==="Space","Reset failed");
        return true;
    }finally{
        frame.remove();
        if(previous===null)localStorage.removeItem(key);else localStorage.setItem(key,previous);
    }
}
