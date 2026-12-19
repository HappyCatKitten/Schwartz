// Never silently download a whole asset if the server ignores Range.
async function fetchPageRange(url,start,length,signal,knownSize,knownTag){
    signal.throwIfAborted();
    const abort=new AbortController(),cancel=()=>abort.abort();
    signal.addEventListener("abort",cancel,{once:true});
    const timer=setTimeout(cancel,15000);
    try{
        const end=start+length-1;
        const response=await fetch(url,{headers:{Range:"bytes="+start+"-"+end},signal:abort.signal});
        const match=/^bytes (\d+)-(\d+)\/(\d+)$/i.exec(response.headers.get("Content-Range")||"");
        const size=Number(match?.[3]),tag=response.headers.get("ETag");
        const len=response.headers.get("Content-Length");
        if(response.status!==206 || !response.body || !match||Number(match[1])!==start||Number(match[2])!==end
           ||!Number.isSafeInteger(size)||size<=end||(knownSize!==undefined&&size!==knownSize)
           ||(knownTag!==undefined&&tag!==knownTag)||(len!==null&&Number(len)!==length)){
            await response.body?.cancel();
            throw new Error("Expected an exact 206 Content-Range response from a stable asset.");
        }
        const data=new Uint8Array(length);
        let pos=0;
        const body=response.body.getReader();
        for(;;){
            const {value,done}=await body.read();
            if(done)break;
            if(pos+value.byteLength>length){await body.cancel();throw new Error("Oversized asset response.");}
            data.set(value,pos);pos+=value.byteLength;
        }
        if(pos!==length)throw new Error("Short asset response.");
        signal.throwIfAborted();
        return {size,tag,data};
    }finally{
        clearTimeout(timer);signal.removeEventListener("abort",cancel);
    }
}

class PageSource {
    constructor(source){
        this.controller=new AbortController();
        this.reads=0;
        this.received=0;
        if(typeof source==="string" || source instanceof URL){
            this.url=new URL(source,globalThis.location?.href);
            if(!["https:","http:"].includes(this.url.protocol))
                throw new Error("Serve this URL over HTTP with Range support or choose a local File.");
        }else if(source instanceof Blob){this.blob=source;this.size=source.size;}
        else if(source instanceof Uint8Array||source instanceof ArrayBuffer){
            this.bytes=source instanceof Uint8Array?source:new Uint8Array(source);
            this.size=this.bytes.byteLength;
        }else if(source&&typeof source.read==="function") {
            this.reader=source;
            this.size=source.size;
        }else throw new TypeError("Expected a URL, File, Blob, Uint8Array, ArrayBuffer or range reader.");
    }
    static embedded(base64){
        // Only decode the requested groups of four base64 digits.
        const size=base64.length/4*3-(base64.endsWith("==")?2:base64.endsWith("=")?1:0);
        const source=new PageSource({size,read(start,n){
            const pad=start%3;
            return decodeBytes(base64.slice(Math.floor(start/3)*4,Math.ceil((start+n)/3)*4)).subarray(pad,pad+n);
        }});
// @if jobs
        source.base64=base64;
// @end
        return source;
    }
    close(){this.controller.abort();}
    async get(start,length,externalSignal,priority=0){
        const signals=[this.controller.signal];
        if(externalSignal)signals.push(externalSignal);
// @if jobs
        if(this.jobs)signals.push(this.jobs.controller.signal);
// @end
        if(signals.length===1)return this.readRange(start,length,signals[0],priority);
        if(AbortSignal.any)return this.readRange(start,length,AbortSignal.any(signals),priority);
        const both=new AbortController();
        const abort=()=>both.abort();
        for(const signal of signals)signal.throwIfAborted();
        for(const signal of signals)signal.addEventListener("abort",abort,{once:true});
        try{return await this.readRange(start,length,both.signal,priority)}
        finally{for(const signal of signals)signal.removeEventListener("abort",abort)}
    }
    acceptRange({size,tag,data}){
        // Concurrent reads can start before the first response pins a version.
        if((this.size!==undefined&&size!==this.size)||(this.tag!==undefined&&tag!==this.tag))
            throw new Error("Expected an exact 206 Content-Range response from a stable asset.");
        this.size=size;
        this.tag=tag;
        return data;
    }
    async readRange(start,length,signal,priority){
        if(!Number.isSafeInteger(start)||start<0||!Number.isInteger(length)||length<=0||
            length>24*1024*1024||start+length>Number.MAX_SAFE_INTEGER||
            (this.size!==undefined&&start+length>this.size))throw new RangeError("Invalid asset range.");
        signal.throwIfAborted();
        this.reads++;
        let result;
// @if jobs
        if(this.jobs&&(this.url||this.blob||this.base64!==undefined)){
            result=await this.jobs.read(this,start,length,signal,priority);
        }else
// @end
        if(this.bytes) result=this.bytes.subarray(start,start+length);
        else if(this.blob)result=await this.blob.slice(start,start+length).arrayBuffer();
        else if(this.reader)result=await this.reader.read(start,length,signal);
        else result=this.acceptRange(await fetchPageRange(this.url,start,length,signal,this.size,this.tag));
        signal.throwIfAborted();
        if(result instanceof ArrayBuffer)result=new Uint8Array(result);
        if(!(result instanceof Uint8Array)||result.byteLength!==length)
            throw new RangeError("Reader returned the wrong number of bytes.");
        this.received+=result.byteLength;
        return result;
    }
}
