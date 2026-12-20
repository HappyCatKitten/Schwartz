// node tests/aerial_host.mjs [SDK.mjs] [--hardware]
// Test the composition boundary, moving aerosol column and switch back
// to the original fog renderer. See air_column.mjs for the analytic test.
import {runHost} from "./host_gpu.mjs";

function check(){
    const e=globalThis.testEngine,d=e.device,gl=d.gl;
    const expect=(ok,why)=>{if(!ok)throw Error(why)};
    for(const i of [4,6,7,11,15,17,18,19,28,35,36,37,38,39])e.settings[i]=0;
    e.updateSettings();
    e.camera=[0,20,0,0,0,46];e.actors=[];
    // The projected edge of the near white card bisects the far card.
    // Probe adjacent pixels on each side so the quarter-size scattering
    // target cannot hide bleeding across a depth discontinuity.
    function panel(x,z,width,height){
        const row=e.createActor(0,[x,20,-z-.01]);
        row[2]=4;
        row.splice(9,10,width,height,.02,1,1,1,.9,0,1,-1);
        row[27]=.05;
        e.addActor(row);
    }
    panel(0,180,360,200);
    panel(-3,6,6,12);
    e.updateActors();
    function draw(){
        e.draw(0);
        const t=d.targets[19],old=gl.getParameter(gl.READ_FRAMEBUFFER_BINDING);
        try{
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,t.fbo);
            const raw=d.hdr?new Float32Array(8):new Uint8Array(8);
            gl.readPixels(t.width/2-1,t.height/2,2,1,gl.RGBA,d.hdr?gl.FLOAT:gl.UNSIGNED_BYTE,raw);
            expect(!gl.getError()&&raw.every(Number.isFinite),"Invalid atmospheric readback");
            return Array.from(raw,x=>d.hdr?x:x/255);
        }finally{gl.bindFramebuffer(gl.READ_FRAMEBUFFER,old)}
    }
    const dry=draw();
    expect(dry[0]>.9&&dry[4]>.9&&dry[7]>dry[3]+.25,"Expected near and far white cards");
    e.settings[7]=.01;e.updateSettings();
    const classic=draw();
    e.setAerial({aerosol:0,height:60,turbulence:0});
    const air=draw();
    expect(air[0]>.95&&air[2]>.93&&air[4]<.9&&air[6]<.5,"Scattering blurred across the silhouette");
    expect(air[3]===dry[3]&&air[7]===dry[7],"Air changed depth used for reprojection");
    // Match the sampling phase and clock for every replay. The camera
    // stays fixed. Only turbulent density should respond to wind.
    function density(wind,turbulence){
        e.api.rewind_effects();
        e.setAerial({height:35,turbulence,wind});
        for(let i=0;i<5;i++)e.draw(.15);
        const t=d.targets[13],old=gl.getParameter(gl.READ_FRAMEBUFFER_BINDING);
        try{
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,t.fbo);
            const raw=d.hdr?new Float32Array(32*4):new Uint8Array(32*4);
            gl.readPixels(t.width/2+4,t.height/2,32,1,gl.RGBA,d.hdr?gl.FLOAT:gl.UNSIGNED_BYTE,raw);
            expect(!gl.getError()&&raw.every(Number.isFinite),"Invalid scattering buffer");
            return Array.from(raw.filter((_,i)=>i%4===2),x=>d.hdr?x:x/255);
        }finally{gl.bindFramebuffer(gl.READ_FRAMEBUFFER,old)}
    }
    const drift=turbulence=>{
        const still=density([0,0],turbulence),wind=density([-20,15],turbulence);
        return still.reduce((sum,v,i)=>sum+Math.abs(v-wind[i]),0)/still.length;
    };
    const calm=drift(0),breeze=drift(2);
    expect(calm<.001&&breeze>.01,"Wind response "+calm+" / "+breeze);
    const sameClassic=()=>expect(draw().every((v,i)=>v===classic[i]),"Disabled effect changed the scene");
    e.setAerial({strength:0});sameClassic();
    e.setAerial({strength:3,anisotropy:.95,height:1,wind:[-20,20],turbulence:3});
    draw();
    e.setAerial(null);sameClassic();
    e.dispose();
    return {near:air.slice(0,3),far:air.slice(4,7),calm,breeze};
}

await runHost("aerial",check);
