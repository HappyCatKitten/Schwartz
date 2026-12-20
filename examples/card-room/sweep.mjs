// The matte rear disk intercepts the point lamp. Its range never reaches
// the face of the globe. Each edit changes lighting but not ray visibility.
export function sweepLamp(scene,seconds,preset,aspect){
    const t=seconds*Math.PI/4;
    const c=Math.cos(t),s=Math.sin(t);
    scene.set(42001,{
        position:[.72*s,1.62+.42*c,2.85+.08*Math.sin(2*t)],
        material:{color:preset.color,glow:preset.glow*2.15}
    });
    const fov=2*Math.atan(Math.tan((20+1.9*c)*Math.PI/180)*Math.max(1,1.4/aspect))*180/Math.PI;
    scene.camera({position:[-.86*c,1.48+.38*s,-.69-.19*s],
        target:[-.06*c,1.52+.08*s,1.12],fov});
}

// A full second of real motion is long enough to finish recording the
// 131,244-card exhibit, including at the recorder's minimum 15 fps.
export function sweepCapture(engine,scene,light,variant){
    const step=8;
    let time=0;
    function draw(delta=0){
        time=(time+delta)%step;
        sweepLamp(scene,time,light,engine.canvas.width/engine.canvas.height);
        engine.draw(0);
        const {radiosity:r,transportLinks:l}=engine.lightingStats();
        if(time>=0&&((variant==="cached"&&(!l.ready||r.visible!==r.bounces))||
            (variant==="ordinary"&&r.visible!==0)))throw Error("Unexpected moving lamp state");
    }
    async function prime(rate){
        engine.api.rewind_effects();
        engine.reset=true;
        const count=Math.max(32,rate);
        for(let i=0;i<count;i++){
            time=(i-count)/rate;
            draw();
            if(i%4===3)await engine.device.gpu.queue.onSubmittedWorkDone();
        }
        time=0;
    }
    return {e:engine,step,duration:step,draw,prime,variant,get time(){return time}};
}
