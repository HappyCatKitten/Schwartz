// Shared by the real browser fixture and the Node fallback checks in jobs.mjs.
function check(ok,message){if(!ok)throw new Error(message);}
async function rejects(promise,pattern){
    try{await promise;}
    catch(error){
        check(pattern.test(error.name+" "+error.message),"Unexpected failure: "+error);
        return;
    }
    throw new Error("Expected an error matching "+pattern);
}
const byte=i=>(17*i+23)&255;
function exact(bytes,start,n){
    check(bytes instanceof Uint8Array&&bytes.length===n,"Wrong byte count");
    for(let i=0;i<n;i++)if(bytes[i]!==byte(start+i))throw new Error("Wrong byte at "+i);
}
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function until(test){
    const limit=Date.now()+10000;
    while(!await test()){
        check(Date.now()<limit,"Timed out waiting for page work");
        await sleep(10);
    }
}

export async function testPageRanges({PageJobs,PageSource},base){
    const pool=new PageJobs({workers:1,capacity:3,bytes:600000});
    const pattern=Uint8Array.from({length:256},(_,i)=>byte(i));
    const encoded=btoa(String.fromCharCode(...pattern).repeat(4096));
    try{
        const source=pool.embedded(encoded);
        const file=pool.source(new Blob([pattern]));
        check(pool.stats().mode==="idle","Workers started before use");
        check(pool.source(null)===null,"Unmount lost");
        check(pool.source(source)===source&&source instanceof PageSource,"Wrapped a source twice");
        const done=[];
        const low=source.get(1,15,null,-1).then(x=>{done.push(1);return x});
        const high=source.get(238,500001,null,3).then(x=>{done.push(2);return x});
        const tie=file.get(9,43,null,3).then(x=>{done.push(3);return x});
        await rejects(file.get(0,1),/queue/);
        const [a,b,c]=await Promise.all([low,high,tie]);
        check(done.join()==="2,3,1","Priority or FIFO changed");
        exact(a,1,15);exact(b,238,500001);exact(c,9,43);
        check(source.received===500016&&file.received===43,"Reader accounting mismatch");
        await rejects(source.get(0,600001),/queue/);
        await rejects(source.get(-1,4),/Invalid asset/);
        await rejects(file.get(256,1),/Invalid asset/);
        await rejects(file.get(0,1,null,NaN),/queue/);

        // These paths must preserve the application's backing store and callbacks.
        const raw=pool.source(pattern);
        exact(await raw.get(8,30),8,30);
        check(pattern.buffer.byteLength===256,"Detached caller storage");
        await rejects(pool.source({read:()=>new Uint8Array(2)}).get(0,3),/wrong number/);
        await rejects(pool.source({read:()=>{throw new Error("reader failed")}}).get(0,3),/reader failed/);
        const custom=pool.source({read:(_start,_n,signal)=>new Promise((resolve,reject)=>{
            signal.addEventListener("abort",()=>reject(signal.reason),{once:true});
        })});
        const stopped=rejects(custom.get(0,4),/AbortError/);
        custom.close();
        await stopped;
        const abort=new AbortController();
        const cancelled=rejects(source.get(0,100,abort.signal),/AbortError/);
        abort.abort();
        await cancelled;
        check(pool.stats().cancelled===1&&pool.stats().queued===0,"Cancelled descriptor survived");
    }finally{pool.close();pool.close();}
    check(pool.stats().mode==="closed"&&pool.stats().bytes===0,"Incomplete close");

    const ranges=new PageJobs({workers:2});
    const open=key=>ranges.source(new URL("range/"+key,base));
    const counts=()=>fetch(new URL("counts",base)).then(r=>r.json());
    try{
        const valid=open("stable");
        exact(await valid.get(4,21),4,21);
        exact(await valid.get(88,1024),88,1024);
        check(valid.size===65536&&valid.tag==='"v1"',"Size or ETag was lost");
        for(const [key,why] of [["ignored",/exact 206/],["wrong",/exact 206/],
            ["large",/Oversized/],["short",/Short/],["length",/exact 206/]]){
            const source=open(key);
            await rejects(source.get(3,14),why);
            check(!source.received&&source.tag===undefined,"Bad range changed source state");
        }
        for(const key of ["tag","missing","size"]){
            const source=open(key);
            await source.get(0,32);
            await rejects(source.get(32,32),/stable asset/);
            check(source.tag==='"v1"'&&source.received===32,"Asset pin changed");
        }
        const race=open("race");
        const pair=await Promise.allSettled([race.get(0,32),race.get(128,32)]);
        check(pair.filter(p=>p.status==="fulfilled").length===1,"Mixed two versions");
        const abort=new AbortController();
        const interrupted=rejects(open("abort").get(0,10,abort.signal),/AbortError/);
        await until(async()=>!!(await counts()).abort);
        abort.abort();
        await interrupted;
        await until(()=>!ranges.stats().running);
        const seen=await counts();
        for(const [key,n] of Object.entries({stable:2,ignored:1,wrong:1,large:1,short:1,length:1,
            tag:2,missing:2,size:2,race:2,abort:1})){
            check(seen[key]===n,"Unexpected request count for "+key);
        }
        const stats=ranges.stats();
        check(stats.cancelled===1&&stats.bytes===0&&stats.completed===6&&stats.failed===9,"Bad range stats");
        return {decoded:pool.stats(),ranges:stats,seen};
    }finally{ranges.close();}
}

// Use "node tests/jobs.mjs your-sdk.mjs --serve" with a renderer,jobs SDK.
export async function testJobs(sdk,base=location.href){
    const result=await testPageRanges(sdk,base);
    check(result.ranges.workerReads===16&&result.ranges.fallbackReads===0,"Workers unavailable");
    check(result.decoded.workerReads===3&&result.decoded.transferred===500059,"Decode transfer count mismatch");
    const canvas=document.createElement("canvas");
    canvas.width=384;canvas.height=240;
    const engine=await sdk.createEngine(canvas);
    const pool=engine.jobs;
    try{
        const gl=engine.device.gl;
        engine.draw(0);
        const before=engine.jobStats();
        if(engine.mountGeometry){
            const mounted=engine.geometryStats().models;
            await rejects(engine.mountGeometry(0,{bad:true}),/Expected a URL/);
            await rejects(engine.mountGeometry(0,{read:()=>new Uint8Array(10)}),/wrong number/);
            check(engine.geometryStats().models===mounted,"Rejected input displaced a live mesh");
        }
        const seen=()=>fetch(new URL("counts",base)).then(r=>r.json());
        const source=pool.source(new URL("range/hold",base));
        const pending=source.get(19,500);
        await until(async()=>!!(await seen()).hold);
        const pixels=new Uint8Array(4);
        let frames=0;
        // The server deliberately holds this HTTP response until we release it.
        for(let i=0;i<4;i++){
            await new Promise(resolve=>requestAnimationFrame(resolve));
            engine.draw(1/60);
            gl.readPixels(0,0,1,1,gl.RGBA,gl.UNSIGNED_BYTE,pixels);
            check(gl.getError()===gl.NO_ERROR&&pixels[3]!==0,"WebGL draw failed");
            check(engine.jobStats().running>0&&!source.received,"Page did not overlap drawing");
            frames++;
        }
        await fetch(new URL("release",base));
        exact(await pending,19,500);
        check(engine.jobStats().workerReads>before.workerReads,"Read bypassed the worker");
        const cancelled=rejects(pool.source(new URL("range/close",base)).get(4,512),/AbortError/);
        await until(async()=>!!(await seen()).close);
        const active=engine.jobStats();
        engine.dispose();
        await cancelled;
        const after=pool.stats();
        check(after.mode==="closed"&&!after.bytes&&!after.running&&!after.queued&&!after.workers,"Workers survived disposal");
        check((await seen()).hold===1,"Repeated a pending request");
        return {...result,frames,pixel:Array.from(pixels),active,after};
    }finally{engine.dispose();}
}
