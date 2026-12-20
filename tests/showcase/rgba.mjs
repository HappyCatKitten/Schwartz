import {crc32,deflateSync} from "node:zlib";

// Save the exact readback being compared. A second round trip through a
// browser's 2D canvas export can perturb low RGB bits on some devices.
export function png(bytes,width,height){
    if(bytes.length!==width*height*4)throw Error("Expected an RGBA8 frame.");
    function chunk(tag,data=Buffer.alloc(0)){
        const out=Buffer.alloc(12+data.length);
        out.writeUInt32BE(data.length,0);
        out.write(tag,4,4,"ascii");
        data.copy(out,8);
        out.writeUInt32BE(crc32(out.subarray(4,-4)),out.length-4);
        return out;
    }
    const header=Buffer.alloc(13);
    header.writeUInt32BE(width,0);
    header.writeUInt32BE(height,4);
    header.set([8,6],8);
    const stride=4*width,rows=Buffer.alloc((stride+1)*height);
    for(let i=0;i<height;i++)bytes.copy(rows,i*(stride+1)+1,i*stride,(i+1)*stride);
    return Buffer.concat([Buffer.from("89504e470d0a1a0a","hex"),chunk("IHDR",header),
        chunk("IDAT",deflateSync(rows)),chunk("IEND")]);
}
