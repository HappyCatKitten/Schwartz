// Highline with --modules checkpoint. Save mid-flight with live projectiles,
// open a fresh engine and compare simulation bytes after the same inputs.
export async function testCheckpoint(sdk){
    const create=async()=>{
        const c=document.createElement("canvas");
        c.width=320;c.height=180;
        return sdk.createEngine(c);
    };
    const equal=(a,b)=>a.length===b.length&&a.every((v,i)=>v===b[i]);
    function check(ok,msg){if(!ok)throw new Error(msg)}
    function invalid(fn,reason){
        try{fn()}catch(e){if(reason.test(e.message))return;throw e}
        throw new Error("Missing checkpoint validation");
    }
    const original=await create(), replacement=await create();
    const user=new Uint8Array([0,5,0xff,0x7f,44,0,9]);
    try{
        invalid(()=>original.saveCheckpoint(),/start a game/);
        original.play(1);
        for(let i=0;i<32;i++){
            original.input[0]=0.1;
            original.input[1]=0.45;
            original.input[6]=Number(i===18);
            original.input[7]=Number(i===10||i===30);
            original.draw(1/60);
        }
        check(original.stats[54]>0,"No projectile");
        const saved=original.saveCheckpoint(user);
        const mid=Array.from(original.stats.slice(8,14));
        check(equal(replacement.loadCheckpoint(saved),user),"Wrong user data");
        check(equal(Array.from(replacement.stats.slice(8,14)),mid),"Restored camera mismatch");
        check(equal(replacement.saveCheckpoint(user),saved),"Restored state differs at t=0");
        const scratch=saved.slice();
        scratch[200]^=1;
        invalid(()=>replacement.loadCheckpoint(scratch),/checksum/);
        invalid(()=>replacement.loadCheckpoint(saved.subarray(0,20)),/size/);
        invalid(()=>replacement.loadCheckpoint(new Uint8Array(33554433)),/32 MiB/);
        invalid(()=>replacement.saveCheckpoint(new Uint8Array(1048577)),/1 MiB/);
        check(equal(replacement.saveCheckpoint(user),saved),"Rejected save changed a running game");
        for(let i=0;i<80;i++){
            for(const e of [original,replacement]){
                e.input[0]=Math.sin(i/9)*0.2;
                e.input[1]=i<45?0.65:0;
                e.input[3]=0.2+i*0.004;
                e.input[7]=Number(i===27);
                e.draw(1/60);
            }
            if(i%10===9)check(equal(original.saveCheckpoint(),replacement.saveCheckpoint()),"Player or physics diverged at "+i);
        }
        const big=Uint8Array.from({length:1048576},(_,i)=>(i*31)&255);
        const bytes=replacement.saveCheckpoint(big);
        check(equal(replacement.loadCheckpoint(bytes),big),"Maximum user data corrupted");
        check(!replacement.loadCheckpoint(original.saveCheckpoint()).length,"Empty user data changed");
        replacement.play(0);
        replacement.actors[0][3]+=2;
        replacement.updateActors();
        invalid(()=>replacement.loadCheckpoint(saved),/another scene/);
        check(!replacement.stats[15],"Rejected checkpoint started a game");
        return {size:saved.length,frames:80,userBytes:big.length,throws:original.stats[54],mid};
    }finally{
        original.dispose();
        replacement.dispose();
    }
}
