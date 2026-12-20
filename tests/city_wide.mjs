// Exercise 64-bit HTTP, JS, Wasm and Rust offsets without creating a huge file.
// Prepend repeated, unreferenced texture pages. Their data and checksums are
// valid, but the client must never ask for them. The original layer IDs stay
// stable because the extra records follow the existing layers in the index.
import assert from "node:assert/strict";
import {crc32,gunzipSync,gzipSync} from "node:zlib";

export function widenCity(file){
    const header=Buffer.from(file.subarray(0,32));
    const oldIndex=Number(header.readBigUInt64LE(8));
    const index=gunzipSync(file.subarray(oldIndex),{maxOutputLength:64<<20});
    assert.equal(crc32(index),header.readUInt32LE(24));
    const side=index.readUInt32LE(8),layers=index.readUInt32LE(12);
    const records=layers+index.readUInt32LE(20)+index.readUInt32LE(24);
    const base=32+index.readUInt32LE(28);
    const blank=Buffer.alloc(16*side*side-4);
    const page=gzipSync(blank,{level:0}),checksum=crc32(blank);
    // Exercise both a nonzero high word and a low word with its sign bit set.
    const extra=Math.ceil(6*2**30/page.length),shift=extra*page.length;
    assert.ok(layers+extra<=262144);
    const padding=Buffer.alloc(extra*20);
    for(let i=0;i<extra;i++){
        const at=i*20;
        padding.writeBigUInt64LE(BigInt(32+i*page.length),at);
        padding.writeUInt32LE(page.length,at+8);
        padding.writeUInt32LE(blank.length,at+12);
        padding.writeUInt32LE(checksum,at+16);
    }
    for(let i=0;i<records;i++){
        const at=base+i*20;
        index.writeBigUInt64LE(index.readBigUInt64LE(at)+BigInt(shift),at);
    }
    const cut=base+layers*20;
    index.writeUInt32LE(layers+extra,12);
    const directory=Buffer.concat([index.subarray(0,cut),padding,index.subarray(cut)]);
    const packed=gzipSync(directory),startIndex=oldIndex+shift;
    header.writeBigUInt64LE(BigInt(startIndex),8);
    header.writeUInt32LE(packed.length,16);
    header.writeUInt32LE(directory.length,20);
    header.writeUInt32LE(crc32(directory),24);
    const size=startIndex+packed.length;
    return {size,shift,read(start,end){
        if(start===0&&end===31)return header;
        if(start===startIndex&&end===size-1)return packed;
        if(start>=shift+32&&end<startIndex)return file.subarray(start-shift,end-shift+1);
        // Reject accidental reads of padding or wrapped 32-bit offsets.
        return null;
    }};
}
