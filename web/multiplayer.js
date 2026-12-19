// Transport stays with the application. Each packet is an owned byte array
// so it can be transferred to a worker without detaching Wasm memory.
const matchCleanup = typeof FinalizationRegistry === "function"
    ? new FinalizationRegistry(([api,key])=>api.net_drop(key)) : null;
let matchCode;
async function matchInstance() {
// @if renderer
    throw new Error("Pass engine.api to the constructor in a graphical SDK.");
// @else
    matchCode ??= Promise.resolve(decodePayload(payload.wasm)).then(bytes=>WebAssembly.compile(bytes));
    return WebAssembly.instantiate(await matchCode);
// @end
}
function matchApi(instance) {
    const api=instance?.exports??instance;
    if(typeof api?.net_buffer!=="function") throw new TypeError("Enable the multiplayer module.");
    return api;
}
function matchId(id) {
    if(!Number.isInteger(id)||id<1||id>0xffffffff) throw new RangeError("Invalid entity ID.");
    return id;
}
function matchValue(value) {
    if(!Number.isInteger(value)||value< -2147483648||value>2147483647) throw new RangeError("Expected a signed 32-bit value.");
    return value;
}
function matchPoint(p) {
    if(!(Array.isArray(p)||ArrayBuffer.isView(p))||p.length!==3||![p[0],p[1],p[2]].every(x=>Number.isFinite(x)&&Math.abs(x)<=8000))
        throw new RangeError("Expected a position within 8,000 metres of each axis origin.");
    return [p[0],p[1],p[2]];
}
function matchInput(api,packet) {
    const data=packet instanceof ArrayBuffer ? new Uint8Array(packet) : packet;
    if(!(data instanceof Uint8Array)||data.length<6||data.length>1200) throw new RangeError("Expected a multiplayer packet of 6–1,200 bytes.");
    const src=data.buffer===api.memory.buffer?new Uint8Array(data):data;
    const ptr=api.net_buffer();
    new Uint8Array(api.memory.buffer,ptr,src.length).set(src);
    return src.length;
}
function matchOutput(api,n) {
    if(n<=0) throw new RangeError("Cannot produce packet. Check capacity, input history and connection.");
    const ptr=api.net_bytes();
    return new Uint8Array(api.memory.buffer,ptr,n).slice();
}
function matchMeta(api,n) {
    const ptr=api.net_info();
    return new Float64Array(api.memory.buffer,ptr,n);
}

class MatchEndpoint {
    #api;
    #key;
    constructor(api,key) {
        if(!key) throw new RangeError("Could not create endpoint. Check the welcome packet and available capacity.");
        this.#api=api;
        this.#key=key;
        matchCleanup?.register(this,[api,key],this);
    }
    get api() {
        if(!this.#key) throw new Error("This endpoint has been disposed.");
        return this.#api;
    }
    get key(){ return this.#key; }
    dispose(){
        if(this.#key){
            matchCleanup?.unregister(this);
            this.#api.net_drop(this.#key);
            this.#api=undefined;
            this.#key=0;
        }
    }
    state(){
        const api=this.api;
        if(!api.net_state(this.key,true)) throw new Error("Unknown endpoint.");
        const [tick,people,items]=matchMeta(api,3);
        const data=matchMeta(api,3+(people+items)*10);
        const players=[],objects=[];
        for(let i=0;i<people+items;i++){
            const start=3+i*10;
            const [id,x,y,z,vx,vy,vz,value,epoch,acknowledged]=data.subarray(start,start+10);
            const body={id,position:[x,y,z],velocity:[vx,vy,vz],epoch};
            if(i<people)players.push({...body,score:value,acknowledged});
            else objects.push({...body,value});
        }
        return {tick,players,objects};
    }
}

class MatchServer extends MatchEndpoint {
    static async create(){return new MatchServer(await matchInstance());}
    constructor(instance){
        const api=matchApi(instance);
        super(api,api.net_host());
    }
    #welcome(point,nonce,owner){
        if(typeof nonce!=="bigint"||nonce<1n||nonce>0xffffffffffffffffn)throw new RangeError("Use a nonzero 64-bit BigInt nonce.");
        const api=this.api;
        const packet=matchOutput(api,api.net_join(this.key,...matchPoint(point),nonce,owner));
        return {owner:matchMeta(api,1)[0],packet};
    }
    join(position=[0,0,0],nonce=1n){return this.#welcome(position,nonce,0);}
    welcome(id,nonce=1n){return this.#welcome([0,0,0],nonce,matchId(id)).packet;}
    receive(boundOwner,packet){
        const api=this.api;
        if(api.net_receive(this.key,matchId(boundOwner),matchInput(api,packet))<0) return null;
        const [accepted,duplicates,late]=matchMeta(api,3);
        return {accepted,duplicates,late};
    }
    step(){
        const n=this.api.net_step(this.key);
        if(n<0)throw new Error("Cannot advance server tick.");
        return Array.from(matchMeta(this.api,n));
    }
    get tick(){this.api.net_state(this.key,false);return matchMeta(this.api,2)[0];}
    get snapshotDue(){this.api.net_state(this.key,false);return Boolean(matchMeta(this.api,2)[1]);}
    snapshot(){return matchOutput(this.api,this.api.net_snapshot(this.key));}
    #control(op,id,point=[0,0,0],value=0){
        if(this.api.net_control(this.key,op,op===4?0:matchId(id),...matchPoint(point),matchValue(value))<0)
            throw new RangeError("Invalid entity or server capacity exceeded.");
    }
    disconnect(id){this.#control(0,id);}
    correctPlayer(id,p){this.#control(1,id,p);}
    teleport(id,p){this.#control(2,id,p);}
    setScore(id,value){this.#control(3,id,undefined,value);}
    spawnObject(p,value=0){this.#control(4,0,p,value);return matchMeta(this.api,1)[0];}
    setObject(id,p,value=0){this.#control(5,id,p,value);}
    teleportObject(id,p){this.#control(6,id,p);}
    despawnObject(id){this.#control(7,id);}
}

class MatchClient extends MatchEndpoint {
    static async connect(welcome,lead=6){ return new MatchClient(await matchInstance(),welcome,lead); }
    #owner;
    constructor(instance,welcome,lead=6){
        const api=matchApi(instance);
        if(!Number.isInteger(lead)||lead<0||lead>=32)throw new RangeError("Expected 0 to 31 ticks of input lead.");
        super(api,api.net_connect(matchInput(api,welcome),lead));
        this.#owner=matchMeta(api,1)[0];
    }
    get owner(){return this.#owner;}
    predict(x,z,jump=false){
        if(![x,z].every(t=>Number.isFinite(t)&&Math.abs(t)<=1)||typeof jump!=="boolean")
            throw new RangeError("Expected two normalized movement axes and a boolean jump.");
        return matchOutput(this.api,this.api.net_predict(this.key,x,z,jump));
    }
    reconcile(packet){
        const api=this.api;
        const status=api.net_reconcile(this.key,matchInput(api,packet));
        if(status<0) throw new Error("Invalid snapshot or disconnected player.");
        if(!status) return null;
        const [x,y,z,replayed,snapped]=matchMeta(api,5);
        return {error:[x,y,z],replayed,snapped:Boolean(snapped)};
    }
    local(){
        this.api.net_state(this.key,false);
        const [tick,x,y,z,px,py,pz,vx,vy,vz]=matchMeta(this.api,10);
        return {tick,position:[x,y,z],predicted:[px,py,pz],velocity:[vx,vy,vz]};
    }
    renderTick(delay=9,fraction=0){
        if(!Number.isInteger(delay)||delay<0||delay>255||!Number.isFinite(fraction)||fraction<0||fraction>1)
            throw new RangeError("Expected 0–255 whole ticks and a fraction in [0,1].");
        return this.api.net_render_tick(this.key,delay,fraction);
    }
    #sample(object,id,tick){
        if(!Number.isFinite(tick)||tick<0) throw new RangeError("Expected a nonnegative tick.");
        if(this.api.net_sample(this.key,object,matchId(id),tick)!==1)return null;
        return Array.from(matchMeta(this.api,3));
    }
    samplePlayer(id,tick=this.renderTick()){return this.#sample(false,id,tick);}
    sampleObject(id,tick=this.renderTick()){return this.#sample(true,id,tick);}
}
