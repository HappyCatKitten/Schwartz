// Run node tests/exposure_host.mjs [path/to/sdk.mjs] [--hardware].
// Tests the actual meter, GPU history, camera cuts and final display pixels.
import {runHost} from "./host_gpu.mjs";

function check() {
    const e=globalThis.testEngine, d=e.device, gl=d.gl;
    const expect=(ok,why)=>{if(!ok)throw Error(why)};
    const close=(x,y,label,tolerance=.005)=>expect(Math.abs(x-y)<tolerance,label+" "+x+" vs "+y);
    const same=(a,b,label)=>a.forEach((v,i)=>close(v,b[i],label,2));

    // Two adjacent emissive cards. Moving one metre changes the entire
    // metered image without editing scene data or triggering a camera cut.
    for(const i of [4,6,7,11,12,15,16,17,18,19,31,35,36,37,38,39])e.settings[i]=0;
    e.settings[13]=e.settings[14]=1;
    e.updateSettings();
    e.actors=[];
    for(const [x,value] of [[-.5,.2],[.5,1]]) {
        const card=e.createActor(0,[x,100,0]);
        card[2]=4;
        card.splice(9,10,.95,1,.02,value,value,value,.9,0,1,-1);
        card[27]=.05;
        e.addActor(card);
    }
    e.updateActors();
    const use=gl.useProgram.bind(gl), read=gl.readPixels.bind(gl);
    let passes=0;
    gl.useProgram=program=>{
        if(program===d.programs[16].handle||program===d.programs[17].handle)passes++;
        use(program);
    };
    gl.readPixels=()=>{throw Error("Exposure read pixels back during rendering")};
    const decode=(r,g)=>(Math.round(r*255)+g)*(16/255)-8;
    function frame(x,dt=0,active=true) {
        passes=0;
        e.camera=[x,100,.5,0,0,40];
        e.draw(dt);
        expect(passes===(active?2:0),"Unexpected meter pass count "+passes);
        const present=d.programs[9];
        const slot=gl.getUniform(present.handle,present.param)[1];
        const rgb=new Uint8Array(4);
        read(e.canvas.width/2,e.canvas.height/2,1,1,gl.RGBA,gl.UNSIGNED_BYTE,rgb);
        const state={rgb:Array.from(rgb.slice(0,3)),slot,passes:e.stats[5],time:e.stats[14]};
        if(active) {
            expect(slot===47||slot===48,"Invalid history selector");
            const bytes=d.hdr?new Float32Array(4):new Uint8Array(4);
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,d.targets[slot].fbo);
            read(0,0,1,1,gl.RGBA,d.hdr?gl.FLOAT:gl.UNSIGNED_BYTE,bytes);
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,null);
            const [r,g,b,a]=Array.from(bytes,v=>d.hdr?v:v/255);
            state.ev=decode(r,g);
            state.target=decode(b,a);
        } else expect(slot===0,"Disabled exposure still selected a meter");
        expect(!gl.getError(),"Invalid GL state");
        return state;
    }

    const classic=frame(-.5,0,false);
    const config={minEV:-1,maxEV:1,grade:0};
    e.setExposure(config);
    const dark=frame(-.5);
    close(dark.ev,1,"Dark scene");
    expect(dark.rgb[1]>classic.rgb[1]+10,"Missing positive exposure compensation");
    if(!d.programs[2])expect(dark.passes===classic.passes+2,"Exposure telemetry");
    const step=frame(.5,.1);
    expect(step.slot!==dark.slot,"History did not alternate");
    close(step.time,.1,"Simulation time");
    close(step.target,-1,"Bright target");
    close(step.ev,-1+2*Math.exp(-3*.1),"Darkening rate");
    e.setExposure(config);
    const frozen=frame(.5);
    close(frozen.ev,step.ev,"Frozen exposure");
    e.reset=true;
    const cut=frame(.5);
    close(cut.ev,-1,"Cut must not fade from previous scene");
    expect(cut.rgb[1]<step.rgb[1]-10,"Wrong history presented");
    const reverse=frame(-.5,.1);
    close(reverse.target,1,"Dark target");
    close(reverse.ev,1-2*Math.exp(-1.5*.1),"Brightening rate");
    e.debug=1;
    frame(.5,0,false);
    e.debug=0;
    close(frame(.5).ev,-1,"Debug history leaked");

    // A half-strength two-stop correction must match manual +1 EV.
    e.setExposure({grade:0,strength:.5,minEV:2,maxEV:2});
    const half=frame(-.5);
    close(half.ev,1,"Meter strength");
    e.setExposure(null);
    e.settings[12]=1;
    e.updateSettings();
    same(frame(-.5,0,false).rgb,half.rgb,"Manual vs adaptive");
    e.settings[12]=0;
    e.updateSettings();
    e.setExposure({strength:0,warmth:1});
    const warm=frame(-.5,0,false);
    e.setExposure({strength:0,warmth:-1});
    const cool=frame(-.5,0,false);
    expect(warm.rgb[0]>cool.rgb[0]&&warm.rgb[2]<cool.rgb[2],"White balance reversed");
    e.setExposure(null);
    same(frame(-.5,0,false).rgb,classic.rgb,"Classic mode was not restored");
    e.dispose();
    return {ev:[dark,step,frozen,cut,reverse].map(s=>+s.ev.toFixed(4))};
}

await runHost("exposure",check);
