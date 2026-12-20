// Run last on a disposable page. Replace the pack using the public loader
// to exercise Rust validation, decoding, GPU allocation and mip generation.
export async function inspectSurfaces() {
    const engine=film.e, {gl,textures}=engine.device;
    const frame=gl.createFramebuffer();
    const images={};
    const bitmap=async (name,w,h,texel)=>{
        const canvas=document.createElement("canvas");
        canvas.width=w;canvas.height=h;
        const ctx=canvas.getContext("2d"), image=ctx.createImageData(w,h);
        for(let i=0;i<w*h;i++)image.data.set(texel(i),i*4);
        ctx.putImageData(image,0,0);
        const blob=await new Promise(resolve=>canvas.toBlob(resolve,"image/png"));
        images[name]=new Uint8Array(await blob.arrayBuffer());
    };
    const load=()=>engine.mountSurfaces({
        version:1,materials:[[1,1,1,0,1,1,1,0,0,0,1,1]],
        layers:[{a:"a",b:"b",c:"c"}],images:["a"]
    },key=>images[key]);
    const read=(id,level)=>{
        gl.bindFramebuffer(gl.FRAMEBUFFER,frame);
        gl.framebufferTextureLayer(gl.FRAMEBUFFER,gl.COLOR_ATTACHMENT0,textures[id],level,0);
        if(gl.checkFramebufferStatus(gl.FRAMEBUFFER)!==gl.FRAMEBUFFER_COMPLETE)
            throw Error("Unreadable mip "+id+" / "+level);
        const rgba=new Uint8Array(4);
        gl.readPixels(0,0,1,1,gl.RGBA,gl.UNSIGNED_BYTE,rgba);
        gl.bindFramebuffer(gl.FRAMEBUFFER,null);
        if(gl.getError()!==gl.NO_ERROR)throw Error("Material readback failed.");
        return [...rgba];
    };
    try{
        await bitmap("a",2,2,i=>i&1?[255,255,255,255]:[0,0,0,85]);
        images.c=images.a;
        await bitmap("b",2,2,i=>i&1?[204,129,51,255]:[51,129,51,85]);
        await load();
        const albedo=read(33,1), glow=read(35,1), decal=read(36,1), slopes=read(34,1);
        // Flat normals must retain roughness. The last column of an odd
        // width must still contribute to the final metallic value.
        await bitmap("b",5,3,i=>[128,128,64,i%5===4?255:51]);
        await load();
        const odd=read(34,2);
        await bitmap("b",1,2,i=>[128,128,i?204:51,255]);
        await load();
        return {albedo,glow,decal,slopes,odd,rough:read(34,1)};
    }finally{gl.deleteFramebuffer(frame)}
}

export function checkSurfaces(result){
    const expected={
        albedo:[188,188,188,170],glow:[188,188,188,170],decal:[188,188,188,170],
        slopes:[128,129,255*(.2**4+.28*.36)**.25,170],
        odd:[128,128,64,(255+4*51)/5],
        rough:[128,128,255*((.2**4+.8**4)/2)**.25,255]
    };
    for(const [key,rgba] of Object.entries(expected)){
        if(rgba.some((v,i)=>Math.abs(v-result[key][i])>3))
            throw Error(key+" mip "+result[key]+" differs from "+rgba.map(Math.round));
    }
}
