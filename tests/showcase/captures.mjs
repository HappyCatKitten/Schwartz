// Run last on a disposable showcase page. A flat conductor sees a synthetic
// red ramp behind the camera. Its green channel identifies the GGX level.
export function checkCaptures(quality) {
    const e=film.e, gl=e.device.gl;
    const edge=128,tile=edge+4,width=6*tile,height=2*tile;
    const atlas=new Uint8Array(48+width*height*4);
    atlas.set([83,67,82,69]);
    new Uint32Array(atlas.buffer,4,3).set([1,1,edge]);
    new Float32Array(atlas.buffer,16,8).set([0,100,0,20,6,6,6,.35]);
    const encode=x=>Math.round(Math.log2(1+32*x)*255/11);
    for(let i=0;i<6;i++) {
        const side=edge>>i;
        const x0=[0,396,396,396,600,600][i]+side+4;
        const y0=[0,0,136,208,0,24][i]+side+4;
        // Only populate the +Z face. All others must remain black.
        for(let y=0;y<side+4;y++)for(let x=0;x<side+4;x++){
            const start=48+4*(width*(y0+y)+x0+x);
            atlas.set([encode(.25+1.5*(x-1.5)/side),encode(.25+i/4),encode(.75),255],start);
        }
    }
    const w=384,h=216,pixel=new Float32Array(4);
    e.canvas.width=w;e.canvas.height=h;e.quality=quality;e.resolution=1;e.taa=false;e.debug=0;
    e.setRenderScale?.(100);
    e.setRadiance?.(false);
    e.setProbe?.(false);
    e.setContactShadows?.(false);
    e.setIllumination?.(null);
    for(const i of [4,6,7,11,15,17,18,19,35,36,37,38,39])e.settings[i]=0;
    e.updateSettings();
    e.actors=[];
    const wall=e.createActor(0,[0,100,-.05]);
    wall[2]=4;
    wall.splice(9,3,100,18,.1);
    wall.splice(12,7,.9,.9,.9,.16,1,0,-1);
    e.addActor(wall);
    function sample(x,rough=.16) {
        e.camera=[x,100,5,0,0,46];wall[15]=rough;
        e.updateActors();e.reset=true;e.draw(0);
        const t=e.device.targets[11],last=gl.getParameter(gl.READ_FRAMEBUFFER_BINDING);
        gl.bindFramebuffer(gl.READ_FRAMEBUFFER,t.fbo);
        try{
            gl.readPixels(t.width/2,t.height/2,1,1,gl.RGBA,gl.FLOAT,pixel);
            if(gl.getError()||!pixel.every(Number.isFinite))throw Error("Invalid capture read");
            return [...pixel.slice(0,3)];
        }finally{gl.bindFramebuffer(gl.READ_FRAMEBUFFER,last)}
    }
    const expect=(ok,why)=>{if(!ok)throw Error(why)};
    e.setReflectionMaps(null);
    const black=sample(0);
    e.setReflectionMaps(atlas);
    const center=sample(0),left=sample(-3),right=sample(3);
    const levels=[.09,.16,.29,.43,.59,.65].map(r=>{const c=sample(0,r);return c[1]/c[2]});
    let rejected=false;
    try{e.setReflectionMaps(atlas.subarray(0,atlas.length-4))}catch{rejected=true}
    expect(rejected,"Truncated local capture accepted");
    expect(Math.abs(center[0]-sample(0)[0])<.015,"Corrupt map replaced valid atlas");
    const outside=sample(24);
    e.setReflectionMaps(null);
    const cleared=sample(0);
    expect(center[0]>.25&&Math.max(...black,...outside,...cleared)<.005,"Probe bounds or clear");
    expect(left[0]>center[0]*1.3&&right[0]<center[0]*.7,"Incorrect box projection");
    expect(Math.abs(left[2]-right[2])<.01,"Unexpected face transition");
    expect(levels.every((v,i)=>!i||v>levels[i-1]+.045),"Wrong GGX level "+levels.join(","));
    return {black,left,center,right,levels,outside,cleared};
}
