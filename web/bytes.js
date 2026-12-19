function decodeBytes(encoded) {
    if (Uint8Array.fromBase64) return Uint8Array.fromBase64(encoded);
    const raw=atob(encoded);
    const bytes=new Uint8Array(raw.length);
    for(let i=0;i<raw.length;i++) bytes[i]=raw.charCodeAt(i);
    return bytes;
}

// @if compact
async function decodePayload(encoded) {
    if(typeof DecompressionStream==="undefined"){
        throw new Error("Compressed bundles require DecompressionStream. Rebuild without --compact for this browser.");
    }
    const source=new Blob([decodeBytes(encoded)]).stream().pipeThrough(new DecompressionStream("gzip"));
    return new Uint8Array(await new Response(source).arrayBuffer());
}
// @else
const decodePayload=decodeBytes;
// @end
