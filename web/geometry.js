// The concrete cache, cuts, validation and graphics submission are in Rust.
// This adapter only performs asynchronous range reads and transfers bytes.
class GeometryPages {
    constructor(engine){
        this.engine=engine;
        this.sources=new Map();
        this.opening=new Map();
        this.lastError=null;
        this.generation=0;
// @if delivery
        this.deliveryReads=new Set();
// @end
    }
    reset(){
        for(const entry of this.sources.values())entry.source.close();
        for(const source of this.opening.values())source.close();
        this.sources.clear();this.opening.clear();
        this.lastError=null;
        this.generation++;
    }
    remove(slot){
        this.opening.get(slot)?.close();this.opening.delete(slot);
        this.sources.get(slot)?.source.close();this.sources.delete(slot);
    }
    copy(data) {
        const b=this.engine.buffer(Math.max(256,Math.ceil(data.length/4)));
        new Uint8Array(b.buffer,b.byteOffset,data.length).set(data);
    }
    async mount(slot,input,install=this.engine.api.vg_mount){
        if(!Number.isInteger(slot)||slot<0||slot>=256)throw new RangeError("Invalid custom mesh slot.");
        const e=this.engine;
        e.assertActive();
// @if city_stream
        e.city.requireFree();
// @end
        this.opening.get(slot)?.close();
        const source=input instanceof PageSource?input:new PageSource(input);
        this.opening.set(slot,source);
        const live=()=>{
            e.assertActive();
            if(this.opening.get(slot)!==source)throw new Error("Geometry load cancelled.");
        };
        try{
            const header=await source.get(0,64);
            live();
            this.copy(header);
            const prefix=e.api.vg_directory();
            if(!prefix)throw new Error("Invalid SCMESH directory header.");
            const h=new DataView(header.buffer,header.byteOffset,64);
            const size=h.getUint32(12,true);
            if(source.size!==undefined&&source.size!==size)throw new Error("SCMESH file size mismatch.");
            const directory=await source.get(64,prefix-64);
            live();
            const r=new DataView(directory.buffer,directory.byteOffset,64);
            const offset=r.getUint32(48,true),length=r.getUint32(52,true);
            if(offset!==prefix||length===0||length>12*1024*1024||offset+length>size)
                throw new Error("Invalid SCMESH coarse page.");
            const root=await source.get(offset,length);
            live();
            const t=e.buffer(Math.max(256,Math.ceil((prefix+length)/4)));
            const bytes=new Uint8Array(t.buffer,t.byteOffset,prefix+length);
            bytes.set(header);bytes.set(directory,64);bytes.set(root,prefix);
            const generation=install(slot,prefix,length)>>>0;
            if(!generation)throw new Error("Invalid mesh directory, coarse page or insufficient geometry budget.");
            this.sources.get(slot)?.source.close();
            this.sources.set(slot,{source,generation});
            this.lastError=null;
            e.reset=true;
            return Object.freeze({slot,kind:100+slot,generation,pages:h.getUint32(8,true),
                bytes:size,triangles:h.getUint32(16,true),initialBytes:prefix+length});
        }catch(error){source.close();throw error;}
        finally{if(this.opening.get(slot)===source)this.opening.delete(slot);}
    }
    service(){
        if(!this.sources.size)return;
// @if delivery
        // A group keeps its range alive until its last wanted page leaves.
        // Remove retired tickets permanently, even if a later camera returns.
        for(const group of this.deliveryReads){
            for(const job of group.live){
                if(group.generation!==this.generation||!this.engine.api.vg_delivery_pending(...job)){
                    group.live.delete(job);
                    group.decoding.get(job)?.abort();
                }
            }
            if(!group.live.size)group.controller.abort();
        }
// @end
        const count=this.engine.api.vg_requests();
        if(!count)return;
        const buf=this.engine.buffer(5*count);
        const words=new Uint32Array(buf.buffer,buf.byteOffset,5*count);
        const jobs=[];
        for(let i=0;i<words.length;i+=5)jobs.push(Array.from(words.subarray(i,i+5)));
        jobs.sort((a,b)=>a[0]-b[0]||a[3]-b[3]);
        for(let i=0;i<jobs.length;){
            const [slot,generation,,offset,n]=jobs[i];
            const record=this.sources.get(slot);
            if(!record||record.generation!==generation){i++;continue;}
            let end=offset+n,j=i+1;
            // Siblings and consecutive nodes share a single HTTP transaction.
            while(j<jobs.length&&jobs[j][0]===slot&&jobs[j][1]===generation&&jobs[j][3]===end
                    &&end+jobs[j][4]-offset<=512*1024){end+=jobs[j][4];j++;}
// @if delivery
            if(record.source.delivery)this.readDelivery(record,offset,end-offset,jobs.slice(i,j));
            else
// @end
            this.read(record,offset,end-offset,jobs.slice(i,j),this.generation);
            i=j;
        }
    }
// @if delivery
    async readDelivery(record,start,n,jobs){
        const e=this.engine,group={generation:this.generation,live:new Set(jobs),
            controller:new AbortController(),decoding:new Map()};
        this.deliveryReads.add(group);
        const live=job=>!e.disposed&&group.generation===this.generation&&group.live.has(job)&&
            this.sources.get(job[0])===record&&e.api.vg_delivery_pending(...job);
        let bytes,problem;
        try{
            try{bytes=await record.source.get(start,n,group.controller.signal);}
            catch(error){problem=error;}
            await Promise.all(jobs.map(async job=>{
                if(!live(job))return;
                const [, ,page,offset,length]=job;
                try{
                    if(!bytes)throw problem;
                    const b=e.buffer();
                    const descriptor=new Uint32Array(b.buffer,b.byteOffset,11);
                    const controller=new AbortController();
                    group.decoding.set(job,controller);
                    const packet=await e.delivery.mesh(descriptor,bytes.subarray(offset-start,offset-start+length),controller.signal);
                    if(!live(job))return;
                    this.copy(packet);
                    if(e.api.vg_delivery_reply(...job,packet.length)<0)
                        this.lastError="Rejected decoded SCMESH page "+page;
                }catch(error){
                    if(!live(job))return;
                    e.api.vg_reply(...job,0);
                    this.lastError=error.message;
                }finally{group.live.delete(job);group.decoding.delete(job);}
            }));
        }finally{this.deliveryReads.delete(group);}
    }
// @end
    async read(record,start,n,jobs,generation){
        const e=this.engine;
        let result=null,problem=null;
        try{result=await record.source.get(start,n);}
        catch(error){problem=error;}
        if(e.disposed||this.generation!==generation||this.sources.get(jobs[0][0])!==record)return;
        for(const job of jobs){
            const [, ,page,offset,bytes]=job;
            try{
                if(result)this.copy(result.subarray(offset-start,offset-start+bytes));
                const code=e.api.vg_reply(...job,result?bytes:0);
                if(code<0)this.lastError=problem?.message||"Rejected SCMESH page "+page;
            }catch(error){this.lastError=error.message;}
        }
    }
    stats(){
        const e=this.engine;
        e.assertActive();
        e.api.vg_stats();
        const b=e.buffer();
        let reads=0,received=0;
        for(const {source} of this.sources.values()){reads+=source.reads;received+=source.received;}
        return {models:b[0],instances:b[1],sourceTriangles:b[2],triangles:b[3],calls:b[4],pages:b[5],
            tested:b[6],culled:b[7],fallbacks:b[8],limited:b[9],resident:b[10],gpuBytes:b[11],
            requested:b[12],pending:b[13],uploads:b[14],evictions:b[15],uploadedBytes:b[16],
            totalRead:b[17],totalEvictions:b[18],faults:b[19],errorPx:b[20],reads,received,lastError:this.lastError,
// @if geometry_views
            views:{enabled:!!b[27],camera:b[28],shadow:b[29],reflection:b[30],capture:b[31],
                shared:b[32],resident:b[33],requested:b[34],issued:b[35],limited:b[36],
                shadowDraws:b[37],reflectionDraws:b[38],captureDraws:b[39]},
// @end
            budget:{pages:b[21],bytes:b[22],triangles:b[23],errorPx:b[24],uploads:b[25],transferBytes:b[26]}};
    }
    configure(changes){
        const options=this.stats().budget;
        if(!changes||typeof changes!=="object"||Array.isArray(changes))throw new TypeError("Expected geometry budget.");
        for(const [name,value] of Object.entries(changes)){
            if(!Object.hasOwn(options,name)||!Number.isFinite(value)||value<0||value>0x7fffffff||
                (name!=="errorPx"&&!Number.isInteger(value)))throw new RangeError("Invalid geometry option "+name);
            options[name]=value;
        }
        if(!this.engine.api.vg_config(options.pages,options.bytes,options.triangles,options.errorPx,
            options.uploads,options.transferBytes))throw new RangeError("Invalid geometry budget or insufficient root storage.");
    }
    mode(enabled,colors,flush){
        if([enabled,colors,flush].some(x=>typeof x!=="boolean"))throw new TypeError("Expected boolean mode flags.");
        this.engine.assertActive();
        if(!enabled||flush)this.generation++;
// @if delivery
        if(!enabled||flush)for(const group of this.deliveryReads){
            group.controller.abort();
            for(const controller of group.decoding.values())controller.abort();
        }
// @end
        this.engine.api.vg_mode(+enabled,+colors,+flush);
    }
}
