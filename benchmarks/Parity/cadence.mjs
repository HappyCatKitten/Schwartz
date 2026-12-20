// Browser and Node share these definitions. Lower Sector replay controls the
// scene. All time values are milliseconds from the same monotonic clock.
function check(ok,message){
    if(!ok)throw Error(message);
}

export function timingOptions(arg,warmup){
    const mode=arg.sustained;
    if(mode===undefined){
        check(arg.batch===undefined&&!arg.headed,"--batch and --headed require --sustained");
        return null;
    }
    check(mode==="queued"||mode==="raf","Expected --sustained queued or --sustained raf");
    check(!arg.timings&&!arg.film&&arg.frames===undefined&&arg.stills===undefined,
        "Measure capture, serialized timings and sustained timing in separate runs");
    check(warmup>=1,"Sustained runs need at least one warm-up frame for image validation");
    check(mode==="queued"||arg.batch===undefined,"--batch applies only to queued mode");
    const batchSize=Number(arg.batch??8);
    check(Number.isInteger(batchSize)&&batchSize>=2&&batchSize<=32,
        "Expected integer --batch from 2 to 32");
    return {mode,batchSize:mode==="queued"?batchSize:null,headed:!!arg.headed};
}

// Check the actual colour buffer before and after each run. Ignore alpha in
// statistics. A single bright corner must not validate an empty swapchain.
export function imageCheck(pixels,width,height){
    check(pixels.length===width*height*4,"Readback size mismatch");
    let sum=0,sq=0,lo=255,hi=0;
    for(let i=0;i<pixels.length;i+=4){
        const y=(54*pixels[i]+183*pixels[i+1]+19*pixels[i+2])/256;
        sum+=y;
        sq+=y*y;
        lo=Math.min(lo,y);
        hi=Math.max(hi,y);
    }
    const n=width*height,mean=sum/n,sd=Math.sqrt(Math.max(0,sq/n-mean*mean));
    check(mean>2&&mean<253&&sd>5&&hi-lo>20,"Blank or near-uniform benchmark image");
    return {lumaMean:mean,lumaSD:sd,low:lo,high:hi};
}

function summary(values){
    const s=values.slice().sort((a,b)=>a-b);
    check(s.length&&s.every(v=>Number.isFinite(v)&&v>=0),"Invalid timing data");
    const at=q=>s[Math.ceil(q*s.length)-1];
    return {n:s.length,mean:s.reduce((a,b)=>a+b)/s.length,median:at(.5),p95:at(.95),
        p99:at(.99),worst:at(1),worstIndex:values.indexOf(at(1))};
}

export function summarise(data){
    const {mode,submitMs,elapsedMs}=data;
    check(submitMs.length>0&&Number.isFinite(elapsedMs)&&elapsedMs>0,"Invalid run duration");
    const n=submitMs.length;
    const out={submitMs:summary(submitMs)};
    if(mode==="queued"){
        const {batchSize,batches}=data;
        check(batches.length===Math.ceil(n/batchSize),"Missing queue batch");
        let done=0,end=0;
        const submitted=[],waits=[],averages=[];
        for(const [first,count,start,issued,finished] of batches){
            check(first===done&&count===Math.min(n-done,batchSize),"Unexpected batch");
            check(start>=end&&issued>=start&&finished>=issued&&finished<=elapsedMs,
                "Invalid queue timing");
            done+=count;
            end=finished;
            submitted.push(issued-start);
            waits.push(finished-issued);
            averages.push((finished-start)/count);
        }
        check(done===n,"Incomplete queue");
        out.batchIssueMs=summary(submitted);
        out.batchDrainMs=summary(waits);
        out.batchMeanMsPerFrame=summary(averages);
        out.queuedMsPerFrame=elapsedMs/n;
        out.queuedFramesPerSecond=n*1000/elapsedMs;
        return out;
    }
    check(mode==="raf","Invalid benchmark mode");
    const {idleIntervalsMs,rafIntervalsMs,callbackIntervalsMs,completionMs}=data;
    check(rafIntervalsMs.length===n&&callbackIntervalsMs.length===n&&idleIntervalsMs.length>=12,
        "Incomplete callback trace");
    check([...idleIntervalsMs,...rafIntervalsMs,...callbackIntervalsMs].every(x=>x>0),
        "Non-increasing callback time");
    out.idleIntervalMs=summary(idleIntervalsMs);
    out.rafIntervalMs=summary(rafIntervalsMs);
    out.callbackIntervalMs=summary(callbackIntervalsMs);
    out.callbackHz=1000/out.callbackIntervalMs.mean;
    out.callbackIntervalsAbove50Ms=callbackIntervalsMs.filter(x=>x>50).length;
    const period=out.idleIntervalMs.median;
    out.stableIdleCadence=period>=2&&period<=100&&out.idleIntervalMs.p95<period*1.35;
    out.estimatedSkippedCallbacks=out.stableIdleCadence?
        rafIntervalsMs.reduce((sum,t)=>sum+Math.max(0,Math.round(t/period)-1),0):null;
    if(completionMs!==null){
        check(completionMs.length===n&&Array.from(completionMs).every((v,i)=>v>=submitMs[i]),
            "Missing WebGPU completion signal");
        out.frameCompletionMs=summary(completionMs);
    }
    return out;
}

export const explanation={
    queued:"Detached canvas. Wall time includes issuing every frame and waiting once at each batch boundary. Batch mean percentiles do not measure individual frame latency. No presentation or pixel readback in the timed interval.",
    raf:"Attached canvas. One route frame per requestAnimationFrame callback. Interval estimates cover callbacks, not display scanout or physical missed refreshes. WebGPU completion latency includes submission, outstanding work and callback scheduling. It is not GPU-only time. The final drain and trailing callback are included in elapsedMs."
};

// This function runs in the page. Timing mode does not change the route,
// per-frame draw procedure, quality selection, TAA or lamp switching.
export async function sustained({config,e,sequence,warmup,until,width,height,readFrame,wait,draw}){
    const {mode,batchSize}=config,canvas=e.canvas,device=e.device,queue=device.gpu?.queue;
    const n=until+1;
    const now=()=>performance.now();
    const raf=()=>new Promise(resolve=>requestAnimationFrame(resolve));
    const visible=()=>{
        check(document.visibilityState==="visible"&&canvas.isConnected,
            "Canvas detached or page hidden during cadence test");
    };
    if(mode==="queued")canvas.remove();
    else{
        visible();
        // Wait until the loading cover has fully left the visible canvas.
        const cover=document.getElementById("loading");
        for(let i=0;cover&&!cover.hidden&&i<240;i++)await raf();
        check(!cover||cover.hidden,"Loading screen still visible");
        const rect=canvas.getBoundingClientRect(),style=getComputedStyle(canvas);
        check(Math.abs(rect.width-width)<1&&Math.abs(rect.height-height)<1&&
            style.visibility==="visible"&&Number(style.opacity)===1&&
            document.elementFromPoint(width/2,height/2)===canvas,"Not a full visible canvas");
    }
    const health=()=>{
        check(!device.error,"Device error: "+device.error);
        if(!queue)check(!device.gl.isContextLost()&&!device.gl.getError(),"Failed WebGL draw");
    };
    const probe=async()=>{
        const bytes=await readFrame(e);
        const info=imageCheck(bytes,width,height);
        const digest=await crypto.subtle.digest("SHA-256",bytes);
        health();
        return {...info,rgbaSha256:Array.from(new Uint8Array(digest),
            byte=>byte.toString(16).padStart(2,"0")).join("")};
    };
    // Read the final warm-up draw immediately, before the next presentation.
    for(let i=0;i<warmup;i++){
        e.draw(0);
        if(i%8===7&&i+1!==warmup)await wait();
    }
    const before=await probe();
    await wait();
    const data={...config,before,submitMs:new Array(n),canvasAttached:canvas.isConnected,
        completionMethod:queue?"WebGPU queue.onSubmittedWorkDone":"WebGL 2 finish",
        clock:"performance.now",isolated:crossOriginIsolated,verifiedFrames:0};
    const issue=i=>{
        const begin=now();
        draw(i);
        data.submitMs[i]=now()-begin;
        const stats=e.stats;
        check(stats[6]===width&&stats[7]===height&&stats[1]>0&&stats[15]===0,
            "Invalid frame "+i);
        check(sequence.frames[i].camera.every((v,j)=>stats[8+j]===Math.fround(v)),
            "Mismatched camera "+i);
        check(!device.error,"Failed frame "+i);
        data.verifiedFrames++;
        return begin;
    };
    if(mode==="queued"){
        check(!canvas.isConnected,"Expected detached canvas");
        data.batches=[];
        data.batchColumns=["firstFrame","count","startMs","issuedMs","completedMs"];
        const start=now();
        for(let first=0;first<n;first+=batchSize){
            const count=Math.min(batchSize,n-first);
            const t0=now();
            for(let i=first;i<first+count;i++)issue(i);
            const t1=now();
            await wait();
            data.batches.push([first,count,t0-start,t1-start,now()-start]);
        }
        data.elapsedMs=now()-start;
    }else{
        data.idleIntervalsMs=[];
        let last=await raf();
        for(let i=0;i<24;i++){
            const t=await raf();
            data.idleIntervalsMs.push(t-last);
            last=t;
        }
        data.rafIntervalsMs=[];
        data.callbackIntervalsMs=[];
        data.completionMs=queue?new Array(n):null;
        let start,previous,signalError;
        const signals=[];
        // A trailing callback supplies the interval for the last submitted frame.
        for(let i=0;i<=n;i++){
            const t=await raf(),callback=now();
            visible();
            if(i===0)start=callback;
            else{
                data.rafIntervalsMs.push(t-last);
                data.callbackIntervalsMs.push(callback-previous);
            }
            last=t;
            previous=callback;
            if(i===n)break;
            const begin=issue(i);
            // Register completion without serialising subsequent submissions.
            if(queue)signals.push(queue.onSubmittedWorkDone().then(()=>{
                data.completionMs[i]=now()-begin;
            },err=>{signalError=err}));
        }
        await Promise.all(signals);
        if(signalError)throw signalError;
        await wait();
        data.elapsedMs=now()-start;
    }
    health();
    // Refresh the last pose with a zero-delta draw outside the timed interval.
    e.draw(0);
    data.after=await probe();
    data.summary=summarise(data);
    return data;
}
