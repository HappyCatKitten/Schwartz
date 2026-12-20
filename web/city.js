// The file is never downloaded wholesale. Limit even a corrupt gzip stream
// to the exact number of bytes reserved by the Rust planner.
async function cityInflate(bytes,length,signal){
    signal.throwIfAborted();
    const reader=new Blob([bytes]).stream().pipeThrough(new DecompressionStream("gzip")).getReader();
    const out=new Uint8Array(length);
    let at=0;
    try{
        for(;;){
            const {done,value}=await reader.read();
            signal.throwIfAborted();
            if(done)break;
            if(at+value.byteLength>length)throw new Error("Oversized city page.");
            out.set(value,at);
            at+=value.byteLength;
        }
    }finally{
        if(at!==length)await reader.cancel().catch(()=>{});
        reader.releaseLock();
    }
    if(at!==length)throw new Error("Short city page.");
    return out;
}

// Fixed arrays hold the current working set. All mip levels are filtered by
// the offline cooker, so reusing one slot never regenerates the entire atlas.
class CityTextures {
    constructor(device,side,layers){
        this.device=device;
        this.side=side;
        this.layers=layers;
        this.items=[];
    }
    async prepare(){
        const d=this.device,g=d.gl;
        const allocate=()=>{
            for(let i=0;i<6;i++){
                const table=i===5, n=i<3&&this.layers?this.side:1;
                const layers=i<3?Math.max(1,this.layers):1;
                const levels=1+Math.log2(n),srgb=i===0||i===2||i===3;
                // 1 header + 3 texels per material + actor zero, padded to rows of 256.
                const rows=13;
                if(d.surfaces){
                    this.items[i]=table?d.surfaces.image(38,256,rows,1,"rgba32float"):
                        d.surfaces.image(33+i,n,n,layers,srgb?"rgba8unorm-srgb":"rgba8unorm",levels);
                }else{
                    const target=table?g.TEXTURE_2D:g.TEXTURE_2D_ARRAY;
                    const image=this.items[i]=g.createTexture();
                    g.bindTexture(target,image);
                    if(table)g.texStorage2D(target,1,g.RGBA32F,256,rows);
                    else g.texStorage3D(target,levels,srgb?g.SRGB8_ALPHA8:g.RGBA8,n,n,layers);
                    g.texParameteri(target,g.TEXTURE_MIN_FILTER,table?g.NEAREST:g.LINEAR_MIPMAP_LINEAR);
                    g.texParameteri(target,g.TEXTURE_MAG_FILTER,table?g.NEAREST:g.LINEAR);
                    if(!table&&d.aniso)g.texParameterf(target,d.aniso.TEXTURE_MAX_ANISOTROPY_EXT,
                        Math.min(8,g.getParameter(d.aniso.MAX_TEXTURE_MAX_ANISOTROPY_EXT)));
                    if(!image||g.getError()!==g.NO_ERROR)throw new Error("Cannot allocate the city texture arrays.");
                }
            }
        };
        if(d.surfaces)await d.surfaces.checked(allocate);
        else allocate();
    }
    install(){
        const d=this.device;
        this.original=this.items.map((item,i)=>{
            const old=d.textures[i+33];
            d.textures[i+33]=item;
            return old;
        });
        if(d.surfaces)d.bindings=Object.create(null);
    }
    dispose(){
        const d=this.device;
        this.items.forEach((value,i)=>{
            if(this.original)d.textures[i+33]=this.original[i];
            if(d.surfaces)value.tex.destroy();
            else d.gl.deleteTexture(value);
        });
        if(this.original&&d.surfaces)d.bindings=Object.create(null);
        this.items=[];
        this.original=null;
    }
    table(data){
        const d=this.device,g=d.gl;
        if(data.length!==13*1024)throw new Error("Unexpected city material table.");
        if(d.surfaces){
            d.gpu.queue.writeTexture({texture:this.items[5].tex},data,{bytesPerRow:4096},[256,13]);
            d.renderGraph?.upload(38,data.byteLength);
        }else{
            g.bindTexture(g.TEXTURE_2D,this.items[5]);
            g.texSubImage2D(g.TEXTURE_2D,0,0,0,256,13,g.RGBA,g.FLOAT,data);
        }
    }
    layer(slot,data){
        const d=this.device,g=d.gl;
        if(slot>=this.layers||data.length!==(4*this.side*this.side-1)*4)return false;
        let off=0;
        for(let i=0;i<3;i++){
            const item=this.items[i];
            if(!d.surfaces)g.bindTexture(g.TEXTURE_2D_ARRAY,item);
            for(let k=0,n=this.side;n>=1;k++,n>>=1){
                const rgba=data.subarray(off,off+n*n*4);
                if(d.surfaces)d.gpu.queue.writeTexture(
                    {texture:item.tex,mipLevel:k,origin:[0,0,slot]},rgba,{bytesPerRow:4*n},[n,n,1]);
                else g.texSubImage3D(g.TEXTURE_2D_ARRAY,k,0,0,slot,n,n,1,g.RGBA,g.UNSIGNED_BYTE,rgba);
                off+=rgba.length;
            }
            d.renderGraph?.upload(33+i,data.length/3);
        }
        return d.surfaces?!d.error:g.getError()===g.NO_ERROR;
    }
}

class CityPages {
    constructor(engine){
        this.engine=engine;
        this.opening=null;
        this.source=null;
        this.textures=null;
        this.jobs=new Map();
        this.cache=new Map();
    }
    requireFree(){
        if(this.source||this.opening)throw new Error("Unmount the streamed city first.");
    }
    retire(){
        this.source?.close();
        this.source=null;
        for(const job of this.jobs.values())job.controller.abort();
        this.jobs.clear();
        this.cache.clear();
        this.cacheBytes=this.cacheHits=this.cacheSaved=0;
        this.textures?.dispose();
        this.textures=null;
        this.previous=null;
        this.velocity=[0,0,0];
        this.lastError=null;
    }
    reset(clear=false){
        this.opening?.close();
        this.opening=null;
        this.retire();
        this.engine.api?.city_forget(+clear);
    }
    async mount(input,options={}){
        const e=this.engine, api=e.api;
        e.assertActive();
        if(input===null){
            const before=!!this.source;
            this.reset(true);
            if(before)e.readScene();
            return null;
        }
        if(e.loadingSurfaces)throw new Error("Wait for the surface import to finish.");
        const config={near:175,far:1500,lookahead:80,cells:24,meshes:192,layers:96,
            geometryBytes:64<<20,textureBytes:96<<20,instances:65536,proxies:24576,
            pending:12,stagingBytes:32<<20,cacheBytes:16<<20,requests:12,uploads:6,uploadBytes:4<<20};
        for(const [key,value] of Object.entries(options)){
            if(!Object.hasOwn(config,key)||!Number.isFinite(value)||value<0||value>2**30||
               (!["near","far","lookahead"].includes(key)&&!Number.isInteger(value)))
                throw new RangeError("Invalid city budget option "+key);
            config[key]=value;
        }
        if(!config.requests||!config.uploads||!config.uploadBytes||config.requests>64||config.uploads>64||
           config.cacheBytes>(256<<20))
            throw new RangeError("Invalid city transfer limits.");
        const source=input instanceof PageSource?input:new PageSource(input);
        if(source===this.source||source===this.opening)throw new Error("City source already in use.");
        this.opening?.close();
        this.opening=source;
        const signal=source.controller.signal;
        let textures;
        try{
            // A custom reader may reuse its storage on the next range.
            const header=new Uint8Array(await source.get(0,32));
            const view=new DataView(header.buffer,header.byteOffset,32);
            const offset=Number(view.getBigUint64(8,true)),size=view.getUint32(16,true),raw=view.getUint32(20,true);
            if(new TextDecoder().decode(header.subarray(0,8))!=="SCCITY\0\x01"||
               !Number.isSafeInteger(source.size)||offset<32||offset+size!==source.size||
               !size||size>24*1024**2||!raw||raw>64*1024**2||view.getUint32(28,true))
                throw new Error("Invalid SCCITY header or file size.");
            const directory=await cityInflate(await source.get(offset,size),raw,signal);
            signal.throwIfAborted();
            const b=e.buffer(Math.ceil((raw+32)/4)), data=new Uint8Array(b.buffer,b.byteOffset,b.byteLength);
            data.set(header);
            data.set(directory,32);
            if(!api.city_prepare(source.size,raw+32,config.near,config.far,config.lookahead,config.cells,
                config.meshes,config.layers,config.geometryBytes,config.textureBytes,config.instances,
                config.proxies,config.pending,config.stagingBytes))throw new Error("Invalid city directory or budget.");
            textures=new CityTextures(e.device,...e.buffer(2));
            await textures.prepare();
            signal.throwIfAborted();
            e.assertActive();
            if(!api.city_commit())throw new Error("City load was replaced.");
            e.partition.reset();
// @if virtual_geometry
            e.virtual.reset();
// @end
// @if texture_stream
            e.texturePages.reset();
// @end
            this.retire();
            this.source=source;
            this.config=config;
            this.textures=textures;
            textures.install();
            textures=null;
            e.readScene();
            this.opening=null;
            this.tick(0,false);
            return this.stats();
        }catch(error){
            textures?.dispose();
            if(this.opening===source){
                this.opening=null;
                api.city_discard();
            }
            source.close();
            throw error;
        }
    }
    // Compressed, validated pages only. This cache belongs to one open
    // archive and never stores decoded geometry or a copy of the full file.
    // The entry limit bounds overhead for tiny placement records.
    remember(key,encoded){
        if(!encoded||encoded.byteLength>this.config.cacheBytes)return;
        while(this.cache.size>=2048||this.cacheBytes+encoded.byteLength>this.config.cacheBytes){
            const oldest=this.cache.keys().next().value;
            this.cacheBytes-=this.cache.get(oldest).byteLength;
            this.cache.delete(oldest);
        }
        // Detach the member from its coalesced range or source array.
        this.cache.set(key,new Uint8Array(encoded));
        this.cacheBytes+=encoded.byteLength;
    }
    async read(group){
        const {controller,jobs,offset,size}=group,source=this.source;
        const fail=(job,error)=>{
            if(this.jobs.get(job.ticket)!==job||source!==this.source)return;
            this.lastError=String(error.message||error);
            this.engine.api.city_failed(job.key,job.ticket);
            this.jobs.delete(job.ticket);
        };
        let compressed;
        try{
            compressed=group.cached??await source.get(offset,size,controller.signal);
        }catch(error){
            for(const job of jobs)fail(job,error);
            return;
        }
        // Keep failures and checksums local to a single member of the range.
        await Promise.all(jobs.map(async job=>{
            if(job.controller.signal.aborted)return;
            try{
                const start=job.offset-offset;
                const encoded=compressed.subarray(start,start+job.size);
                job.data=await cityInflate(encoded,job.raw,job.controller.signal);
                if(!group.cached&&job.size<=this.config.cacheBytes)job.encoded=encoded;
            }catch(error){fail(job,error);}
        }));
    }
    issue(){
        // Refill in batches. Issuing each individual free ticket immediately
        // splits almost every texture from its adjacent mesh under latency.
        const threshold=Math.min(6,this.config.requests,Math.ceil(this.config.pending/2));
        if(this.config.pending-this.jobs.size<threshold)return;
        const e=this.engine, n=e.api.city_request(this.config.requests);
        if(!n)return;
        const buffer=e.buffer(n*7),words=new Uint32Array(buffer.buffer,buffer.byteOffset,buffer.length);
        const queue=[];
        for(let i=0;i<words.length;i+=7){
            const [key,ticket,lo,hi,size,raw,kind]=words.subarray(i,i+7);
            const job={ticket,key,offset:lo+hi*4294967296,size,raw,kind,controller:new AbortController()};
            this.jobs.set(ticket,job);
            const cached=this.cache.get(key);
            if(cached){
                this.cache.delete(key);
                this.cache.set(key,cached);
                this.cacheHits++;
                this.cacheSaved+=cached.byteLength;
                this.read({jobs:[job],offset:job.offset,cached});
            }else queue.push(job);
        }
        // Neighbours share a read only if every byte was independently
        // admitted. In particular never read across a gap in a sparse file.
        queue.sort((a,b)=>a.offset-b.offset);
        const groups=[];
        for(const job of queue){
            let group=groups.at(-1);
            if(!group||group.offset+group.size!==job.offset||group.size+job.size>512*1024){
                group={controller:new AbortController(),offset:job.offset,size:0,jobs:[]};
                groups.push(group);
            }
            group.size+=job.size;
            group.jobs.push(job);
            job.controller.signal.addEventListener("abort",()=>{
                if(group.jobs.every(j=>j.controller.signal.aborted))group.controller.abort();
            },{once:true});
        }
        for(const group of groups)this.read(group);
    }
    tick(dt,issue=true){
        const e=this.engine,{api}=e;
        if(!this.source)return;
        const {config:c}=this,pos=e.camera.slice(0,3);
        if(this.previous&&dt>0&&dt<=0.25){
            const delta=pos.map((x,i)=>x-this.previous[i]);
            const jumped=Math.hypot(...delta)>Math.min(c.near*0.75,100);
            const a=1-Math.exp(-dt*7);
            this.velocity=delta.map((d,i)=>jumped?0:this.velocity[i]*(1-a)+a*d/dt);
        }else this.velocity=[0,0,0];
        this.previous=pos;
        api.city_update(...pos,...this.velocity.map(x=>x*0.6));
        let issued=0,bytes=0;
        for(const [ticket,job] of this.jobs){
            if(!api.city_pending(job.key,ticket)){
                this.jobs.delete(ticket);
                job.controller.abort();
                job.data=job.encoded=null;
                continue;
            }
            // One item larger than the soft per-frame quota may advance
            // alone. The Rust staging reservation remains a hard cap.
            if(!job.data||issued>=c.uploads||(issued&&bytes+job.raw>c.uploadBytes))continue;
            this.jobs.delete(ticket);
            const b=e.buffer(Math.ceil(job.raw/4));
            new Uint8Array(b.buffer,b.byteOffset,job.raw).set(job.data);
            job.data=null;
            const result=api.city_finish(job.key,ticket,job.raw);
            if(result===2)this.lastError="Rejected city page "+job.key;
            else if(result===1)this.remember(job.key,job.encoded);
            job.encoded=null;
            issued++;
            bytes+=job.raw;
        }
        const table=api.city_table();
        if(table)this.textures.table(e.buffer(table));
        const result=api.city_publish();
        if(!result)throw new Error("Cannot publish city instances.");
        if(result===2)e.reset=true;
        if(issue)this.issue();
    }
    stats(){
        if(!this.source)return {mounted:false};
        const e=this.engine;
        e.api.city_stats();
        const b=e.buffer(28),u=new Uint32Array(b.buffer,b.byteOffset,b.length);
        const large=i=>u[i]+u[i+1]*4294967296;
        return {mounted:true,moving:b[27],cells:b[0],sourceMeshes:b[1],sourceLayers:b[2],wanted:b[3],resident:b[4],
            visible:b[5],proxies:b[6],limited:b[7],omitted:b[8],instances:b[9],meshes:b[10],layers:b[11],
            materials:b[12],geometryBytes:b[13],textureBytes:b[14],stagingBytes:b[15],pending:b[16],
            evicted:large(17),canceled:large(19),faults:large(21),bytesRead:large(23),uploaded:large(25),
            cacheBytes:this.cacheBytes,cacheEntries:this.cache.size,cacheHits:this.cacheHits,
            cacheSaved:this.cacheSaved,reads:this.source.reads,received:this.source.received,
            size:this.source.size,lastError:this.lastError};
    }
}

Schwartz.prototype.mountCity=async function(source,options){
    this.assertActive();
// @if jobs
    source=this.jobs.source(source);
// @end
    return this.city.mount(source,options);
};
// Moving objects use source mesh indices. Rust filters unavailable models
// and rebuilds just this small field, keeping static block indices intact.
Schwartz.prototype.setCityInstances=function(rows){
    this.assertActive();
    if(!this.city.source)throw new Error("Mount a city before setting moving instances.");
    if(!(rows instanceof Float32Array)||rows.length%16||rows.length>65536)
        throw new RangeError("Expected up to 4096 packed city instances.");
    if(rows.length)this.buffer(rows.length).set(rows);
    if(!this.api.city_moving(rows.length))throw new RangeError("Invalid moving city instances.");
};
Schwartz.prototype.cityCoverage=function(){
    this.assertActive();
    const length=this.api.city_coverage();
    return length?this.buffer(length).slice():new Float32Array();
};
Schwartz.prototype.cityStats=function(){
    this.assertActive();
    return this.city.stats();
};
