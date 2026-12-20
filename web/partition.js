// The Rust stream owns residency, byte budgets and actor state. This adapter
// holds the backing source and only transfers ranges authorized by the stream.
class PartitionPages {
    constructor(engine){
        this.engine=engine;
        this.opening=null;
        this.source=null;
        this.reading=new Set();
        this.lastError=null;
    }
    retire(){
        this.source?.close();
        this.source=null;
        for(const group of this.reading)group.controller.abort();
        this.reading.clear();
        this.lastError=null;
    }
    reset(){
        this.opening?.close();
        this.opening=null;
        this.retire();
    }
    bytes(n){
        const b=this.engine.buffer(Math.max(256,Math.ceil(n/4)));
        return new Uint8Array(b.buffer,b.byteOffset,n);
    }
    async mount(input){
        const e=this.engine;
        e.assertActive();
// @if city_stream
        if(input!==null)e.city.requireFree();
// @end
        if(input===null){
            this.reset();
            e.api.wp_unmount();
            e.reset=true;
            return null;
        }
        const source=input instanceof PageSource?input:new PageSource(input);
        if(source===this.source||source===this.opening)throw new Error("PageSource already attached.");
        this.opening?.close();
        this.opening=source;
        const live=()=>{
            e.assertActive();
            if(this.opening!==source)throw new Error("Partition load cancelled.");
        };
        try{
            // A custom reader may reuse its storage on the next read.
            const header=new Uint8Array(await source.get(0,64));
            live();
            this.bytes(64).set(header);
            const prefix=e.api.wp_directory();
            if(!prefix)throw new Error("Invalid SCPART directory header.");
            const h=new DataView(header.buffer);
            const size=h.getUint32(12,true);
            if(source.size!==undefined&&source.size!==size)throw new Error("SCPART file size mismatch.");
            const directory=await source.get(64,prefix-64);
            live();
            const bytes=this.bytes(prefix);
            bytes.set(header);
            bytes.set(directory,64);
            const generation=e.api.wp_mount(prefix)>>>0;
            if(!generation)throw new Error("Invalid SCPART directory or missing matching level meshes.");
            // The previous source stays live until validation and installation
            // both succeed, including while a replacement is downloading.
            this.retire();
            this.source=source;
            e.reset=true;
            return Object.freeze({generation,cells:h.getUint32(16,true),cellSize:h.getFloat32(20,true),
                proxies:h.getUint32(24,true),actors:h.getUint32(28,true),bytes:size,initialBytes:prefix});
        }catch(error){source.close();throw error;}
        finally{if(this.opening===source)this.opening=null;}
    }
    pump(){
        const source=this.source;
        if(!source)return;
        const e=this.engine;
        // A camera cut or smaller budget can cancel tickets before completion.
        // Keep a coalesced transfer alive if even one of its cells still matters.
        for(const group of this.reading){
            if(!group.jobs.some(job=>e.api.wp_pending(...job))){
                this.reading.delete(group);
                group.controller.abort();
            }
        }
        const count=e.api.wp_requests();
        if(!count)return;
        const b=e.buffer(5*count);
        const words=new Uint32Array(b.buffer,b.byteOffset,5*count);
        const jobs=[];
        for(let i=0;i<words.length;i+=5)jobs.push(Array.from(words.subarray(i,i+5)));
        jobs.sort((a,b)=>a[3]-b[3]);
        for(let i=0;i<count&&source===this.source;){
            const [,,,start,n]=jobs[i];
            let j=i+1,end=start+n;
            while(j<count&&jobs[j][3]===end&&end+jobs[j][4]-start<=512*1024){
                end+=jobs[j++][4];
            }
            const group={jobs:jobs.slice(i,j),controller:new AbortController()};
            this.reading.add(group);
            this.read(source,group,start,end-start);
            i=j;
        }
    }
    async read(source,group,start,length){
        const e=this.engine;
        let result,problem;
        try{result=await source.get(start,length,group.controller.signal);}
        catch(error){problem=error;}
        if(!this.reading.delete(group)||e.disposed||source!==this.source)return;
        for(const job of group.jobs){
            if(!e.api.wp_pending(...job))continue;
            const [,,cell,offset,n]=job;
            let copied=0;
            if(result){
                try{
                    this.bytes(n).set(result.subarray(offset-start,offset-start+n));
                    copied=n;
                }catch(error){problem=error;}
            }
            const code=e.api.wp_reply(...job,copied);
            if(code<0)this.lastError="SCPART cell "+cell+" failed"+(problem?.message?" ("+problem.message+")":" validation.");
        }
    }
    stats(){
        const e=this.engine;
        e.assertActive();
        e.api.wp_stats();
        const b=e.buffer();
        const u=new Uint32Array(b.buffer,b.byteOffset,41);
        const total=i=>u[i]+u[i+1]*4294967296;
        return {mounted:u[0]!==0,generation:u[0],cells:u[1],sourceActors:u[2],candidates:u[3],
            wanted:u[4],resident:u[5],pending:u[6],requested:u[7],loaded:u[8],evicted:u[9],
            canceled:u[10],faults:u[11],limited:u[12],actors:u[13],proxies:u[14],proxyCells:u[15],
            fallbacks:u[16],bytes:u[17],bytesRead:u[18],overrides:u[19],totalRead:total(20),
            totalEvictions:total(22),totalRequests:total(24),totalFaults:total(26),
            supports:u[38],movers:u[39],promoted:u[40],reads:this.source?.reads??0,received:this.source?.received??0,lastError:this.lastError,
            budget:{near:b[28],far:b[29],hysteresis:b[30],cells:u[31],actors:u[32],bytes:u[33],
                proxies:u[34],requests:u[35],pending:u[36],transferBytes:u[37]}};
    }
    configure(changes){
        const {mounted,budget:b}=this.stats();
        if(!mounted)throw new Error("Mount a partition before setting its budget.");
        if(!changes||typeof changes!=="object"||Array.isArray(changes))throw new TypeError("Expected partition budget.");
        for(const [name,value] of Object.entries(changes)){
            if(!Object.hasOwn(b,name)||!Number.isFinite(value)||value<0||value>0x7fffffff||
                (!["near","far","hysteresis"].includes(name)&&!Number.isInteger(value)))
                throw new RangeError("Invalid partition option "+name);
            b[name]=value;
        }
        if(!this.engine.api.wp_config(b.near,b.far,b.hysteresis,b.cells,b.actors,b.bytes,
            b.proxies,b.requests,b.pending,b.transferBytes))throw new RangeError("Invalid partition budget.");
    }
    find(x,z){
        this.engine.assertActive();
        if(![x,z].every(i=>Number.isInteger(i)&&i>=-2147483648&&i<=2147483647))
            throw new RangeError("Expected signed cell coordinates.");
        const id=this.engine.api.wp_find(x,z);
        return id<0?null:id;
    }
    checked(...ids){
        this.engine.assertActive();
        if(!ids.every(n=>Number.isInteger(n)&&n>=0&&n<=0xffffffff))
            throw new RangeError("Invalid partition index.");
        return this.engine.api;
    }
    point(world){
        if(!world||world.length!==3||!Array.from(world).every(Number.isFinite))
            throw new RangeError("Expected three finite world coordinates.");
        return Array.from(world);
    }
    linkCell(cell,{structural,support=0,horizon}){
        const api=this.checked(cell,structural,support);
        if(!Number.isFinite(horizon)||!api.wp_link(cell,structural,support,horizon))
            throw new RangeError("Invalid partition hierarchy or support records.");
    }
    cellLevel(cell){
        const code=this.checked(cell).wp_level(cell);
        return ["culled","horizon","proxy","fallback","detail"][code]??null;
    }
    setOrigin(world){
        if(!this.checked().wp_origin(...this.point(world)))
            throw new RangeError("Invalid origin or unmounted partition.");
    }
    localPosition(world){
        if(!this.checked().wp_relative(...this.point(world)))
            throw new Error("Mount a partition first.");
        return Array.from(this.engine.buffer().subarray(0,3));
    }
    handoff(cell,local,world){
        if(!this.checked(cell,local).wp_handoff(cell,local,...this.point(world)))
            throw new RangeError("Invalid placement, unavailable source actor or full pool.");
    }
    actorGrid(cell,local){
        if(!this.checked(cell,local).wp_grid(cell,local))return null;
        const b=this.engine.buffer();
        return Array.from(new Int32Array(b.buffer,b.byteOffset,2));
    }
    returnActor(cell,local){
        return !!this.checked(cell,local).wp_home(cell,local);
    }
    edit(cell,local,opts){
        const e=this.engine;
        e.assertActive();
        if(![cell,local].every(i=>Number.isInteger(i)&&i>=0&&i<=0xffffffff)||!local)
            throw new RangeError("Invalid cell or local actor ID.");
        let flags=0,values=[0,0,0,0,0,0,0];
        if(opts!==null){
            if(!opts||typeof opts!=="object"||Object.keys(opts).some(k=>k!=="material"&&k!=="hidden"))
                throw new TypeError("Expected a visibility or material edit.");
            if(Object.hasOwn(opts,"hidden")){
                if(typeof opts.hidden!=="boolean")throw new TypeError("Expected boolean visibility.");
                flags=opts.hidden?2:1;
            }
            if(Object.hasOwn(opts,"material")){
                const m=opts.material;
                const keys=["color","rough","roughness","metal","glow","texture"];
                if(!m||typeof m!=="object"||Object.keys(m).some(k=>!keys.includes(k))||
                    ("rough" in m&&"roughness" in m))throw new TypeError("Invalid material fields.");
                const {color,roughness=0.5,rough=roughness,metal=0,glow=0,texture=-1}=m;
                if((!Array.isArray(color)&&!ArrayBuffer.isView(color))||color.length!==3)
                    throw new TypeError("A material needs three color components.");
                values=[color[0],color[1],color[2],rough,metal,glow,texture];
                if(!values.every(Number.isFinite)||!Number.isInteger(texture)||texture < -6||texture>6)
                    throw new RangeError("Invalid material values.");
                flags|=4;
            }
            if(!flags)throw new TypeError("Empty partition edit. Pass null to clear.");
        }
        const result=e.api.wp_edit(cell,local,flags,...values);
        if(result<0)throw new RangeError("Invalid partition actor or material.");
        return Boolean(result);
    }
    save(){
        this.engine.assertActive();
        const n=this.engine.api.wp_save();
        if(!n)throw new Error("No partition is mounted.");
        return this.bytes(n).slice();
    }
    restore(input){
        this.engine.assertActive();
        // SCSTAT contains a 24-byte header and up to 131072 40-byte edits.
        const data=input instanceof ArrayBuffer?new Uint8Array(input):input;
        if(!(data instanceof Uint8Array)||data.length<24||data.length>24+40*131072)
            throw new RangeError("Invalid partition state.");
        this.bytes(data.length).set(data);
        if(!this.engine.api.wp_restore(data.length))throw new Error("Invalid state or wrong partition.");
    }
}
