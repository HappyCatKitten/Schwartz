// Run node tests/air_column.mjs [--hardware]. The two cards measure only
// the through-ray component. Subtraction cancels the shared in-scatter.
import {runHost} from "./host_gpu.mjs";
await runHost("aerial",()=>{
    const e=globalThis.testEngine,d=e.device,gl=d.gl;
    const expect=(ok,why)=>{if(!ok)throw Error(why)};
    for(const i of [4,6,7,11,12,15,16,17,18,19,28,31,35,36,37,38,39])e.settings[i]=0;
    e.settings[13]=e.settings[14]=1;
    e.updateSettings();
    e.actors=[];
    for(const [x,power] of [[-1,0],[1,.68]]) {
        const card=e.createActor(0,[x*55,100,0]);
        card[2]=4;
        card.splice(9,10,110,220,.02,1,1,1,.95,0,power,-1);
        card[27]=.05;
        e.addActor(card);
    }
    e.updateActors();
    const settings={strength:1,aerosol:1,height:35,turbulence:0,shadows:0};
    function pair(distance,altitude,density=.006,preset=settings) {
        e.setAerial(preset);
        e.settings[7]=density;e.updateSettings();
        e.camera=[0,altitude,distance,0,0,40];e.reset=true;e.draw(0);
        const pixel=x=>{
            const res=d.hdr?new Float32Array(4):new Uint8Array(4);
            gl.readPixels(x,108,1,1,gl.RGBA,d.hdr?gl.FLOAT:gl.UNSIGNED_BYTE,res);
            return Array.from(res.slice(0,3),v=>d.hdr?v:v/255);
        };
        gl.bindFramebuffer(gl.READ_FRAMEBUFFER,d.targets[19].fbo);
        const light=pixel(196),dark=pixel(187);
        gl.bindFramebuffer(gl.READ_FRAMEBUFFER,null);
        expect(!gl.getError(),"Invalid GL state");
        return light.map((v,i)=>v-dark[i]);
    }
    const base=pair(70,3,0);
    expect(base.every(x=>x>.3),"Missing illuminated card "+base);
    const ratio=c=>c.map((v,i)=>v/base[i]);
    const near=ratio(pair(10,3)),low=ratio(pair(70,3)),high=ratio(pair(70,85));
    const clear=ratio(pair(70,3,.006,{...settings,aerosol:0}));
    // Horizontal Beer-Lambert reference at the centre of the frame.
    for(const [i,beta] of [.106,.247,.594].entries()) {
        const tau=.006*70*(beta*Math.exp(-3/(6.25*35))+[.56,.55,.53][i]*Math.exp(-3/35));
        expect(Math.abs(low[i]-Math.exp(-tau))<.021,"Column integral "+i+": "+low);
        expect(near[i]>low[i]+.13,"Missing distance falloff");
        expect(high[i]>low[i]+.10,"Missing height falloff");
        expect(clear[i]>low[i]+.1,"Missing aerosol term");
    }
    expect(low[0]>low[1]&&low[1]>low[2],"Missing spectral extinction");
    return {near,low,high};
});
