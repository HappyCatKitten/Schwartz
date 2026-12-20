// A cooked Unreal profile is installed once per play session, directly into
// the game's Rust world so scenery, projectiles and joints share one solver.
Schwartz.prototype.mountChaos = function(profile) {
    const e=this, bodies=new Map(), joints=new Map();
// @if chaos_heightfield
    if(profile.heightfield){
        const row=profile.heightfield;
        if(row.length<12||row.length>1000008||row[0]*row[1]+8!==row.length||!row.every(Number.isFinite))
            throw Error("Invalid Landscape collision grid");
        e.buffer(row.length).set(row);
        if(!e.api.chaos_heightfield())throw Error("Could not install Landscape collision");
    }
// @end
// @if chaos_fields
    const fields=new Map();
// @end
// @if chaos_cloth
    const panels=new Map();
// @end
    function requireId(table,name) {
        const id=table.get(name);
        if(!id)throw Error('Missing active physics object '+name);
        return id;
    }
    function add(table,name,row,n,fn) {
        if(typeof name!=="string"||!name||table.has(name)||row.length!==n||!row.every(Number.isFinite))
            throw Error('Invalid physics profile for '+name);
        e.buffer(n).set(row);
        const id=fn(n);
        if(!id)throw Error('Could not install physics for '+name);
        table.set(name,id);
    }
    this.chaos={
        start(mode) {
            bodies.clear();joints.clear();
// @if chaos_fields
            fields.clear();
// @end
// @if chaos_cloth
            panels.clear();
// @end
            this.resetVehicles?.();
            if(mode!==1&&mode!==2)return;
            try {
                for(const [name,...row] of profile.bodies)add(bodies,name,row,21,e.api.chaos_body);
                const body=name=>name===null?0:requireId(bodies,name);
                for(const [name,a,b,...row] of profile.joints)
                    add(joints,name,[body(a),body(b),...row],12,e.api.chaos_joint);
// @if chaos_sliders
                for(const [name,a,b,...row] of profile.sliders??[])
                    add(joints,name,[body(a),body(b),...row],13,e.api.chaos_slider);
// @end
// @if chaos_limits
                for(const [name,...row] of profile.limits??[]) {
                    if(row.length!==9||!row.every(Number.isFinite))throw Error("Invalid limit data "+name);
                    e.buffer(9).set(row);
                    if(!e.api.chaos_limit(requireId(joints,name)))throw Error("Invalid joint frame "+name);
                }
                for(const [name,...row] of profile.motors??[]) {
                    if(row.length!==4||!row.every(Number.isFinite)||![0,1].includes(row[3])||
                       !e.api.chaos_motor(requireId(joints,name),...row))
                        throw Error("Invalid twist motor "+name);
                }
// @end
// @if chaos_fields
                for(const [name,masks,...values] of profile.fields??[]){
                    if(values.length!==8)throw Error('Invalid radial field '+name);
                    const row=values.concat(masks.flatMap(([key,mask])=>[requireId(bodies,key),mask]));
                    add(fields,name,row,8+2*masks.length,e.api.chaos_field);
                }
// @end
// @if chaos_cloth
                for(const [name,...row] of profile.cloth??[])
                    add(panels,name,row,row.length,e.api.chaos_cloth);
// @end
// @if chaos_character
                if(mode===1 && profile.character) {
                    const c=profile.character;
                    const params=[c.radius,c.half_height,c.eye_height,c.max_step,c.walkable_floor_z,c.gravity_scale];
                    if(!params.every(Number.isFinite)||!e.api.chaos_character(...params))
                        throw Error("Invalid walking character or missing spawn");
                    e.stats.set(e.buffer().subarray(0,64));
                }
// @end
                this.startVehicles?.();
// @if chaos_channels
                this.startChannels?.();
// @end
                for(const name of profile.start_frozen??[])this.setSimulating(name,false);
            } catch(error) {
                bodies.clear();joints.clear();
// @if chaos_fields
            fields.clear();
// @end
                e.api.play(0);
                throw error;
            }
        },
// @if chaos_fields
        fireField(name) {
            if(!e.api.chaos_fire_field(requireId(fields,name)))throw Error('Missing field '+name);
        },
// @end
// @if chaos_cloth
        clothWind(name,acceleration) {
            if(!Array.isArray(acceleration)||acceleration.length!==3||!acceleration.every(Number.isFinite)||
               !e.api.chaos_cloth_wind(requireId(panels,name),...acceleration))
                throw Error('Invalid wind for '+name);
        },
        clothPoint(name,index) {
            if(!Number.isInteger(index)||index<0||index>=16384||!e.api.chaos_cloth_point(requireId(panels,name),index))
                throw Error('Missing cloth particle '+name+' '+index);
            return Array.from(e.buffer(3).subarray(0,3));
        },
// @end
        body(name) {
            if(!e.api.chaos_read(requireId(bodies,name)))throw Error('Missing body '+name);
            const b=e.buffer(16);
            return {position:Array.from(b.subarray(0,3)),rotation:Array.from(b.subarray(3,7)),
                velocity:Array.from(b.subarray(7,10)),angularVelocity:Array.from(b.subarray(10,13)),
                enabled:!!b[13],sleeping:!!b[14],simulating:!!b[15]};
        },
        setSimulating(name,enabled) {
            if(typeof enabled!=="boolean" ||
               !e.api.chaos_set_simulating(requireId(bodies,name),Number(enabled)))
                throw Error("Simulation toggle requires an active, unconstrained dynamic body "+name);
        },
        impulse(name,force) {
            if(!Array.isArray(force)||force.length!==3||!force.every(Number.isFinite)||
                !e.api.chaos_impulse(requireId(bodies,name),...force))
                throw Error('Invalid impulse or immovable body '+name);
        },
// @if chaos_limits
        angles(name) {
            if(!e.api.chaos_angles(requireId(joints,name)))throw Error("No joint angles for "+name);
            const b=e.buffer(3);
            return {twist:b[0],swing2:b[1],swing1:b[2]};
        },
// @end
        broken(name) {
            const state=e.api.chaos_broken(requireId(joints,name));
            if(state<0)throw Error('Missing joint '+name);
            return !!state;
        }
    };
// @if chaos_vehicles
    if(profile.vehicles?.length)installChaosVehicles(this,profile,bodies);
// @end
// @if chaos_channels
    if(profile.channels)installChaosChannels(this,profile,bodies);
// @end
    return this.chaos;
};
