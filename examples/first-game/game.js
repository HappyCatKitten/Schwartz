// Edit this file, save and refresh. No compiler or package manager is needed.
import {createEngine} from "./renderer.mjs";
import {actors} from "./actors.mjs";

const score=document.querySelector("#score");
const button=document.querySelector("button");
async function start(){
    const engine=await createEngine(document.querySelector("canvas"));
    const scene=actors(engine);
    engine.settings[3]=-5; // Sun elevation in degrees
    engine.settings[6]=1.7;  // Ambient intensity
    engine.updateSettings();

    const padColor=[.24,.39,.61], activeColor=[.08,1,.71];
    const pads=[], location=i=>(i-3)*1.13;
    let ball, goal=3, x=location(0), direction=1, hits=0, playing=false;
    scene.batch(world=>{
        world.add("box",{position:[0,.05,0],size:[120,.10,110],material:{color:[.11,.16,.24]}});
        for(let i=0;i<7;i++){
            const material=i===goal?{color:activeColor,glow:1.55}:{color:padColor};
            pads.push(world.add("box",{position:[location(i),.3,0],size:[1,.4,1.9],material}));
        }
        ball=world.add("sphere",{position:[x,1,0],size:[.72,.72,.72],
            material:{color:[1,.52,.11],roughness:.25,glow:1.6}});
    });
    function press(){
        if(!playing){playing=true;button.textContent="Catch";return}
        if(Math.abs(x-location(goal))<=.5){
            const next=(goal+2+Math.floor(Math.random()*3))%7;
            scene.batch(world=>{
                world.set(pads[goal],{material:{color:padColor,glow:0}});
                world.set(pads[next],{material:{color:activeColor,glow:1.55}});
            });
            goal=next;
            hits++;
        }else hits=0;
        score.textContent=hits===0?"Missed · Try again":"Streak  "+hits;
    }
    button.disabled=false;
    score.textContent="Streak  0";
    button.onclick=press;
    engine.canvas.onclick=press;
    addEventListener("keydown",event=>{
        if(event.code!=="Space")return;
        event.preventDefault();
        if(!event.repeat)press();
    });

    let last=0;
    function frame(now){
        if(engine.disposed)return;
        const dt=Math.min(.05,(now-last)/1000);
        last=now;
        if(playing){
            x+=direction*dt*(3+Math.min(6,hits*.5));
            if(Math.abs(x)>location(6)){direction*=-1;x=direction<0?location(6):location(0)}
            scene.set(ball,{position:[x,1,0]});
        }
        engine.resize();
        const ratio=engine.canvas.width/engine.canvas.height;
        const d=Math.max(1,1.36/ratio);
        scene.camera({position:[0,6*d,9*d],target:[0,.6,0],fov:36});
        engine.draw(dt);
        requestAnimationFrame(frame);
    }
    addEventListener("pagehide",event=>{if(!event.persisted)engine.dispose()});
    requestAnimationFrame(frame);
}
start().catch(error=>{score.textContent=error.message;console.error(error)});
