// OceanResearch runtime for scenes produced by the agent toolkit. Demos, the
// agent preview and offline captures all step the same Rust hull and waves.
function createOcean(e, scene) {
    const o = scene.ocean, sea = o.seaLevel, bed = scene.seabed;
    const ship = scene.actors.find(a => a.name === scene.oceanActors.hull);
    const model = e.actors[ship.first], start = model.slice(3, 6);
    const radians = Math.PI / 180;
    const initialHeading = (90 - model[7]) * radians;
    const b = e.createBoat({...o.boat, position:start, heading:initialHeading, seaLevel:sea});
    const range = (key,t) => mix(...o.ranges[key], t);
    const mix = (a,b,t) => a+(b-a)*t;
    const clamp = (x,lo=0,hi=1) => Math.min(hi,Math.max(lo,x));
    const smooth = t => (t=clamp(t),t*t*(3-2*t));
    const add = (a,v) => a.map((n,i)=>n+v[i]);
    const sub = (a,v) => a.map((n,i)=>n-v[i]);
    const point = (f,u,r) => b.position.map((v,i)=>v+f*b.forward[i]+u*b.up[i]+r*b.starboard[i]);
    const aim = (from,to,fov) => {
        const [x,y,z] = sub(to,from);
        return [...from,Math.atan2(x,-z),Math.atan2(y,Math.hypot(x,z)),fov];
    };
    const endX=bed.x+(bed.width-1)*bed.dx, endZ=bed.z+(bed.depth-1)*bed.dz;
    function ground(x,z) {
        if(x<bed.x||z<bed.z||x>endX||z>endZ) return bed.heights[0];
        // Test in world space before rounding. The far edges belong to the preceding cell.
        const ix=x===endX?bed.width-1:(x-bed.x)/bed.dx, iz=z===endZ?bed.depth-1:(z-bed.z)/bed.dz;
        const i=Math.min(Math.floor(ix),bed.width-2), j=Math.min(Math.floor(iz),bed.depth-2);
        const h = bed.heights, a = j*bed.width+i, c = a+bed.width+1;
        const u=ix-i, v=iz-j;
        // Match the Landscape exporter's diagonal exactly.
        return (1-Math.max(u,v))*h[a]+Math.min(u,v)*h[c]+Math.abs(u-v)*h[u>v?a+1:c-1];
    }
    const halfWidth = Math.abs(o.wake[1][2]-o.wake[0][2])*.5;
    const mid = o.wake[0].map((x,i)=>(x+o.wake[1][i])*.5);
    const support = [...o.boat.points, [6,0,0], [4,0,1.45], [4,0,-1.45], [0,0,2.4], [0,0,-2.4]];
    const history = [];
    let time=0, phase=0, stamp=0, power=0, grounded=false, moving=0;
    let climate, from, preset=0, transition=0, elapsed=0, first=true;
    let strikes=true, bolt=null, bearing=0, stormAge=0, event=0;
    const originalCamera = sub(scene.camera.slice(0,3),start);
    const originalAim = sub(scene.target,start);
    const info = {
        boat:b, sea, ship, ground, point, halfWidth, start, duration:48,
        get time(){return time}, get waveTime(){return stamp},
        get weather(){return climate}, get preset(){return preset},
        get grounded(){return grounded}, get strike(){return bolt}, get strikeId(){return event},
        get progress(){return transition?clamp(elapsed/transition):1},
        set lightning(enabled){strikes=enabled;if(!enabled){bolt=null;e.setLightning(null)}},
        setWeather, reset, step, camera, sample, pick, shot, draw, sync
    };

    // The UE transition branches and six interpolation endpoints are read
    // from the export. Convert their lighting scales into Schwartz HDR units.
    function atmosphere() {
        const w=climate, s=w.stormCloudAmount;
        const fog=clamp(w.fogDensity*10), cloud=clamp((w.cloudCoverage+.2)/1.2);
        const t=w.intensity, rain=w.rainIntensity*clamp(o.maxRainSpawnRate/8000);
        const veil=clamp(.15*fog+.48*smooth((fog-.36)/.64)+.095*rain);
        const clouds=clamp(.37+.235*cloud+.355*s);
        const sunPower=1.38+1.62*Math.sqrt(w.sunIntensity);
        Object.assign(e.settings,{
            2:77, 3:15+9*cloud-7*s, 4:sunPower, 5:0,
            6:.94+.44*w.skyLightIntensity, 7:.00205+.16*w.fogDensity,
            8:32/Math.max(.05,w.fogHeightFalloff), 9:sea, 10:.71, 11:.64,
            12:-.33+.36*t, 13:1.10, 14:1.07, 15:.245, 16:.265,
            17:1.12, 18:.76, 19:.11, 28:1-.21*s, 29:.88-.64*t, 30:0,
            31:.24, 32:.04, 33:.23, 34:.31, 35:18, 36:0, 37:0, 38:3, 39:0
        });
        e.updateSettings();
        e.setWeather({clouds, rain:rain*.5, wetness:rain*.66, mist:veil,
                      wind:[-1.6-8*t, .4+1.35*t]});
    }
    function setWeather(id,seconds=2.8) {
        if(!Number.isInteger(id)||!o.weather[id]) throw new RangeError("Unknown weather preset");
        from = {...(climate||o.weather[id])};
        elapsed=0;transition=seconds;preset=id;
        if(!seconds){
            climate={...o.weather[id]};
            atmosphere();
            e.reset=true;
        }
    }
    function waves(dt) {
        const t=climate.intensity, speed=range("speed",t), tilt=range("steepness",t);
        // Integrate speed rather than multiplying the entire simulation clock
        // by a new speed whenever the weather changes.
        phase+=dt*o.timeScale*speed;
        stamp=speed>0 ? phase/speed : 0;
        const train=w=>({...w,steepness:w.steepness*tilt});
        e.setSwell({intensity:t, time:stamp, waveA:train(o.waveA), waveB:train(o.waveB),
                    ranges:o.ranges});
    }
    function sample(x,z) {
        const s=e.sampleSwell(x,z,stamp);
        return {...s,level:sea+s.height,depth:sea+s.height-ground(x,z)};
    }
    function collide() {
        grounded=false;
        for(const [f,,r] of support) {
            const [x,,z]=point(f,0,r), floor=ground(x,z);
            const clearance=sea-1.18;
            if(floor<=clearance) continue;
            grounded=true;
            const dx=ground(x-.5,z)-ground(x+.5,z), dz=ground(x,z-.5)-ground(x,z+.5);
            const len=Math.hypot(dx,dz);
            if(len<.001) continue;
            const nx=dx/len, nz=dz/len, push=Math.min(.48,(floor-clearance)/len+.006);
            b.position[0]+=push*nx;b.position[2]+=push*nz;
            const impact=Math.min(0,nx*b.velocity[0]+nz*b.velocity[2]);
            b.velocity[0]-=1.08*impact*nx; b.velocity[2]-=1.08*impact*nz;
        }
        // Keep the simulation inside the exported seabed, allowing a full turn.
        for(const i of [0,2]){
            if(Math.abs(b.position[i])<=460) continue;
            b.position[i]=clamp(b.position[i],-460,460);
            b.velocity[i]=0; grounded=true;
        }
        if(grounded) b.step(0,stamp);
    }
    function wake() {
        const [x,,z]=point(...mid);
        const now=[time,x,z];
        if(!history.length || time-history[0][0]>=.065) history.unshift(now);
        while(history.length>2 && history.at(-2)[0]<time-8) history.pop();
        let k=0;
        const trail=[2,4,6,8].map(age=>{
            const at=time-age;
            while(k+1<history.length && history[k+1][0]>at) k++;
            const a=history[k], c=history[k+1]||a;
            const t=clamp((a[0]-at)/Math.max(.0001,a[0]-c[0]));
            return [mix(a[1],c[1],t),mix(a[2],c[2],t)];
        });
        e.setWake({origin:[x,z],heading:b.heading,speed:moving,halfWidth,trail});
    }
    function sync(){
        for(let i=0;i<ship.count;i++)e.actors[ship.first+i].splice(3,6,...b.position,...b.rotation);
        for(const lamp of scene.lamps||[]){
            const row=e.actors[lamp.index];
            row.splice(3,3,...point(...lamp.mount));
            row[17]=lamp.power*(lamp.cabin?1:.27+.73*climate.stormCloudAmount);
        }
        wake();e.updateActors();
    }
    function flash(dt){
        if(!strikes||climate.stormCloudAmount<.62){
            stormAge=0;bolt=null;e.setLightning(null);return;
        }
        stormAge+=dt;
        if(stormAge>=1.12) {
            const side=event%2?.315:-.42;
            bearing=(e.camera[3]+side)/radians;
            bolt={azimuth:bearing,age:0,strength:.76*climate.stormCloudAmount};
            event++;
            stormAge=-(event%2?5.1:7.3);
        }
        if(bolt){
            bolt.age+=dt;
            if(bolt.age>1.19)bolt=null;
            e.setLightning(bolt);
        }
    }
    function reset(id=0) {
        b.reset();history.length=0;time=0;power=0;moving=0;event=0;
        bolt=null;stormAge=0;grounded=false;
        e.setLightning(null);setWeather(id,0);
        phase=1.75*range("speed",climate.intensity);
        // Let the six springs settle before the first visible frame.
        for(let i=0;i<5;i++){waves(1);b.step(1,stamp)}
        collide();sync();e.reset=true;first=true;
    }
    function step(dt,throttle=0,steer=0) {
        if(!(dt>=0&&dt<=1)) throw new RangeError("Expected 0 to 1 seconds");
        time+=dt;
        if(elapsed<transition) {
            elapsed=Math.min(transition,elapsed+dt);
            const t=smooth(elapsed/transition);
            for(const k of Object.keys(climate))climate[k]=mix(from[k],o.weather[preset][k],t);
            atmosphere();
        }
        power=mix(power,throttle,1-Math.exp(-dt*5.5));
        waves(dt);
        b.step(dt,stamp,power,steer);
        collide();
        moving=mix(moving,Math.abs(b.speed),1-Math.exp(-dt*3.1));
        sync();flash(dt);
    }
    // A sequence of independent cameras. Each cut opens on a new framing,
    // with wave motion and momentum continuous underneath it.
    function shot(t=time) {
        return t<8?0:t<14?1:t<20?2:t<26?3:t<34?4:t<41?5:6;
    }
    let cut=-1;
    function camera(mode="director",azimuth=2.43,elevation=.245,radius=21,aimY=3.45) {
        const pos=b.position, f=Math.cos(b.heading), r=Math.sin(b.heading);
        const at=(x,y,z)=>[pos[0]+x*f-z*r,sea+y,pos[2]+x*r+z*f];
        const local=(x,y,z)=>[x*f-z*r,y,x*r+z*f];
        const rise=pos[1]+.68-sea;
        const wide=Math.max(1,1.65/(e.canvas.width/e.canvas.height));
        const frame=(eye,target,fov)=>{
            const floor=e.sampleSwell(eye[0],eye[2],stamp).height+sea;
            eye[1]=Math.max(eye[1],floor+.55,ground(eye[0],eye[2])+.6);
            const lens=Math.min(98,2*Math.atan(Math.tan(fov*radians*.5)*wide)/radians);
            return aim(eye,target,lens);
        };
        const target=(x=0,h=3.25)=>at(x,h+rise*.36,0);
        let id=mode==="director"?shot():-1;
        if(cut!==id||first){e.reset=true;cut=id;first=false}
        if(mode==="source"){
            // Follow the exported SpringArm instead of reconstructing its FOV.
            const eye=add(pos,local(...originalCamera));
            e.camera=frame(eye,add(pos,local(...originalAim)),scene.camera[5]);
        } else if(mode==="follow"){
            e.camera=frame(at(-20,6.8+rise*.3,3.8),target(.4,2.55),43);
        } else if(mode==="orbit"){
            const d=radius*Math.cos(elevation);
            e.camera=frame(at(d*Math.cos(azimuth),aimY+radius*Math.sin(elevation),
                              d*Math.sin(azimuth)),target(0,aimY),41);
        } else if(mode==="survey"){
            e.camera=frame(at(-16,37,-12),target(2,0),45);
        } else {
            const t=time;
            switch(id){
            case 0:e.camera=frame(at(15.7-.98*t,2.3+.23*t,-15.3-.68*t),target(-.33,3.6),39);break;
            case 1:e.camera=frame(at(-10.2-.98*(t-8),6.3-.48*(t-8),-17.5+1.26*(t-8)),target(-.7,3.4),42);break;
            case 2:{
                const u=(t-14)/6;
                e.camera=frame(at(14-25*u,36+8*u,-8+17*u),at(-7+1.6*u,0,-4),51);
                break;
            }
            case 3:e.camera=frame(at(3+(t-20)*.87,4.35+rise*.31,-11.4),target(.85,3.52),36);break;
            case 4:e.camera=frame(at(-12-.72*(t-26),2.6-.15*(t-26),13.3+.44*(t-26)),target(.2,3.7),44);break;
            case 5:e.camera=frame(at(15.7,2.35+.3*(t-34),-14.9+.67*(t-34)),target(.55,3.56),43);break;
            default:e.camera=frame(at(-19.1,7+.72*(t-41),-5.8-1.2*(t-41)),target(.3,2.8),41);
            }
        }
        return e.camera;
    }
    function pick(u,v){
        const [x,y,z,yaw,pitch,fov]=e.camera;
        const dx=(2*u-1)*Math.tan(fov*radians*.5)*e.canvas.width/e.canvas.height;
        const dy=(1-2*v)*Math.tan(fov*radians*.5);
        const a=Math.sin(yaw), c=Math.cos(yaw), h=Math.sin(pitch), j=Math.cos(pitch);
        const ray=[a*j+c*dx-a*h*dy,h+j*dy,-c*j+a*dx+c*h*dy];
        const pos=t=>[x+t*ray[0],y+t*ray[1],z+t*ray[2]];
        const above=t=>{const [px,py,pz]=pos(t);return py-sample(px,pz).level};
        let lo=0;
        for(let hi=.2;hi<=600;hi+=Math.max(.2,hi*.015)) {
            if(above(hi)>0){lo=hi;continue}
            for(let k=0;k<15;k++){const m=(lo+hi)*.5;if(above(m)>0)lo=m;else hi=m}
            const [px,,pz]=pos(hi);const s=sample(px,pz);
            return s.depth>0?{x:px,z:pz,...s}:null;
        }
        return null;
    }
    function draw(dt=0){e.draw(dt)}
    reset();
    return info;
}
