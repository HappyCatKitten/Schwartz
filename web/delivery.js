// This function is also the fixed codec entry point in PageJobs workers.
// The isolated Wasm instance has no live scene, device or access to the
// renderer's memory. Only the SCMESH page decoder uses that instance.
async function decodeDelivery(job,signal,cooperative){
    const pause=()=>new Promise(resolve=>setTimeout(resolve,0));
    if(cooperative)await pause();
    signal.throwIfAborted();
    if(job.op==="mesh"){
        // One pool belongs to one engine. The cooperative path can serve
        // different engines, so hold fallback instances only by weak keys.
        const instances=cooperative?(decodeDelivery.instances??=new WeakMap()):null;
        let api=cooperative?instances.get(job.module):decodeDelivery.api;
        if(!api){
            const deny=()=>{throw new Error("Page decoder attempted rendering.")};
            const gpu=new Proxy({},{get:()=>deny});
            const instance=await WebAssembly.instantiate(job.module,{gpu});
            api=instance.exports;
            if(cooperative)instances.set(job.module,api);
            else decodeDelivery.api=api;
        }
        const n=job.data.length,ptr=api.transfer(Math.ceil(n/4));
        new Uint8Array(api.memory.buffer,ptr,n).set(job.data);
        const length=api.vg_delivery_decode(n);
        if(!length||length!==job.length)throw new Error("Invalid SCMESH worker page.");
        return {data:new Uint8Array(api.memory.buffer,api.transfer(0),length).slice()};
    }
    const out=new Uint8Array(job.length);
    let at=0,from=0;
    for(const [length,encoded,sha256] of job.parts){
        signal.throwIfAborted();
        const bytes=job.data.subarray(from,from+encoded);
        const end=at+length;
        if(encoded===length)out.set(bytes,at);
        else{
            const reader=new Blob([bytes]).stream().pipeThrough(new DecompressionStream("gzip")).getReader();
            let offset=at;
            try{
                for(;;){
                    const {value,done}=await reader.read();
                    if(done)break;
                    signal.throwIfAborted();
                    if(offset+value.length>end)throw new Error("Oversized delivery page.");
                    out.set(value,offset);offset+=value.length;
                }
                if(offset!==end)throw new Error("Truncated delivery page.");
            }finally{await reader.cancel().catch(()=>{});}
        }
        const digest=await crypto.subtle.digest("SHA-256",out.subarray(at,end));
        const actual=Array.from(new Uint8Array(digest),n=>n.toString(16).padStart(2,"0")).join("");
        if(actual!==sha256)throw new Error("Delivery page checksum mismatch.");
        at=end;from+=encoded;
    }
    signal.throwIfAborted();
    if(at!==out.length||from!==job.data.length)throw new Error("Inconsistent delivery block.");
    return {data:out};
}

function deliveryIndex(index,size){
    const digest=s=>typeof s==="string"&&/^[a-f0-9]{64}$/.test(s);
    if(index?.version!==1||!["mesh","texture","cells"].includes(index.kind)||!digest(index.sha256)||
        !Array.isArray(index.parts)||!index.parts.length||index.parts.length>262143||
        (size!==undefined&&index.bytes!==size))throw new Error("Invalid delivery index.");
    let start=0,offset=0;
    const parts=[];
    for(const spec of index.parts){
        if(!Array.isArray(spec)||spec.length!==3||!Number.isInteger(spec[0])||!Number.isInteger(spec[1])||
            spec[1]<1||spec[0]<spec[1]||spec[0]>24<<20||!digest(spec[2]))
            throw new RangeError("Invalid delivery part.");
        parts.push({start,offset,spec:[...spec],id:parts.length,end:start+spec[0]});
        start+=spec[0];offset+=spec[1];
    }
    if(start>=2**31||index.size!==start||index.bytes!==offset)throw new Error("Delivery size mismatch.");
    return parts;
}

function deliveryWait(ms,signal){
    signal.throwIfAborted();
    return new Promise((resolve,reject)=>{
        const id=setTimeout(()=>{signal.removeEventListener("abort",stop);resolve()},ms);
        function stop(){clearTimeout(id);reject(signal.reason)}
        signal.addEventListener("abort",stop,{once:true});
    });
}

class DeliveryReader {
    constructor(owner,input,{index,regions=[]}={}){
        if(!globalThis.crypto?.subtle)throw new Error("Delivery needs Web Crypto. Use HTTPS or localhost.");
        this.owner=owner;
        this.base=owner.engine.jobs.source(input);
        if(!this.base||this.base.delivery)throw new TypeError("Expected an unwrapped delivery range source.");
        this.parts=deliveryIndex(index,this.base.size);
        this.base.size=index.bytes;
        this.size=index.size;
        if(typeof DecompressionStream!=="function"&&this.parts.some(p=>p.spec[1]<p.spec[0]))
            throw new Error("Missing gzip decoder. Use a raw delivery bundle.");
        this.kind=index.kind;
        this.flights=new Set();
        if(!Array.isArray(regions)||regions.length>512)throw new RangeError("Invalid delivery regions.");
        this.regions=regions.map(({center,radius,first=1,count=this.parts.length-first})=>{
            if(!Array.isArray(center)||center.length!==3||!center.every(Number.isFinite)||
               !Number.isFinite(radius)||radius<=0||!Number.isInteger(first)||!Number.isInteger(count)||
               first<1||count<1||first+count>this.parts.length)throw new RangeError("Invalid delivery region.");
            return {center:[...center],radius,first,end:first+count,cursor:first};
        });
    }
    close(){
        this.base.close();
        for(const flight of this.flights)flight.control.abort();
        for(const part of this.parts)this.owner.remove(part);
        this.owner.sources.delete(this);
    }
    locate(at){
        let lo=0,hi=this.parts.length-1;
        while(lo<hi){
            const mid=(lo+hi)>>1;
            if(this.parts[mid].end<=at)lo=mid+1;else hi=mid;
        }
        return lo;
    }
    // Return only when all blocks have passed digest verification. No read
    // can publish partially decoded data or overwrite another reader's cache.
    async read(start,length,signal){
        const end=start+length,output=new Uint8Array(length);
        const pending=new Set(),from=this.locate(start),until=this.locate(end-1)+1;
        const copy=(part,bytes)=>{
            const a=Math.max(start,part.start),b=Math.min(end,part.end);
            output.set(bytes.subarray(a-part.start,b-part.start),a-start);
        };
        for(let i=from;i<until;){
            signal.throwIfAborted();
            const p=this.parts[i];
            if(p.data){
                this.owner.hit(p);
                copy(p,p.data);
                i++;continue;
            }
            if(p.flight&&!p.flight.control.signal.aborted){
                this.owner.count.joined++;
                pending.add(p.flight);i++;continue;
            }
            let j=i+1;
            while(j<until&&!this.parts[j].data&&!this.parts[j].flight&&
                  this.parts[j].end-p.start<=512*1024)j++;
            pending.add(this.launch(i,j,null));i=j;
        }
        if(!pending.size)return output;
        const token={};
        const release=()=>{
            for(const f of pending)if(f.waiters.delete(token)&&!f.waiters.size&&!f.zone&&!f.done)f.control.abort();
        };
        for(const f of pending)f.waiters.add(token);
        let abort;
        const stopped=new Promise((_,reject)=>{
            abort=()=>{release();reject(signal.reason)};
            signal.addEventListener("abort",abort,{once:true});
        });
        try{
            const ready=Promise.all([...pending].map(async f=>{
                const data=await f.promise;
                signal.throwIfAborted();
                for(const p of f.parts){
                    if(p.start>=end||p.end<=start)continue;
                    if(f.warm)this.owner.useWarm(p);
                    copy(p,data.subarray(p.start-f.start,p.end-f.start));
                }
            }));
            await Promise.race([ready,stopped]);
            signal.throwIfAborted();
            return output;
        }finally{signal.removeEventListener("abort",abort);release();}
    }
    launch(i,j,zone){
        const parts=this.parts.slice(i,j),first=parts[0],last=parts.at(-1);
        const f={parts,zone,warm:!!zone,start:first.start,offset:first.offset,control:new AbortController(),
            waiters:new Set(),bytes:last.offset+last.spec[1]-first.offset,length:last.end-first.start};
        for(const p of parts)p.flight=f;
        this.flights.add(f);
        const {owner}=this;
        if(zone){owner.reserved+=f.length;owner.count.prefetched+=parts.length;}
        f.promise=this.load(f).then(data=>{
            f.done=true;
            for(const p of parts){
                p.until=0;
                owner.store(p,data.subarray(p.start-f.start,p.end-f.start),f.warm);
            }
            return data;
        }).catch(error=>{
            if(f.control.signal.aborted){
                owner.count.cancelled++;
                // Suppress speculative thrashing at the edge of a region.
                // A genuine page request never waits for this cooldown.
                if(f.warm)for(const p of parts)p.warmAfter=owner.tick+8;
            }
            else if(!parts.some(p=>p.until>performance.now())){
                owner.count.failed++;
                for(const p of parts)p.until=performance.now()+2000;
            }
            throw error;
        }).finally(()=>{
            for(const p of parts)if(p.flight===f)p.flight=null;
            this.flights.delete(f);
            if(f.warm)owner.reserved-=f.length;
        });
        return f;
    }
    async load(f){
        const {owner}=this,{signal}=f.control;
        if(f.parts.some(p=>p.until>performance.now()))throw new Error("Delivery range in cooldown.");
        let bytes;
        for(let i=0;;i++){
            signal.throwIfAborted();
            owner.count.ranges++;
            try{
                bytes=await this.base.get(f.offset,f.bytes,signal,f.warm?-1:1);
                owner.count.received+=bytes.length;
                break;
            }catch(error){
                if(signal.aborted||i>=owner.budget.retries)throw error;
                await deliveryWait(owner.budget.retryMs*2**i,signal);
                owner.count.retried++;
            }
        }
        const job={op:"unpack",parts:f.parts.map(p=>p.spec),length:f.length,data:new Uint8Array(bytes)};
        const result=await owner.run(job,signal,f.warm?-1:1);
        owner.count[this.kind+"Pages"]+=f.parts.length;
        return result;
    }
    project(camera,direction,distance,capacity){
        for(const zone of this.regions){
            const delta=zone.center.map((v,i)=>v-camera[i]);
            const forward=delta.reduce((sum,v,i)=>sum+v*direction[i],0);
            const t=Math.max(0,Math.min(distance,forward));
            zone.active=Math.hypot(...delta.map((d,i)=>d-t*direction[i]))<=zone.radius;
            if(!zone.active)zone.cursor=zone.first;
        }
        for(const f of this.flights)if(f.zone&&(!f.zone.active||f.length>capacity)){
            f.zone=null;
            if(!f.waiters.size)f.control.abort();
        }
    }
    prefetch(maxBytes,pages){
        for(const zone of this.regions){
            if(!zone.active)continue;
            let i=zone.cursor;
            while(i<zone.end&&(this.parts[i].flight||this.parts[i].data||this.parts[i].until>performance.now()))i++;
            zone.cursor=i;
            if(i===zone.end||this.parts[i].warmAfter>this.owner.tick)continue;
            let j=i;
            while(j<zone.end&&j-i<pages&&!(this.parts[j].warmAfter>this.owner.tick)&&
                  !(this.parts[j].until>performance.now())&&!this.parts[j].flight&&!this.parts[j].data&&
                  this.parts[j].end-this.parts[i].start<=maxBytes)j++;
            if(j===i)continue;
            zone.cursor=j;
            const f=this.launch(i,j,zone);
            f.promise.catch(()=>{});
            return f;
        }
    }
}

class PageDelivery {
    constructor(engine,module){
        this.engine=engine;this.module=module;
        this.sources=new Set();
        this.cache=new Set();
        this.bytes=0;this.reserved=0;this.tick=0;
        this.budget={cacheBytes:8<<20,lookAhead:30,prefetchBytes:256<<10,prefetchPages:4,retries:2,retryMs:50};
        this.limit=this.budget.cacheBytes;
        this.count={received:0,ranges:0,retried:0,failed:0,cancelled:0,hits:0,joined:0,
            prefetched:0,used:0,savedBytes:0,peakBytes:0,meshPages:0,texturePages:0,cellsPages:0,meshes:0};
    }
    configure(settings){
        const max={cacheBytes:256<<20,lookAhead:4096,prefetchBytes:8<<20,prefetchPages:128,retries:4,retryMs:2000};
        if(!settings||typeof settings!=="object"||Array.isArray(settings)||Object.keys(settings).some(k=>
            !Object.hasOwn(max,k)||!Number.isInteger(settings[k])||settings[k]<(k==="retryMs"?1:0)||settings[k]>max[k]))
            throw new RangeError("Invalid delivery budget.");
        Object.assign(this.budget,settings);
        this.trim(this.budget.cacheBytes);
    }
    source(input,options){
        const reader=new DeliveryReader(this,input,options);
        const source=new PageSource(reader);
        this.sources.add(reader);
        source.delivery=reader;
        source.controller.signal.addEventListener("abort",()=>reader.close(),{once:true});
        return source;
    }
    async verify(input,index,signal){
        if(!(input instanceof Uint8Array||input instanceof ArrayBuffer||input instanceof Blob))
            throw new TypeError("Offline validation requires bytes or a Blob.");
        // Verify all pages before mounting an offline installation. Do not
        // evict existing hot pages or fetch an entire online archive.
        const isolated=new PageDelivery(this.engine,null);
        isolated.configure({cacheBytes:0,retries:0});
        const source=isolated.source(input,{index});
        try{
            const parts=source.delivery.parts;
            for(let i=0;i<parts.length;){
                let j=i+1;
                while(j<parts.length&&parts[j].end-parts[i].start<=512*1024)j++;
                await source.get(parts[i].start,parts[j-1].end-parts[i].start,signal);
                i=j;
            }
            return {kind:source.delivery.kind,pages:parts.length,bytes:source.received};
        }finally{source.close();}
    }
    run(deliveryJob,signal,priority){
        return this.engine.jobs.read({deliveryJob},0,deliveryJob.length,signal,priority);
    }
    async mesh(header,payload,signal){
        const bytes=new Uint8Array(44+payload.length);
        bytes.set(new Uint8Array(header.buffer,header.byteOffset,44));
        bytes.set(payload,44);
        const length=4+header[6]*12+header[7]*48;
        const packet=await this.run({op:"mesh",data:bytes,length,module:this.module},signal,1);
        this.count.meshes++;
        return packet;
    }
    hit(p){
        this.cache.delete(p);this.cache.add(p);
        this.count.hits++;
        this.count.savedBytes+=p.spec[1];
        this.useWarm(p);
    }
    useWarm(p){
        if(p.warm){p.warm=false;this.count.used++;}
    }
    remove(p){
        if(this.cache.delete(p)){this.bytes-=p.data.length;p.data=null;}
    }
    trim(limit){
        this.limit=limit;
        while(this.bytes>limit)this.remove(this.cache.values().next().value);
    }
    store(p,data,warm){
        this.remove(p);
        p.warm=warm;
        if(data.length>this.limit)return;
        // A small hot page must never pin the complete grouped response.
        while(this.bytes+data.length>this.limit)this.remove(this.cache.values().next().value);
        p.data=data.slice();this.bytes+=data.length;this.cache.add(p);
        this.count.peakBytes=Math.max(this.count.peakBytes,this.bytes);
    }
    frame(camera){
        if(!this.sources.size)return;
        const [, , ,yaw,pitch]=camera;
        const cos=Math.cos(pitch);
        const heading=[Math.sin(yaw)*cos,Math.sin(pitch),-Math.cos(yaw)*cos];
        const b=this.budget;
        let cpu=b.cacheBytes,network=b.prefetchBytes,work=b.prefetchPages;
// @if stream_budget
        const s=this.engine.streamingStats();
        if(s){
            cpu=Math.min(cpu,Math.max(0,s.budget.cpuBytes-s.cpuBytes));
            network=Math.min(network,s.budget.networkBytes-Math.max(s.pendingBytes,s.transferBytes));
            work=Math.min(work,s.budget.work-s.work);
        }
// @end
        this.trim(cpu);this.tick++;
        const capacity=b.lookAhead&&b.prefetchPages?Math.min(cpu,network):0;
        for(const reader of this.sources)reader.project(camera,heading,b.lookAhead,capacity);
        // Keep a worker available for demand. Outstanding speculation counts
        // against the next frame and current demand always wins the queue.
        if(!work||!b.lookAhead||this.reserved||!cpu)return;
        for(const reader of this.sources){
            if(reader.prefetch(Math.min(network,cpu),work))break;
        }
    }
    stats(){
        return {...this.count,cacheBytes:this.bytes,prefetchPending:this.reserved,
            inFlight:[...this.sources].reduce((n,r)=>n+r.flights.size,0),budget:{...this.budget}};
    }
    close(){for(const reader of this.sources)reader.close();this.module=null;}
}
