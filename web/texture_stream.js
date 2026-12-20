// The root tile stays resident. Only transfer ranges requested by the Rust
// cache, which owns admission, retries, upload budgets and mip fallback.
class TexturePages {
    constructor(engine){
        this.engine=engine;
        this.opening=null;
        this.source=null;
        this.reading=new Set();
        this.image=null;
        this.lastError=null;
    }
    retire(){
        this.source?.close();
        this.source=null;
        this.image=null;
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
    words(){
        const e=this.engine;
        e.assertActive();
        e.api.vt_stats();
        const b=e.buffer();
        return new Uint32Array(b.buffer,b.byteOffset,34);
    }
    options(changes,defaults){
        const u=this.words();
        if(!defaults&&!u[0])throw new Error("Mount a texture before setting its budget.");
        if(!changes||typeof changes!=="object"||Array.isArray(changes)||ArrayBuffer.isView(changes))
            throw new TypeError("Expected a texture budget.");
        const names=["slots","uploads","pending","transferBytes"];
        const values=Array.from(defaults?u.subarray(30,34):u.subarray(26,30));
        for(const [name,value] of Object.entries(changes)){
            const i=names.indexOf(name);
            if(i<0||!Number.isInteger(value)||value<1||value>0xffffffff)
                throw new RangeError("Invalid texture option "+name);
            values[i]=value;
        }
        if(!this.engine.api.vt_validate(...values))throw new RangeError("Invalid texture budget.");
        return values;
    }
    async mount(input,options={}){
        const e=this.engine;
        e.assertActive();
        if(input===null){
            this.reset();
            e.api.vt_unmount();
            e.reset=true;
            return null;
        }
        const budget=this.options(options,true);
        const source=input instanceof PageSource?input:new PageSource(input);
        if(source===this.source||source===this.opening)throw new Error("PageSource already attached.");
        this.opening?.close();
        this.opening=source;
        const live=()=>{
            e.assertActive();
            if(this.opening!==source)throw new Error("Texture load cancelled.");
        };
        try{
            // The first read validates dimensions and bounds the second read.
            // Copy the header before a custom reader can reuse its allocation.
            const header=new Uint8Array(await source.get(0,64));
            live();
            this.bytes(64).set(header);
            const prefix=e.api.vt_directory();
            if(!prefix)throw new Error("Invalid SCTILE header.");
            const h=new DataView(header.buffer),field=offset=>h.getUint32(offset,true);
            const size=field(12),initialBytes=prefix+field(44);
            if(source.size!==undefined&&source.size!==size)throw new Error("SCTILE file size mismatch.");
            const directoryAndRoot=await source.get(64,initialBytes-64);
            live();
            const bytes=this.bytes(initialBytes);
            bytes.set(header);
            bytes.set(directoryAndRoot,64);
            const generation=e.api.vt_mount(prefix,...budget)>>>0;
            if(!generation)throw new Error("Invalid SCTILE directory or root tile.");
            // A rejected replacement must leave the previous source usable.
            this.retire();
            this.source=source;
            this.image=Object.freeze({generation,slot:0,width:field(16),height:field(20),mips:field(24)+1,
                repeat:!!(field(28)&1),srgb:!!(field(28)&2),pages:field(32),tile:field(36),gutter:field(40),
// @if material_tiles
                materials:field(52),format:field(52)?"bc3x4":"rgba8",
                gpuFormat:field(52)&&e.device.imports.tile_bc3()?"bc3-rgba-unorm":"rgba8unorm",
                gpuPageBytes:field(52)&&!e.device.imports.tile_bc3()?field(44)*4:field(44),
// @end
                pageBytes:field(44),bytes:size,directoryBytes:prefix,initialBytes});
            e.reset=true;
            return this.image;
        }catch(error){source.close();throw error;}
        finally{if(this.opening===source)this.opening=null;}
    }
    configure(options){
        const values=this.options(options,false);
        if(!this.engine.api.vt_config(...values))throw new RangeError("Invalid texture budget.");
        this.cancelUnused();
    }
    cancelUnused(){
        for(const group of this.reading){
            if(!group.jobs.some(job=>this.engine.api.vt_pending(...job))){
                this.reading.delete(group);
                group.controller.abort();
            }
        }
    }
    pump(){
        const source=this.source;
        if(!source)return;
        this.cancelUnused();
        const count=this.engine.api.vt_requests();
        if(!count)return;
        const b=this.engine.buffer(5*count);
        const words=new Uint32Array(b.buffer,b.byteOffset,5*count);
        // Copy ticket fields out of shared Wasm storage before starting I/O.
        const jobs=[];
        for(let i=0;i<words.length;i+=5)jobs.push(Array.from(words.subarray(i,i+5)));
        jobs.sort((a,b)=>a[3]-b[3]);
        for(let i=0;i<count&&source===this.source;){
            const [,,,start,n]=jobs[i];
            let j=i+1,end=start+n;
            // Do not fill gaps with unrequested tiles. Bound each HTTP read.
            while(j<count&&jobs[j][3]===end&&end+jobs[j][4]-start<=1024*1024)
                end+=jobs[j++][4];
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
            if(!e.api.vt_pending(...job))continue;
            const [,,page,offset,n]=job;
            let copied=0;
            if(result){
                try{
                    this.bytes(n).set(result.subarray(offset-start,offset-start+n));
                    copied=n;
                }catch(error){problem=error;}
            }
            if(e.api.vt_reply(...job,copied)<0)
                this.lastError="SCTILE page "+page+" failed"+(problem?.message?" ("+problem.message+")":" validation.");
        }
    }
    stats(){
        const u=this.words(),total=i=>u[i]+u[i+1]*4294967296;
        return {mounted:u[0]!==0,generation:u[0],pages:u[1],resident:u[2],bytes:u[3],
            demanded:u[4],wanted:u[5],pending:u[6],ready:u[7],requested:u[8],uploads:u[9],
            evicted:u[10],canceled:u[11],limited:u[12],fallbacks:u[13],faults:u[14],bytesRead:u[15],
            totalRead:total(16),totalRequests:total(18),totalUploads:total(20),
            totalEvictions:total(22),totalFaults:total(24),image:this.image,
            reads:this.source?.reads??0,received:this.source?.received??0,lastError:this.lastError,
            budget:{slots:u[26],uploads:u[27],pending:u[28],transferBytes:u[29]}};
    }
}
