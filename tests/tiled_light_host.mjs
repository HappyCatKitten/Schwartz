// No browser required. Verify binding lifetimes and complete-frame
// fallback without having to induce memory pressure on a real adapter.
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {runInNewContext} from "node:vm";

const TiledLights=runInNewContext(readFileSync(new URL("../web/tiled-lights.js",import.meta.url),"utf8")+
    "\nTiledLights",{GPUBufferUsage:{STORAGE:1,COPY_DST:2}});
const alive=new Set(),writes=[],uploads=[];
let fail=false;
const host={
    gpu:{
        limits:{maxBufferSize:32768,maxStorageBufferBindingSize:16384},
        createBuffer({size}){
            if(fail)throw Error("Synthetic allocation failure");
            const buffer={size,destroy(){assert(alive.delete(this),"Double release")}};
            alive.add(buffer);
            return buffer;
        },
        queue:{writeBuffer(buffer,offset,data){
            assert(alive.has(buffer)&&!offset&&data.byteLength<=buffer.size);
            writes.push(data.byteLength);
        }},
    },
    memory:new WebAssembly.Memory({initial:1}),
    renderGraph:{upload(slot,bytes){assert.equal(slot,"lightGrid");uploads.push(bytes)}},
    bindings:{},
};
const grid=new TiledLights(host);
const header=new Uint32Array(host.memory.buffer,128,12);
header.set([1,35,5,259,1000,35,9,147,1,7]);
const old=host.bindings;
grid.upload(128,8192);
assert.notEqual(host.bindings,old);
const active=host.bindings;
assert.equal(grid.stats.sources,35);
assert.equal(grid.stats.profileSamples,7);
assert.equal(grid.stats.overflowTiles,9);
assert.equal(grid.stats.peak,35);
assert.equal(alive.size,2);
host.memory.grow(1);
grid.upload(128,8192);
assert.equal(host.bindings,active);
grid.upload(128,16384);
assert.notEqual(host.bindings,active);
assert.equal(alive.size,2);
grid.upload(128,16400);
assert.equal(grid.stats.reason,"device binding limit");
assert.equal(grid.current,grid.empty);
assert.equal(alive.size,1);
fail=true;
grid.upload(128,8192);
assert.equal(grid.stats.reason,"allocation failed");
assert.equal(grid.current,grid.empty);
fail=false;
grid.upload(128,8192);
assert.equal(grid.stats.active,true);
grid.upload(0,0);
assert.equal(grid.stats.reason,"disabled");
assert.equal(alive.size,1);
assert.deepEqual(writes,[8192,8192,16384,8192]);
assert.deepEqual(uploads,writes);
grid.dispose();
assert.equal(alive.size,0);
console.log("Tiled-light host allocation, fallback, memory growth and release checks passed.");
