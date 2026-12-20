// Run with node --test tests/exchange_fleet.mjs. No GPU or downloaded scans.
import assert from "node:assert/strict";
import test from "node:test";
import {makeFleet} from "../examples/city-stream/exchange/fleet.mjs";

const report={fixture:"exchange",blocks:20,fleet:Array.from({length:12},(_,i)=>200+i),
    rail:{id:444,z:-120,y:9.18,offset:2.08}};
const makeEngine=()=>({
    camera:[-7,8,92],rows:null,
    setCityInstances(data){
        assert.ok(data instanceof Float32Array);
        assert.equal(data.length%16,0);
        assert.ok(data.length<=4096*16);
        this.rows=data.slice();
    }
});
const entries=data=>Array.from({length:data.length/16},(_,i)=>data.slice(i*16,i*16+16));

test("an identical camera and time produce a repeatable traffic frame",()=>{
    assert.equal(makeFleet({fixture:"crosswind"}),null);
    const fleet=makeFleet(report),engine=makeEngine();
    const count=fleet(engine,0);
    const first=engine.rows;
    assert.ok(count>0);
    assert.equal(count*16,first.length);
    assert.ok(entries(first).some(row=>row[0]===report.rail.id));
    fleet(engine,1.35);
    assert.notDeepEqual(first,engine.rows);
    fleet(engine,0);
    assert.deepEqual(engine.rows,first);
    engine.camera=[900,16,900];
    assert.equal(fleet(engine,0),0);
    assert.deepEqual(engine.rows,new Float32Array());
});

test("reused records are complete after changing cameras and wrapping at both city edges",()=>{
    const traffic=makeFleet(report),engine=makeEngine();
    for(const seconds of [0,.83,19.7,192.4,602.49,6211.1]){
        for(const pos of [[-120,7,-115],[0,2,1192],[12,0,-1178],[4,21,-104],[620,40,-112],[-1180,18,-129]]){
            engine.camera=pos;
            traffic(engine,seconds);
            const lanes=new Map();
            for(const row of entries(engine.rows)){
                const [id,lo,mid,far,x,y,z,qx,qy,qz,qw,sx,sy,sz,tint,ao]=row;
                assert.ok(row.every(Number.isFinite));
                assert.equal(lo,0);
                assert.equal(mid,0);
                assert.deepEqual([qx,qz,sx,sy,sz],[0,0,1,1,1]);
                assert.equal(qy*qy+qw*qw,1);
                assert.ok(Math.max(Math.abs(x),Math.abs(z))<=report.blocks*60);
                assert.ok(tint>0&&tint<=4&&ao>0&&ao<=1);
                assert.ok(Math.hypot(x-pos[0],y-pos[1],z-pos[2])<far);
                if(id===report.rail.id){
                    assert.equal(far,460);
                    assert.ok(Math.abs(report.rail.y-y)<.001);
                    assert.ok(Math.abs(Math.abs(z-report.rail.z)-report.rail.offset)<.001);
                    assert.deepEqual([qy,qw,tint],[0,1,1]);
                }else{
                    assert.ok(report.fleet.includes(id));
                    assert.equal(far,420);
                    assert.equal(y,0);
                    assert.equal(qy,Number(x<0));
                    const lane=Math.sign(x)*(1+Math.round((Math.abs(x)-5.2)/3.46));
                    assert.ok(Math.abs(lane)>=1&&Math.abs(lane)<=4);
                    if(!lanes.has(lane))lanes.set(lane,[]);
                    lanes.get(lane).push(z);
                }
            }
            for(const lane of lanes.values()){
                lane.sort((a,b)=>a-b);
                for(let i=1;i<lane.length;i++)assert.ok(lane[i]-lane[i-1]>5.5);
            }
        }
    }
});
