// Run with Node alone. Pass a bake directory for the pixel checks.
import assert from "node:assert/strict";
import {readFile} from "node:fs/promises";
import {join} from "node:path";
import {header,layout,probes} from "./bake.mjs";

const sample=[{center:[-5,1,2],radius:7,half:[3,1,4],fade:.5}];
assert.deepEqual(header(sample,192).subarray(0,16),Buffer.from("534352450100000001000000c0000000","hex"));
assert.equal(header(sample,192).readFloatLE(16),-5);
assert.equal(header(sample,192).readFloatLE(44),.5);
assert.throws(()=>header([{...sample[0],radius:0}],192));
assert.throws(()=>header([{...sample[0],radius:1e40}],192));
assert.throws(()=>header([{...sample[0],fade:1.1}],192));
assert.deepEqual(layout(192).map(({x,y,side})=>[x,y,side]),[
    [0,0,192],[588,0,96],[588,200,48],[588,304,24],[888,0,12],[888,32,6]
]);
assert.throws(()=>layout(100));
const sphere={cls:"SphereReflectionCapture",visible:true,p:[10,20,30],bounds:[[],[3000]]};
const records=probes({actors:[sphere,sphere,sphere,{...sphere,visible:false}]});
assert.equal(records.length,7);
assert.deepEqual(records[0].center,[.1,.3,.2]);
assert.equal(records[0].radius,30);
assert.throws(()=>probes({actors:[]}));

function coverage(edge) {
    const w=6*(edge+4), h=2*(edge+4);
    const mask=new Uint8Array(w*h);
    for(const {x,y,side} of layout(edge)) {
        const cell=side+4;
        assert(x+3*cell<=w && y+2*cell<=h);
        for(let row=y;row<y+2*cell;row++)for(let col=x;col<x+3*cell;col++){
            const offset=w*row+col;
            assert.equal(mask[offset],0,"Overlapping roughness levels");
            mask[offset]=1;
        }
    }
    return mask;
}
for(const edge of [128,192,256])coverage(edge);

// Walk all four borders of every cube face. Each ray must appear twice.
// Compare bilinear values half way between a gutter and its interior.
function seamDifference(data,width,{x,y,side:n}) {
    const edges=new Map();
    let sum=0,count=0;
    for(let f=0;f<6;f++){
        const left=x+(f%3)*(n+4)+2,bottom=y+Math.floor(f/3)*(n+4)+2;
        for(const a of [-1,1])for(let i=0;i<n;i++)for(const vertical of [true,false]){
            const u=vertical?n*a:2*i+1-n,v=vertical?2*i+1-n:n*a;
            const key=[[n,v,u],[-n,v,-u],[u,n,v],[u,-n,-v],[-u,v,n],[u,v,-n]][f].join();
            const j=a<0?0:n-1;
            const b=4*((bottom+(vertical?i:j))*width+left+(vertical?j:i));
            const offset=4*a*(vertical?1:width);
            const rgb=[0,1,2].map(k=>(data[b+k]+data[b+k+offset])*.5);
            if(!edges.has(key)) {edges.set(key,rgb);continue}
            const prior=edges.get(key);
            edges.delete(key);
            for(let c=0;c<3;c++){sum+=Math.abs(rgb[c]-prior[c]);count++}
        }
    }
    assert.equal(edges.size,0);
    return sum/count;
}

async function verify(folder,preset) {
    const info=JSON.parse(await readFile(join(folder,preset+".json"),"utf8"));
    const bytes=await readFile(join(folder,preset+".scre"));
    const {edge,records}=info;
    const prefix=header(records,edge);
    assert.deepEqual(bytes.subarray(0,prefix.length),prefix);
    assert.deepEqual(info.layout,layout(edge));
    const mask=coverage(edge),stride=mask.length*4,w=6*(edge+4);
    assert.equal(bytes.length,prefix.length+records.length*stride);
    const seams=info.layout.map(()=>0);
    for(const [i,p] of records.entries()) {
        const start=prefix.length+i*stride;
        const data=bytes.subarray(start,start+stride);
        for(let j=0;j<mask.length;j++){
            if(!mask[j])assert.equal(data.readUInt32LE(j*4),0,"Nonzero atlas padding");
            else assert(data[j*4+3]>0,"Missing radial depth");
        }
        // Three low probes have a clear view straight down to the road.
        if(["Intersection","Garage","Street"].includes(p.name)){
            const at=(edge+4)*1.5*w+(edge+4)*.5;
            const radius=64*data[at*4+3]/255;
            assert(Math.abs(radius-p.center[1]-.005)<.14,"Unexpected -Y depth");
        }
        for(const [j,l] of info.layout.entries())seams[j]+=seamDifference(data,w,l)/records.length;
    }
    console.log(preset,"mean absolute edge error, in encoded bytes",seams.map(n=>n.toFixed(3)));
    assert(seams.every(value=>value<2),"Check cube face orientation or gutters");
}
if(process.argv[2])for(const mode of ["day","night"])await verify(process.argv[2],mode);
console.log("Passed SCRE header and cube layout checks.");
