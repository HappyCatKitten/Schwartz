import {strict as assert} from "node:assert";
import {resolve} from "node:path";
import {pathToFileURL} from "node:url";
const {MatchServer,MatchClient}=await import(pathToFileURL(resolve(process.argv[2])));
const server=await MatchServer.create();
const joins=[server.join([0,0,0],144n),server.join([4,0,0],145n)];
const [a,b]=await Promise.all(joins.map(j=>MatchClient.connect(j.packet)));
assert.equal(joins[0].owner,a.owner);
assert.equal(joins[1].owner,b.owner);
const obj=server.spawnObject([0,2,0],9);
let corrections=0,snaps=0,stale=0,interpolated=0,drops=0;
const inputQueue=[], snapshots=[];
for(let i=1;i<=660;i++){
    const commands=[
        a.predict(i<=440?1:0,0,i===60),
        b.predict(0,i<=440?-1:0,i===242)
    ];
    if(i===1){
        assert.equal(server.receive(b.owner,commands[0]),null);
        assert.equal(server.receive(a.owner,commands[0].slice(0,8)),null);
        assert.throws(()=>a.reconcile(commands[0]));
    }
    for(const [index,bytes] of commands.entries()){
        if(i%11===1 || (i>=170 && i<190 && index===0)) {drops++;continue;}
        inputQueue.push({tick:i+(i*11+index*3)%5,owner:joins[index].owner,bytes});
    }
    for(let j=inputQueue.length-1;j>=0;j--){
        const p=inputQueue[j];
        if(p.tick!==i) continue;
        const receipt=server.receive(p.owner,p.bytes);
        assert(receipt&&receipt.accepted+receipt.late+receipt.duplicates>0);
        if(i%13===1)assert.equal(server.receive(p.owner,p.bytes).accepted,0);
        inputQueue.splice(j,1);
    }
    assert.deepEqual(server.step(),[]);
    if(i===60) server.setScore(a.owner,1234567);
    if(i===237) {
        const [x,y,z]=server.state().players[0].position;
        server.correctPlayer(a.owner,[x+0.25,y,z]);
    }
    if(i===288)server.teleport(b.owner,[20,0,-12]);
    if(i<=480) server.setObject(obj,[i/10,2,0],i);
    if(server.snapshotDue && i%33!==0){
        snapshots.push({tick:i+(i%5===0?6:1),packet:server.snapshot()});
    }
    for(let j=snapshots.length-1;j>=0;j--){
        const p=snapshots[j];
        if(p.tick!==i)continue;
        for(const client of [a,b]){
            const result=client.reconcile(p.packet);
            if(!result) {stale++;continue;}
            if(result.snapped)snaps++;
            if(Math.hypot(...result.error)>0.01)corrections++;
            assert.equal(client.reconcile(p.packet),null);
        }
        snapshots.splice(j,1);
    }
    if(i>20&&i<475){
        const time=a.renderTick(11,0.5);
        const point=a.sampleObject(obj,time);
        if(point && Math.abs(point[0]-time/10)<0.0001)interpolated++;
        assert(a.samplePlayer(b.owner).every(Number.isFinite));
    }
}
const final=server.snapshot();
for(const client of [a,b]){
    client.reconcile(final);
    assert.deepEqual(client.state(),server.state());
    const body=client.state().players.find(p=>p.id===client.owner);
    assert.deepEqual(client.local().predicted,body.position);
    assert.equal(client.reconcile(final),null);
}
assert.equal(b.state().players[0].score,1234567);
assert.equal(server.tick,660);
assert(corrections>=3&&snaps>0&&stale>0&&interpolated>425);
const retry=new MatchClient(server.api,server.welcome(a.owner,144n));
assert.equal(retry.owner,a.owner);
assert.deepEqual(retry.state(),server.state());
const bad=final.slice();
bad[0]^=1;
assert.throws(()=>a.reconcile(bad));
assert.throws(()=>a.predict(Infinity,0));
assert.throws(()=>a.samplePlayer(0));
assert.throws(()=>b.renderTick(300));
assert.throws(()=>server.join([Infinity,0,0]));
assert.throws(()=>server.join([0,0,0],0n));
server.despawnObject(obj);
server.disconnect(b.owner);
assert.equal(server.state().players.length,1);
assert.equal(server.state().objects.length,0);
assert.throws(()=>server.teleport(b.owner,[1,0,0]));
const gone=[];
for(let i=0;i<180;i++)gone.push(...server.step());
assert.deepEqual(gone,[a.owner]);
for(const endpoint of [retry,server,a,b]){
    endpoint.dispose();endpoint.dispose();
    assert.throws(()=>endpoint.state(),/disposed/);
}
console.log({ticks:660,drops,corrections,snaps,stale,interpolated});
