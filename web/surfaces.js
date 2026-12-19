// WebGL 2 texture staging. Validate the entire table in Rust before doing
// any asynchronous I/O. Swap all arrays together so a failed load remains
// recoverable, including during an interactive change of scene.
Schwartz.prototype.mountSurfaces = async function(pack, read, progress) {
    this.assertActive();
    if (this.loadingSurfaces) throw new Error("A surface set is already loading.");
    const {device,api}=this, gl=device.gl;
    const {layers, materials, instances=[], decals=[], images=[], lightmaps=[]}=pack;
    const sources=["a","b","c"].map(key=>layers.map(layer=>layer[key])).concat([images,lightmaps]);
    if (pack.version!==1 || typeof read!=="function" ||
        sources.some(files=>files.length>Math.min(256,gl.getParameter(gl.MAX_ARRAY_TEXTURE_LAYERS))) ||
        !materials.length || materials.length>1024 || instances.length>60000 || decals.length>4096)
        throw new Error("Unsupported surface set.");
    const data=[materials.length,instances.length,decals.length,layers.length,images.length,
        lightmaps.length,instances.reduce((n,x)=>Math.max(n,x.id),0),pack.wetness??0];
    const record=(a,n)=>{
        if (!Array.isArray(a) || a.length!==n || !a.every(Number.isFinite))
            throw new Error("Invalid surface record.");
        data.push(...a);
    };
    for (const m of materials) record(m,12);
    for (const d of decals) record(d,24);
    for (const {id,rect=[0,0,0,0],map=-1,local=false,refs=[]} of instances){
        if(!Array.isArray(refs) || refs.length>64) throw new Error("Too many decals per instance.");
        data.push(id);
        record(rect,4);
        data.push(map,refs.length,+local,...refs);
    }
    this.buffer(data.length).set(data);
    const floats=api.surface_table(data.length);
    if(!floats) throw new Error("Invalid surface table or layer index.");
// @if landscapes
    const {environment,groundScales=[]}=pack;
    let land=new Float32Array(48);
    if(environment) {
        const {spin,strength,saturation,sh,solarY}=environment;
        if(!Array.isArray(pack.auxiliary)||pack.auxiliary.length!==2 ||
            ![4,5].includes(groundScales.length) || !Array.isArray(sh) || sh.length!==9 ||
            !sh.every(row=>Array.isArray(row)&&row.length===3&&row.every(Number.isFinite)))
            throw new Error("Missing environment or paint data.");
        land.set([Math.cos(spin),Math.sin(spin),strength,saturation,1,solarY,groundScales.length,
            groundScales[4]??0,...groundScales.slice(0,4)]);
        for(let i=0;i<9;i++)land.set(sh[i],12+4*i);
        // Optional sea-plane irradiance, packed in the unused SH padding.
        if(pack.sea){
            const {layer,origin,size}=pack.sea;
            if(!Number.isInteger(layer)||layer<0||layer>=lightmaps.length||
                origin?.length!==2||!origin.every(Number.isFinite)||!(size>0))
                throw new Error("Invalid sea plane lightmap.");
            land[15]=layer+1;land[19]=origin[0];land[23]=origin[1];land[27]=1/size;
        }
        if(!land.every(Number.isFinite))throw new Error("Invalid environment.");
    }
    sources.push([],environment?[pack.auxiliary[0]]:[],environment?[pack.auxiliary[1]]:[]);
// @end
    const temp=[], target=gl.TEXTURE_2D_ARRAY;
    const maxSize=gl.getParameter(gl.MAX_TEXTURE_SIZE);
    let loaded=0;
    const total=sources.reduce((n,row)=>n+row.length,0);
    this.loadingSurfaces=true;
    try {
        const table=temp[5]=gl.createTexture();
        gl.bindTexture(gl.TEXTURE_2D,table);
        gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA32F,256,floats/1024,0,gl.RGBA,gl.FLOAT,this.buffer(floats));
        gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,gl.NEAREST);
        gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MAG_FILTER,gl.NEAREST);
        for (const [i,files] of sources.entries()){
            if(i===5)continue;
            const texture=temp[i]=gl.createTexture(), mip=i!==4;
            const allocate=(w,h)=>{
                if(w>maxSize || h>maxSize) throw new Error("Surface texture exceeds GPU limits.");
                gl.bindTexture(target,texture);
                gl.texStorage3D(target,mip?1+Math.floor(Math.log2(Math.max(w,h))):1,
                    gl.RGBA8,w,h,Math.max(1,files.length));
                gl.texParameteri(target,gl.TEXTURE_WRAP_S,i<3||i===6?gl.REPEAT:gl.CLAMP_TO_EDGE);
                gl.texParameteri(target,gl.TEXTURE_WRAP_T,i<3?gl.REPEAT:gl.CLAMP_TO_EDGE);
                gl.texParameteri(target,gl.TEXTURE_MIN_FILTER,mip?gl.LINEAR_MIPMAP_LINEAR:gl.LINEAR);
                gl.texParameteri(target,gl.TEXTURE_MAG_FILTER,gl.LINEAR);
                if (device.aniso && i<3) gl.texParameterf(target,device.aniso.TEXTURE_MAX_ANISOTROPY_EXT,
                    Math.min(8,gl.getParameter(device.aniso.MAX_TEXTURE_MAX_ANISOTROPY_EXT)));
            };
            if(!files.length) allocate(1,1);
            let width,height;
            // Keep at most four decoded images live, even on mobile.
            for(let start=0;start<files.length;start+=4){
                const results=await Promise.allSettled(files.slice(start,start+4).map(async file=>{
                    const bytes=await read(file);
                    return createImageBitmap(new Blob([bytes],{type:"image/webp"}),
                        {premultiplyAlpha:"none",colorSpaceConversion:"none"});
                }));
                try{
                    this.assertActive();
                    for(const [j,result] of results.entries()){
                        if(result.status==="rejected") throw result.reason;
                        const bmp=result.value;
                        if(!width) allocate(width=bmp.width,height=bmp.height);
                        if(bmp.width!==width || bmp.height!==height)
                            throw new Error("Mismatched texture sizes within an array.");
                        gl.bindTexture(target,texture);
                        gl.texSubImage3D(target,0,0,0,start+j,width,height,1,gl.RGBA,gl.UNSIGNED_BYTE,bmp);
                        progress?.(++loaded,total);
                    }
                }finally{
                    for(const r of results) if(r.status==="fulfilled") r.value.close();
                }
            }
            gl.bindTexture(target,texture);
            if(mip)gl.generateMipmap(target);
            if(gl.getError()!==gl.NO_ERROR)throw new Error("Surface texture upload failed.");
        }
// @if landscapes
        for(const p of device.programs)if(p?.handle) {
            gl.useProgram(p.handle);
            for(let i=0;i<12;i++){
                const loc=gl.getUniformLocation(p.handle,"uLand["+i+"]");
                if(loc===null)continue;
                gl.uniform4fv(loc,land.subarray(i*4,i*4+4));
            }
        }
// @end
        temp.forEach((tex,i)=>{
            const slot=i<6?i+33:i+35;
            gl.deleteTexture(device.textures[slot]??null);
            device.textures[slot]=tex;
        });
        temp.length=0;
        this.reset=true;
    }finally{
        this.loadingSurfaces=false;
        for(const tex of temp) if(tex)gl.deleteTexture(tex);
    }
};
