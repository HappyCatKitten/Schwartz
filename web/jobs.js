// Fixed worker program. A request contains one URL range, Blob slice or
// group-aligned base64 substring. Never serialize the SDK, asset or Wasm heap.
async function readJobPage(request,signal,cooperative=false){
    signal.throwIfAborted();
// @if delivery
    if(request.delivery)return decodeDelivery(request.delivery,signal,cooperative);
// @end
    const {url,start,length,size,tag,blob,encoded,pad}=request;
// @if surfaces
    if(request.image){
        const image=await createImageBitmap(request.image,{premultiplyAlpha:"none",colorSpaceConversion:"none"});
        if(signal.aborted){image.close();signal.throwIfAborted();}
        return {image};
    }
// @end
    if(url)return fetchPageRange(url,start,length,signal,size,tag);
    if(blob)return {data:new Uint8Array(await blob.arrayBuffer())};
    const chunk=256*1024;
    if(!cooperative||encoded.length<=chunk)
        return {data:decodeBytes(encoded).subarray(pad,pad+length)};
    // A CSP or a host without Workers can still yield between decode chunks.
    const data=new Uint8Array(length);
    let offset=0;
    for(let i=0;i<encoded.length;i+=chunk){
        if(i)await new Promise(resolve=>setTimeout(resolve,0));
        signal.throwIfAborted();
        const bytes=decodeBytes(encoded.slice(i,i+chunk));
        const first=i?0:pad;
        const part=bytes.subarray(first,first+length-offset);
        data.set(part,offset);
        offset+=part.length;
    }
    if(offset!==length)throw new RangeError("Short embedded page.");
    return {data};
}

function pageWorker(){
    let current=null;
    self.onmessage=async({data:request})=>{
        const {id,cancel}=request;
        if(cancel){
            if(current?.id===cancel)current.controller.abort();
            return;
        }
        const controller=new AbortController();
        current={id,controller};
        try{
            const reply=await readJobPage(request,controller.signal);
            controller.signal.throwIfAborted();
// @if surfaces
            if(reply.image){
                try{self.postMessage({id,reply},[reply.image]);}
                catch(error){reply.image.close();throw error;}
            }else
// @end
            self.postMessage({id,reply},[reply.data.buffer]);
        }catch(error){
            self.postMessage({id,error:{name:error.name,message:error.message}});
        }finally{current=null;}
    };
// @if surfaces
    self.postMessage({ready:true,images:typeof createImageBitmap==="function"});
// @else
    self.postMessage({ready:true});
// @end
}

// One active request per worker. Queued work holds only source references and
// offsets. Cancelled work keeps its byte reservation until the worker replies.
class PageJobs {
    constructor({workers=2,capacity=256,bytes=32*1024*1024}={}){
        if(!Number.isInteger(workers)||workers<0||workers>8||
           !Number.isSafeInteger(capacity)||capacity<1||
           !Number.isSafeInteger(bytes)||bytes<1)throw new RangeError("Invalid page queue limits.");
        this.limit=workers;
        this.capacity=capacity;
        this.budget=bytes;
        this.closed=false;
        this.controller=new AbortController();
        this.pending=[];
        this.slots=[];
        this.scheduled=false;
        this.counts={running:0,bytes:0,submitted:0,completed:0,cancelled:0,failed:0,
            rejected:0,workerReads:0,fallbackReads:0,transferred:0};
// @if surfaces
        Object.assign(this.counts,{workerImages:0,fallbackImages:0,surfaceCopies:0,surfaceBytes:0,
            surfaceYields:0,maxSurfaceBurst:0,maxSurfaceCopies:0});
// @end
    }
    source(input){
        if(input===null)return null;
        if(this.closed)throw new DOMException("Page queue closed.","AbortError");
        const source=input instanceof PageSource?input:new PageSource(input);
        if(source.jobs&&source.jobs!==this)throw new Error("PageSource belongs to another queue.");
        source.jobs=this;
        return source;
    }
    embedded(base64){return this.source(PageSource.embedded(base64));}
    stats(){
        const workers=this.slots.filter(s=>s.worker&&s.ready).length;
        const mode=this.closed?"closed":!this.slots.length?"idle":workers?"worker":
            this.slots.some(s=>!s.ready)?"starting":"fallback";
        return {mode,workers,queued:this.pending.length,...this.counts};
    }
// @if surfaces
    decodeImage(blob,signal){
        // Count immutable compressed input against pool admission. A single
        // larger file reserves the full queue until its decode completes.
        return this.read({image:blob},0,Math.min(this.budget,blob.size),signal,0);
    }
// @end
    read(source,start,length,signal,priority){
        if(this.closed)throw new DOMException("Page queue closed.","AbortError");
        signal.throwIfAborted();
        const c=this.counts;
        if(!Number.isSafeInteger(priority)||!Number.isSafeInteger(length)||length<1||
           length>this.budget||c.running+this.pending.length>=this.capacity||
           c.submitted===Number.MAX_SAFE_INTEGER){
            c.rejected++;
            throw new RangeError("Page queue capacity, byte budget or priority out of range.");
        }
        return new Promise((resolve,reject)=>{
            const job={id:++c.submitted,source,start,length,signal,priority,resolve,reject};
            job.abort=()=>this.cancel(job);
            signal.addEventListener("abort",job.abort,{once:true});
            this.pending.push(job);
            this.schedule();
        });
    }
    schedule(){
        if(this.closed||this.scheduled||!this.pending.length)return;
        this.scheduled=true;
        queueMicrotask(()=>{
            this.scheduled=false;
            if(this.closed||!this.pending.length)return;
            if(!this.slots.length)this.start();
            this.pending.sort((a,b)=>b.priority-a.priority||a.id-b.id);
            for(const slot of this.slots){
                if(!slot.ready||slot.job)continue;
                const first=this.pending[0];
                if(!first||this.counts.bytes+first.length>this.budget)break;
                const job=this.pending.shift();
                try{this.dispatch(slot,job);}
                catch(error){this.finish(slot,job.id,null,error);}
            }
        });
    }
    start(){
        // Wait for a ready message before sending any job. CSP errors may
        // arrive asynchronously even when the Worker constructor succeeded.
        const n=typeof Worker==="function"?this.limit:0;
        if(!n){this.slots.push({ready:true});return;}
        const code=[decodeBytes,fetchPageRange,
// @if delivery
            decodeDelivery,
// @end
            readJobPage,pageWorker]
            .map(fn=>fn.toString()).join("\n")+"\npageWorker();";
        for(let i=0;i<n;i++){
            const slot={ready:false};
            this.slots.push(slot);
            try{
                slot.url=URL.createObjectURL(new Blob([code],{type:"text/javascript"}));
                const worker=slot.worker=new Worker(slot.url);
                slot.timer=setTimeout(()=>{if(!slot.ready)this.workerFailed(slot,worker);},5000);
                worker.onerror=worker.onmessageerror=event=>{
                    event.preventDefault?.();
                    this.workerFailed(slot,worker);
                };
                worker.onmessage=({data})=>{
                    if(slot.worker!==worker||this.closed){
// @if surfaces
                        data?.reply?.image?.close();
// @end
                        return;
                    }
                    if(!slot.ready&&data?.ready){
// @if surfaces
                        slot.images=!!data.images;
// @end
                        clearTimeout(slot.timer);
                        URL.revokeObjectURL(slot.url);
                        slot.url=null;
                        slot.ready=true;
                        this.schedule();
                    }else if(slot.job&&slot.job.id===data?.id){
                        const error=data.error?Object.assign(new Error(data.error.message),{name:data.error.name}):null;
                        this.finish(slot,data.id,data.reply,error);
// @if surfaces
                    }else{
                        data?.reply?.image?.close();
// @end
                    }
                };
            }catch{this.retire(slot);}
        }
    }
    retire(slot){
        clearTimeout(slot.timer);
        const worker=slot.worker;
        slot.worker=null;
        worker?.terminate();
        if(slot.url)URL.revokeObjectURL(slot.url);
        slot.url=null;
        slot.ready=true;
    }
    workerFailed(slot,worker){
        if(slot.worker!==worker)return;
        this.retire(slot);
        // A dispatched fetch may already have reached the server. Never retry
        // it automatically. Later work can still use the inline reader.
        if(slot.job)this.finish(slot,slot.job.id,null,new Error("Page worker stopped during a read."));
        else this.schedule();
    }
    dispatch(slot,job){
        const {id,source,start,length}=job;
        slot.job=job;
        job.slot=slot;
        const c=this.counts;
        c.running++;
        c.bytes+=length;
        const request={id,start,length};
// @if delivery
        if(source.deliveryJob)request.delivery=source.deliveryJob;
        else
// @end
// @if surfaces
        if(source.image)request.image=source.image;
        else
// @end
        if(source.url)Object.assign(request,{url:source.url.href,size:source.size,tag:source.tag});
        else if(source.blob)request.blob=source.blob.slice(start,start+length);
        else {
            request.pad=start%3;
            request.encoded=source.base64.slice(Math.floor(start/3)*4,Math.ceil((start+length)/3)*4);
        }
        if(slot.worker
// @if surfaces
            &&(!request.image||slot.images)
// @end
        ){
            const worker=slot.worker;
// @if delivery
            try{
                if(request.delivery)worker.postMessage(request,[request.delivery.data.buffer]);
                else worker.postMessage(request);
            }
// @else
            try{worker.postMessage(request);}
// @end
            catch{
                // Synchronous clone failure means nothing was queued.
                this.retire(slot);
            }
            if(slot.worker){
// @if surfaces
                if(request.image)c.workerImages++;
                else
// @end
                c.workerReads++;
// @if delivery
                if(request.delivery){
                    const key=request.delivery.op==="unpack"?"workerPages":"workerMeshes";
                    c[key]=(c[key]??0)+1;
                }
// @end
                slot.timer=setTimeout(()=>{if(slot.job?.id===id)this.workerFailed(slot,worker);},20000);
                return;
            }
        }
// @if surfaces
        if(request.image)c.fallbackImages++;
        else
// @end
        c.fallbackReads++;
        job.local=new AbortController();
        readJobPage(request,job.local.signal,true).then(
            reply=>this.finish(slot,id,reply),
            error=>this.finish(slot,id,null,error));
    }
    finish(slot,id,reply,error){
        const job=slot.job;
// @if surfaces
        if(job?.cancelled||!job||id!==job.id||error)reply?.image?.close();
// @end
        if(!job||id!==job.id)return;
        clearTimeout(slot.timer);
        slot.job=null;
        const c=this.counts;
        c.running--;
        c.bytes-=job.length;
        job.signal.removeEventListener("abort",job.abort);
        if(!job.cancelled){
            try{
                if(error)throw error;
// @if surfaces
                if(job.source.image){
                    if(!reply?.image)throw new Error("Missing decoded surface image.");
                    c.completed++;
                    job.resolve(reply.image);
                    this.schedule();
                    return;
                }
// @end
                if(!(reply?.data instanceof Uint8Array)||reply.data.byteLength!==job.length)
                    throw new RangeError("Reader returned the wrong number of bytes.");
                if(job.source.url)job.source.acceptRange(reply);
                if(slot.worker)c.transferred+=job.length;
                c.completed++;
                job.resolve(reply.data);
            }catch(reason){
                c.failed++;
                job.reject(reason);
            }
        }
        this.schedule();
    }
    cancel(job){
        if(job.cancelled)return;
        job.cancelled=true;
        job.signal.removeEventListener("abort",job.abort);
        this.counts.cancelled++;
        job.reject(job.signal.reason??new DOMException("Page read cancelled.","AbortError"));
        if(!job.slot){
            const index=this.pending.indexOf(job);
            if(index>=0)this.pending.splice(index,1);
            this.schedule();
        }else if(job.local)job.local.abort();
        else if(job.slot.worker){
            const worker=job.slot.worker;
            try{worker.postMessage({cancel:job.id});}
            catch{this.workerFailed(job.slot,worker);}
        }
    }
    close(){
        if(this.closed)return;
        this.closed=true;
        this.controller.abort();
        for(const job of this.pending.splice(0))this.cancel(job);
        for(const slot of this.slots){
            const id=slot.job?.id;
            if(slot.job)this.cancel(slot.job);
            this.retire(slot);
            if(id)this.finish(slot,id);
        }
        this.slots.length=0;
    }
}
