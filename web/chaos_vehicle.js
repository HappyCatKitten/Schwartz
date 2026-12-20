// Four-wheel chassis live in the active game's physics world. Handles, pilot
// and filtered keyboard inputs must never carry over to another play session.
function installChaosVehicles(engine,profile,bodies) {
    const cars=new Map(),api=engine.api;
    let pilot=null,steer=0,throttle=0,resetDown=false;
    const car=name=>{
        const record=cars.get(name);
        if(!record)throw Error('Missing active vehicle '+name);
        return record;
    };
    function telemetry(name) {
        if(!api.chaos_vehicle_read(car(name).id))throw Error('No telemetry for '+name);
        return engine.buffer(64);
    }
    function clearInput() {
        steer=throttle=0;
        resetDown=false;
    }
    Object.assign(engine.chaos,{
        resetVehicles() {
            cars.clear();
            pilot=null;
            clearInput();
        },
        startVehicles() {
            const installed=new Map();
            for(const [name,chassis,...fields] of profile.vehicles) {
                const row=[bodies.get(chassis),...fields];
                if(typeof name!=="string"||!name||installed.has(name)||row.length!==21||!row.every(Number.isFinite))
                    throw Error('Invalid vehicle profile for '+name);
                engine.buffer(21).set(row);
                const key=api.chaos_vehicle();
                if(!key)throw Error('Cannot attach vehicle '+name+' to chassis '+chassis);
                installed.set(name,{id:key,wheelbase:row[10],maxSteer:row[20]});
            }
            for(const entry of installed)cars.set(...entry);
        },
        drive(name,{throttle=0,steer=0,brake=0}={}) {
            if(![throttle,steer,brake].every(Number.isFinite)||
               !api.chaos_drive(car(name).id,throttle,steer,brake))
                throw Error('Invalid throttle, steer or brake for '+name);
        },
        vehicle(name) {
            const b=telemetry(name);
            const vec=(index,length)=>Array.from(b.subarray(index,index+length));
            const wheels=[];
            for(let i=12;i<64;i+=13) {
                wheels.push({contact:!!b[i],center:vec(i+1,3),rotation:vec(i+4,4),
                    compression:b[i+8],load:b[i+9],steer:b[i+10],spin:b[i+11],angle:b[i+12]});
            }
            return {speed:b[0],contacts:b[1],position:vec(2,3),rotation:vec(5,4),velocity:vec(9,3),wheels};
        },
        followVehicle(name) {
            if(!api.chaos_vehicle_follow(name===null?0:car(name).id))throw Error('Cannot follow '+name);
            pilot=name;
            clearInput();
            engine.reset=true;
        },
        resetVehicle(name) {
            if(!api.chaos_vehicle_reset(car(name).id))throw Error('Cannot reset '+name);
            if(name===pilot)clearInput();
            engine.reset=true;
        },
        controlVehicle(held,dt) {
            if(pilot===null)return;
            if(held.has('KeyR')&&!resetDown)this.resetVehicle(pilot);
            resetDown=held.has('KeyR');
            const down=(key,arrow)=>Number(held.has(key)||held.has(arrow));
            const turn=down('KeyD','ArrowRight')-down('KeyA','ArrowLeft');
            const forward=down('KeyW','ArrowUp')-down('KeyS','ArrowDown');
            const speed=telemetry(pilot)[0];
            // Brake to a walking pace before changing direction.
            const braking=held.has('Space')||speed*forward<-.75;
            const approach=(x,y,rate)=>x+Math.sign(y-x)*Math.min(Math.abs(y-x),rate*dt);
            steer=approach(steer,turn,turn===0?8:4);
            throttle=braking?0:approach(throttle,forward,forward===0?8:5);
            // Approximate lateral acceleration as v² tan(angle) / wheelbase.
            // Smoothly approach 7 m/s² at speed, keeping full lock at rest.
            // This assist applies only to keyboard control, never drive().
            const {wheelbase,maxSteer}=car(pilot);
            const lock=Math.tan(maxSteer);
            const angle=Math.atan(lock/(1+speed*speed*lock/(7*wheelbase)));
            this.drive(pilot,{throttle,steer:maxSteer?steer*Math.min(1,angle/maxSteer):0,brake:Number(braking)});
        }
    });
}
