// Independently resettable instances. Physics and defaults live in Rust.
// Each tick copies a small packet into a stable scratch slot, so an actor
// upload, memory growth, or another boat cannot invalidate its state.
function createBoat(engine,options) {
    if(Object.prototype.toString.call(options)!=="[object Object]")
        throw new TypeError("Expected boat settings.");
    const ptr=engine.api.boat_init();
    const initial=new Float32Array(engine.api.memory.buffer,ptr,101).slice();
    const angles=["heading","pitch","roll","yawRate","pitchRate","rollRate"];
    const settings=["seaLevel","mass","engineForce","maxForwardSpeed","maxReverseSpeed",
        "steeringTorque","minSteeringSpeed","fullSteeringSpeed","yawDragStrength",
        "buoyancyStrength","buoyancyDamping","uprightStrength","uprightDamping",
        "waterDrag","linearDamping","angularDamping","floatHeightOffset"];
    const vectors={position:0,velocity:3,centerOfMass:30,inertia:33,propeller:36};
    const scalar=x=>{
        if(!Number.isFinite(x))throw new RangeError("Expected a finite boat parameter.");
        return x;
    };
    function put(out,offset,v){
        if(!(Array.isArray(v)||ArrayBuffer.isView(v))||v.length!==3)
            throw new TypeError("Expected a three-component boat vector.");
        out[offset]=scalar(v[0]);out[offset+1]=scalar(v[1]);out[offset+2]=scalar(v[2]);
    }
    for(const [key,value] of Object.entries(options)){
        if(Object.hasOwn(vectors,key))put(initial,vectors[key],value);
        else if(angles.includes(key))initial[6+angles.indexOf(key)]=scalar(value);
        else if(settings.includes(key))initial[13+settings.indexOf(key)]=scalar(value);
        else if(key==="points"){
            if(!Array.isArray(value)||!value.length||value.length>16)
                throw new RangeError("Expected 1 to 16 local buoyancy points.");
            initial[39]=value.length;
            for(let i=0;i<value.length;i++)put(initial,40+i*3,value[i]);
        } else throw new TypeError("Unknown boat option "+key);
    }
    if(!Object.hasOwn(options,"position"))initial[1]=initial[13];
    let phase=0;
    const boat={
        position:[],velocity:[],rotation:[],forward:[],up:[],starboard:[],
        reset(){
            engine.assertActive();
            boat.position=Array.from(initial.subarray(0,3));
            boat.velocity=Array.from(initial.subarray(3,6));
            for(let i=0;i<angles.length;i++)boat[angles[i]]=initial[6+i];
            boat.seaLevel=initial[13];
            phase=0;
            return boat.step(0,0);
        },
        step(dt,seconds=-1,throttle=0,steer=0){
            engine.assertActive();
            const api=engine.api,packet=new Float32Array(api.memory.buffer,ptr,101);
            packet.set(initial);
            put(packet,0,boat.position);
            put(packet,3,boat.velocity);
            for(let i=0;i<angles.length;i++)packet[6+i]=scalar(boat[angles[i]]);
            packet[12]=phase;
            packet[13]=scalar(boat.seaLevel);
            if(!api.boat_step(scalar(dt),scalar(seconds),scalar(throttle),scalar(steer)))
                throw new RangeError("Invalid hull, boat state or controls.");
            read(packet,boat.position,0);read(packet,boat.velocity,3);
            for(let i=0;i<angles.length;i++)boat[angles[i]]=packet[6+i];
            phase=packet[12];
            read(packet,boat.rotation,88);read(packet,boat.forward,91);
            read(packet,boat.up,94);read(packet,boat.starboard,97);
            boat.speed=packet[100];
            return boat;
        }
    };
    function read(packet,v,offset){
        v[0]=packet[offset];v[1]=packet[offset+1];v[2]=packet[offset+2];
    }
    return boat.reset();
}
