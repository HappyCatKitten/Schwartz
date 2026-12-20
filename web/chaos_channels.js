// Compiled only when an authored filter, trigger or disabled pair is present.
function installChaosChannels(engine,profile,bodies) {
    const {api}=engine, channels=profile.channels, names=new Map();
    function id(name){
        const index=bodies.get(name);
        if(!index)throw Error('Missing active collision object '+name);
        return index;
    }
    function vector(value) {
        return Array.isArray(value)&&value.length===3&&value.every(Number.isFinite);
    }
    Object.assign(engine.chaos,{
        startChannels() {
            names.clear();
            for(const [name,...row] of channels.volumes) {
                if(typeof name!=="string"||!name||bodies.has(name)||row.length!==10||!row.every(Number.isFinite))
                    throw Error('Invalid trigger '+name);
                engine.buffer(10).set(row);
                const index=api.chaos_trigger();
                if(!index)throw Error('Cannot add trigger '+name);
                bodies.set(name,index);
            }
            const packet=[channels.filters.length,channels.excluded.length];
            for(const [name,...settings] of channels.filters) {
                if(settings.length!==10||!settings.every(Number.isInteger))
                    throw Error('Invalid collision filter '+name);
                packet.push(id(name),...settings);
            }
            for(const [a,b] of channels.excluded)packet.push(id(a),id(b));
            engine.buffer(packet.length).set(packet);
            if(!api.chaos_channels(packet.length))throw Error('Invalid collision channels or exclusions');
            for(const [name,index] of bodies)names.set(index,name);
        },
        response(a,b) {
            const response=api.chaos_response(id(a),id(b));
            if(response<0)throw Error('Unknown collision body');
            return ['ignore','overlap','block'][response];
        },
        overlapping(a,b) {
            const slot=name=>name==="$player"?0:id(name);
            return !!api.chaos_overlap(slot(a),slot(b));
        },
        drainOverlaps() {
            if(!bodies.size)return {events:[],dropped:0};
            const count=api.chaos_drain_overlaps(), data=engine.buffer(2+count*5);
            const counter=i=>data[i]+65536*data[i+1];
            const events=[];
            for(let i=2;i<data.length;i+=5) {
                events.push({type:data[i]?'BeginOverlap':'EndOverlap',
                    trigger:names.get(data[i+1]),body:data[i+2]===0?"$player":names.get(data[i+2]),tick:counter(i+3)});
            }
            return {events,dropped:counter(0)};
        },
        raycast(channel,origin,direction,limit,ignore=null) {
            if(!Number.isInteger(channel)||channel<0||channel>=64||!vector(origin)||!vector(direction)||
               Math.hypot(...direction)<1e-8||!Number.isFinite(limit)||limit<0||limit>1e6)
                throw Error('Invalid channel ray');
            engine.buffer(7).set([...origin,...direction,limit]);
            const index=api.chaos_trace(channel,ignore===null?0:id(ignore));
            if(index<0)return null;
            const data=engine.buffer(7);
            return {body:names.get(index)??null,index,point:Array.from(data.subarray(0,3)),
                normal:Array.from(data.subarray(3,6)),distance:data[6]};
        }
    });
}
