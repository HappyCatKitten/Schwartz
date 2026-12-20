// Cache payload limits. Per-cache budgets remain upper bounds and survive a
// return to independent scheduling. Profile definitions live in Rust.
const streamClients=Object.freeze(["cells","geometry","tiles","lighting","shadows"]);
const streamKeys=["cpuBytes","gpuBytes","networkBytes","work"];
const streamRecord=(keys,values)=>Object.fromEntries(keys.map((name,i)=>[name,values[i]]));
function streamBuffer(engine,n){
    const buffer=engine.buffer();
    return new Uint32Array(buffer.buffer,buffer.byteOffset,n);
}
Schwartz.prototype.streamingProfile=function(profile="balanced"){
    this.assertActive();
    const id=["constrained","balanced","quality"].indexOf(profile);
    if(id<0||!this.api.stream_profile(id))throw new RangeError("Unknown streaming profile");
    const u=streamBuffer(this,9);
    return {...streamRecord(streamKeys,u),priorities:streamRecord(streamClients,u.subarray(4))};
};
Schwartz.prototype.setStreamingBudget=function(settings){
    this.assertActive();
    if(settings===null){
        this.api.stream_config(0);
        return;
    }
    const input=typeof settings==="string"?{profile:settings}:settings;
    const valid=(o,keys)=>o&&typeof o==="object"&&!Array.isArray(o)&&!ArrayBuffer.isView(o)
        &&Object.keys(o).every(k=>keys.includes(k));
    if(!valid(input,["profile","priorities",...streamKeys])||
       (input.priorities!==undefined&&!valid(input.priorities,streamClients)))
        throw new TypeError("Expected a streaming profile and known budget fields.");
    const defaults=this.streamingProfile(input.profile);
    const config={...defaults,...input},weights={...defaults.priorities,...input.priorities};
    const values=[...streamKeys.map(k=>config[k]),...streamClients.map(k=>weights[k])];
    if(values.some(n=>!Number.isInteger(n)||n<0||n>0xffffffff))
        throw new RangeError("Streaming limits and priorities must be unsigned integers.");
    streamBuffer(this,9).set(values);
    if(!this.api.stream_config(1))
        throw new RangeError("Invalid streaming limits or insufficient space for pinned data and pending transfers.");
};
Schwartz.prototype.streamingStats=function(){
    this.assertActive();
    if(!this.api.stream_stats())return null;
    const u=streamBuffer(this,78),sum=a=>a.reduce((x,y)=>x+y,0);
    const list=k=>u.subarray(13+k*5,18+k*5);
    const clients={};
    for(const [i,name] of streamClients.entries()){
        clients[name]={priority:list(0)[i],pinnedCPU:list(1)[i],pinnedGPU:list(2)[i],
            cpuLimit:list(3)[i],gpuLimit:list(4)[i],workLimit:list(5)[i],transferLimit:list(6)[i],
            cpuBytes:list(7)[i],gpuBytes:list(8)[i],work:list(9)[i],transferBytes:list(10)[i],
            pendingBytes:list(11)[i],deferred:list(12)[i]};
    }
    return {
        budget:{...streamRecord(streamKeys,u),priorities:streamRecord(streamClients,list(0))},
        frames:u[4]+u[5]*4294967296,shadowQuality:u[11],tileSlots:u[12],
        firstUsefulMs:this.streamFirstUseful??null,
        peak:{cpuBytes:u[6],gpuBytes:u[7],pendingBytes:u[8],transferBytes:u[9],work:u[10]},
        cpuBytes:sum(list(7))+sum(list(11)),gpuBytes:sum(list(8)),work:sum(list(9)),
        transferBytes:sum(list(10)),pendingBytes:sum(list(11)),clients
    };
};
