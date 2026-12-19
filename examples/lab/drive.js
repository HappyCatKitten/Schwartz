// The same rigid transforms and rolling radii drive both tracks. This file
// is ordinary game code. It lives outside the engine and its Wasm binary.
function circuitRig(e,night=false){
    const R=65,rad=180/Math.PI,tyre=.344;
    const base=Array.from({length:night?11:7},(_,i)=>{
        if(e.actors[i]?.[0]!==(i<7?49001+i:49101+i-7))throw Error('Use the correct circuit level for this study.');
        return e.actors[i].slice(3,6);
    });
    let distance=0,lateral=0,slip=0,dirty=true;
    const total=R*2*Math.PI;
    const glow=base.map((_,i)=>e.actors[i][17]);
    function lights(on){
        for(const i of [2,7,8,9,10]){
            if(i<base.length)e.actors[i][17]=glow[i]*(on?1:.016);
        }
        dirty=true;
        e.reset=true;
    }
    function step(dt,kmh,lane=0,follow=true){
        const delta=kmh*dt/3.6;
        if(delta){
            const dx=(lane-lateral)*(1-Math.exp(-dt*6.2));
            const steer=clamp(dx,-delta*.36,delta*.36);
            lateral+=steer;
            slip+=(-Math.atan2(steer,delta)-slip)*(1-Math.exp(-dt*10.0));
            distance+=delta;
        }
        // Never reset wheel rotation at the finish line. The circumference of
        // the track isn't an integer multiple of the tyre circumference.
        const angle=distance/R%(2*Math.PI),s=Math.sin(angle),c=Math.cos(angle);
        const arc=(x,y,z)=>[(R+x)*c+z*s-R,y,-(R+x)*s+z*c];
        if(delta||dirty){
            const u=Math.cos(slip),v=Math.sin(slip);
            base.forEach(([x,y,z],i)=>{
                const a=e.actors[i];
                const pos=arc(x*u+z*v+lateral,y,z*u-x*v);
                a[3]=pos[0];a[4]=pos[1];a[5]=pos[2];
                a[7]=(angle+slip)*rad+(i===10?180:0);
                if(i>=3&&i<7){
                    a[6]=-distance/tyre*(1+x/R)*rad%360;
                    if(i<5)a[7]+=(Math.atan2(2.704,R+x)+slip*.45)*rad;
                }
                e.buffer().set(a);
                if(!e.api.set_actor(i))throw Error('Car update failed.');
            });
            dirty=false;
        }
        const [x,y,z,yaw,pitch,fov]=e.camera;
        let cx=x+(follow?lateral:.45*lateral);
        if(night)cx=clamp(cx,-6.32,5.9);
        e.camera=[...arc(cx,y,z),yaw-angle,pitch,fov];
    }
    return {step,lights,total,get distance(){return distance},get lateral(){return lateral},
        reset(){distance=lateral=slip=0;dirty=true;e.reset=true}};
}
