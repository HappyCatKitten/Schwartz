// Run node tests/transmission_host.mjs [path/to/sdk.mjs] [--hardware].
// Without an SDK the test builds a temporary transmission-only Wasm bundle.
// See tests/showcase/README.md for the Playwright browser environment.
import {runHost} from "./host_gpu.mjs";

function check() {
    const e=globalThis.testEngine, canvas=e.canvas, d=e.device, gl=d.gl, rgba8=!d.hdr;
    const expect=(ok,why)=>{if(!ok)throw Error(why)};
    const equal=(a,b)=>a.every((v,i)=>Math.abs(v-b[i])<.003);
    // No environmental light or atmosphere. The panes' IOR occupies the
    // material field used by emissive actors and must never light the wall.
    for(const i of [4,6,7,11,15,17,18,19,35,36,37,38,39])e.settings[i]=0;
    e.updateSettings();
    e.camera=[0,100,6,0,0,46];
    e.actors=[];
    function box(pos,size,tint,glass=false) {
        const row=e.createActor(0,pos);
        row[2]=4|(glass?1024:0);
        row.splice(9,10,...size,...tint,...(glass?[.12,.55,1.52]:[.9,0,4]),-1);
        row[27]=glass?20:.03;
        e.addActor(row);
        return row;
    }
    const wall=box([0,100,-2],[24,10,.1],[1,1,1]);
    const front=box([-1,100,3],[.25,1,.1],[1,.05,.05]);
    const far=box([0,100,0],[6,3,.02],[.55,.98,.98],true);
    const near=box([0,100,2],[4,2,.02],[.98,.65,.98],true);
    function sample(slot,x=.5,y=.5) {
        const t=d.targets[slot],last=gl.getParameter(gl.READ_FRAMEBUFFER_BINDING);
        try {
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,t.fbo);
            const out=rgba8?new Uint8Array(4):new Float32Array(4);
            gl.readPixels(t.width*x,t.height*y,1,1,gl.RGBA,rgba8?gl.UNSIGNED_BYTE:gl.FLOAT,out);
            expect(out.every(Number.isFinite)&&!gl.getError(),"Invalid glass readback");
            return Array.from(out,x=>rgba8?x/255:x);
        } finally {
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,last);
        }
    }
    function render(...panes) {
        e.actors=[wall,front,...panes];
        e.updateActors();e.reset=true;e.draw(0);
        const t=d.targets[19];
        if(panes.length) {
            expect(gl.isRenderbuffer(t.glassDepth),"Missing private depth");
            expect(d.targets[45].width===t.width&&d.targets[45].height===t.height,"Copy size");
            expect(!d.programs[15].samplers.includes(19),"Glass framebuffer feedback");
        }
        expect(!gl.getError(),"GL error");
        return {center:sample(19),foreground:sample(19,109/384),outside:sample(19,.05,.05),
            prior:panes.length?sample(45):null};
    }
    const open=render();
    expect(!d.targets[45]&&!d.targets[19].glassDepth,"Unneeded glass allocation");
    const one=render(far);
    const depth=d.targets[19].glassDepth;
    const two=render(far,near);
    const reversed=render(near,far);
    expect(d.targets[19].glassDepth===depth,"Reallocated glass depth");
    expect(equal(open.center,one.prior),"First copy missed the original lighting");
    expect(equal(one.center,two.prior),"Second copy lost the first layer");
    expect(equal(two.center,reversed.center),"Actor order changed output");
    expect(one.center[0]<open.center[0]*.5&&two.center[1]<one.center[1]*.5,"Missing channel-specific attenuation");
    expect(two.center[2]>open.center[2]*.5,"Clear channel absorbed too much light");
    expect(open.center[3]>one.center[3]&&one.center[3]>two.center[3],"Wrong per-layer depth");
    for(const shot of [one,two,reversed]) {
        expect(equal(shot.outside,open.outside),"Background cleared or lit by glass");
        expect(equal(shot.foreground,open.foreground),"Opaque foreground obscured");
    }
    expect(equal(one.center,render(far).center),"A nearer pane left stale depth");
    expect(equal(open.center,render().center),"Removing glass did not restore the scene");
    canvas.width=448;canvas.height=252;
    const resized=render(near,far);
    expect(!gl.isRenderbuffer(depth),"Leaked resized depth");
    expect(equal(two.center,resized.center),"Resize changed transmission");
    const last=d.targets[19].glassDepth;
    e.dispose();
    expect(!gl.isRenderbuffer(last),"Leaked final depth");
    return [open,one,two].map(s=>s.center.slice(0,3).map(v=>+v.toFixed(3)));
}

await runHost("transmission",check);
