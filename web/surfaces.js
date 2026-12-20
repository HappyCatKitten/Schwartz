// Build packed surface mip chains once at upload. One scratch renderbuffer
// is reused by every layer and level, including any calibrated plant masks.
// Keeping source and destination separate avoids a WebGL feedback loop.
function filterSurfaceMips(device, texture, width, height, layers, plants=null) {
    if (!layers || (!plants && Math.max(width,height)===1)) return;
    const gl=device.gl, target=gl.TEXTURE_2D_ARRAY;
    const program=gl.createProgram(), fbo=gl.createFramebuffer(), scratch=gl.createRenderbuffer();
    const flags=[gl.DEPTH_TEST,gl.CULL_FACE,gl.BLEND,gl.SCISSOR_TEST,gl.DITHER].filter(f=>gl.isEnabled(f));
    const shader=(type,body)=>{
        const sh=gl.createShader(type);
        gl.shaderSource(sh,"#version 300 es\n"+body);
        gl.compileShader(sh);
        gl.attachShader(program,sh);
        gl.deleteShader(sh);
        return sh;
    };
    try {
        const vs=shader(gl.VERTEX_SHADER,`
        void main(){
            vec2 p=vec2((gl_VertexID<<1)&2,gl_VertexID&2);
            gl_Position=vec4(p*2.-1.,0.,1.);
        }`);
        let body=`
        void main(){
            ivec2 size=textureSize(surfaceMap,level).xy;
            // Each mip texel spans two or three parent texels per axis.
            // Weight the edges so odd and one-pixel dimensions keep energy.
            vec2 span=vec2(size)/vec2(max(size/2,ivec2(1)));
            vec2 lo=floor(gl_FragCoord.xy)*span,hi=lo+span;
            ivec2 start=ivec2(lo);
            vec3 normal=vec3(0.);
            float width2=0.,metal=0.;
            for(int y=0;y<3;y++){
                if(float(start.y+y)>=hi.y || start.y+y>=size.y)break;
                for(int x=0;x<3;x++){
                    ivec2 p=start+ivec2(x,y);
                    if(float(p.x)>=hi.x || p.x>=size.x)break;
                    vec2 area=min(hi,vec2(p)+1.)-max(lo,vec2(p));
                    float weight=area.x*area.y/(span.x*span.y);
                    vec4 s=texelFetch(surfaceMap,ivec3(p,layer),level);
                    vec2 xy=2.*s.xy-1.;
                    vec3 n=vec3(xy,sqrt(max(1.e-6,1.-dot(xy,xy))));
                    normal+=normalize(n)*weight;
                    float a=s.z*s.z;
                    width2+=weight*a*a;
                    metal+=weight*s.w;
                }
            }
            // GGX alpha is perceptual roughness squared. Broaden the lobe
            // by the per-axis normal spread before renormalizing.
            float variance=max(0.,1.-dot(normal,normal));
            float r=sqrt(sqrt(min(1.,width2+.5*variance)));
            result=vec4(.5*normalize(normal).xy+.5,r,metal);
        }`;
// @if canopy
        if(plants)body=`
        uniform vec3 correction;
        void main(){
            ivec3 p=ivec3(ivec2(gl_FragCoord.xy),layer);
            vec4 value=texelFetch(surfaceMap,p,level);
            if(level==0)value.b=pow(value.b,correction.y)*correction.z;
            value.a*=correction.x;
            result=value;
        }`;
// @end
        const fs=shader(gl.FRAGMENT_SHADER,`
        precision highp float;
        precision highp int;
        uniform highp sampler2DArray surfaceMap;
        uniform int level;
        uniform int layer;
        out vec4 result;
        `+body);
        gl.linkProgram(program);
        if(!gl.getProgramParameter(program,gl.LINK_STATUS))
            throw new Error("Cannot filter surface mips. "+gl.getProgramInfoLog(program)+
                gl.getShaderInfoLog(vs)+gl.getShaderInfoLog(fs));
        gl.useProgram(program);
        gl.activeTexture(gl.TEXTURE0);
        gl.bindTexture(target,texture);
        gl.uniform1i(gl.getUniformLocation(program,"surfaceMap"),0);
        const mip=gl.getUniformLocation(program,"level"), layer=gl.getUniformLocation(program,"layer");
        gl.bindFramebuffer(gl.FRAMEBUFFER,fbo);
        gl.bindRenderbuffer(gl.RENDERBUFFER,scratch);
        gl.renderbufferStorage(gl.RENDERBUFFER,gl.RGBA8,
            plants?width:Math.max(1,width>>1),plants?height:Math.max(1,height>>1));
        gl.framebufferRenderbuffer(gl.FRAMEBUFFER,gl.COLOR_ATTACHMENT0,gl.RENDERBUFFER,scratch);
        if(gl.checkFramebufferStatus(gl.FRAMEBUFFER)!==gl.FRAMEBUFFER_COMPLETE)
            throw new Error("Cannot allocate surface mip scratch space.");
        for(const f of flags)gl.disable(f);
        gl.bindVertexArray(device.vertexless);
// @if canopy
        if(plants){
            const curve=gl.getUniformLocation(program,"correction");
            const levels=1+Math.floor(Math.log2(Math.max(width,height)));
            // Bake the nonlinear translucency response first. Then generate
            // unscaled mips once, so alpha corrections never accumulate.
            for(let i=0;i<levels;i++){
                gl.viewport(0,0,width,height);
                gl.uniform1i(mip,i);
                for(const {index,scales,power,gain} of plants){
                    const factor=scales?.[i]??1;
                    if(i===0 ? power===1 && gain===1 : factor===1)continue;
                    gl.uniform1i(layer,index);
                    gl.uniform3f(curve,factor,power,gain);
                    gl.drawArrays(gl.TRIANGLES,0,3);
                    gl.copyTexSubImage3D(target,i,0,0,index,0,0,width,height);
                }
                if(i===0)gl.generateMipmap(target);
                width=Math.max(1,width>>1);height=Math.max(1,height>>1);
            }
            return;
        }
// @end
        for(let i=0;width>1||height>1;i++){
            width=Math.max(1,width>>1);height=Math.max(1,height>>1);
            gl.viewport(0,0,width,height);
            gl.uniform1i(mip,i);
            for(let j=0;j<layers;j++){
                gl.uniform1i(layer,j);
                gl.drawArrays(gl.TRIANGLES,0,3);
                gl.copyTexSubImage3D(target,i+1,0,0,j,0,0,width,height);
            }
        }
    } finally {
        gl.bindFramebuffer(gl.FRAMEBUFFER,null);
        gl.bindRenderbuffer(gl.RENDERBUFFER,null);
        gl.bindVertexArray(null);
        gl.useProgram(null);
        gl.deleteProgram(program);
        gl.deleteRenderbuffer(scratch);
        gl.deleteFramebuffer(fbo);
        for(const f of flags)gl.enable(f);
    }
}

// @if canopy
function plantFilters(layers,width,height){
    const filters=[],key=width+"x"+height;
    for(const [index,{coverage,transmission}] of layers.entries()){
        if(!coverage&&!transmission)continue;
        const scales=coverage?.[key];
        if(coverage && (!Array.isArray(scales) ||
            scales.length!==1+Math.floor(Math.log2(Math.max(width,height))) ||
            scales[0]!==1 || !scales.every(k=>Number.isFinite(k)&&k>=.25&&k<=4)))
            throw new Error("Invalid cutout coverage curve.");
        if(transmission && (!Array.isArray(transmission)||transmission.length!==2||
            !transmission.every(k=>Number.isFinite(k)&&k>0&&k<=16)))
            throw new Error("Invalid transmission mask response.");
        const [power,gain]=transmission??[1,1];
        filters.push({index,scales,power,gain});
    }
    return filters.length?filters:null;
}
// @end

// Scene-linear multipliers from imported sky and directional lights.
Schwartz.prototype.setIllumination = function(tints=null) {
    this.assertActive();
    const {sky=[1,1,1],sun=[1,1,1]}=tints??{};
    if(![sky,sun].every(c=>Array.isArray(c)&&c.length===3&&
        c.every(x=>Number.isFinite(x)&&x>=0&&x<=16))||
        !this.api.illumination(+(tints!==null),...sky,...sun))
        throw new RangeError("Use linear RGB triples between 0 and 16.");
    this.reset=true;
};

// @if jobs
// Two decoded layers can be ready or in use. Copy whichever finishes first
// into its original slice. Publish only after every layer and mip is valid.
class SurfaceTransfers {
    static burst=4*1024*1024;
    constructor(owner,read,progress,total){
        this.owner=owner;
        this.read=read;
        this.progress=progress;
        this.total=total;
        this.bytes=this.copies=this.loaded=0;
    }
    async pause(aborted){
        const h=this.owner.device;
        // A queue fence paces this loader only. Drawing and the next decode
        // stay independent, including while GPU feedback is delayed.
        // A chain of scheduler continuations can starve WebGL presentation
        // while copying a large atlas. Allow the next visible draw between
        // large strips. A hidden tab or offscreen player must still progress.
        const paced=h.gl&&this.bytes>SurfaceTransfers.burst/2&&
            typeof requestAnimationFrame==="function"&&globalThis.document?.visibilityState==="visible";
        const turn=paced?new Promise(resolve=>{
            const frame=requestAnimationFrame(()=>{clearTimeout(timer);resolve()});
            const timer=setTimeout(()=>{cancelAnimationFrame(frame);resolve()},64);
        }):globalThis.scheduler?.yield?.()??new Promise(resolve=>setTimeout(resolve,0));
        await Promise.race([aborted,Promise.all([turn,h.gpu?.queue.onSubmittedWorkDone()])]);
        this.owner.assertActive();
        this.bytes=this.copies=0;
        this.owner.jobs.counts.surfaceYields++;
    }
    async upload(files,copy){
        if(!files.length)return;
        const {owner}=this, {jobs}=owner, counts=jobs.counts;
        const cancel=new AbortController(), {signal}=cancel;
        const stop=()=>cancel.abort();
        const aborted=new Promise(resolve=>{
            signal.addEventListener("abort",()=>resolve({error:signal.reason}),{once:true});
        });
        jobs.controller.signal.throwIfAborted();
        jobs.controller.signal.addEventListener("abort",stop,{once:true});
        const decode=async index=>{
            const bytes=await this.read(files[index]);
            signal.throwIfAborted();
            return jobs.decodeImage(new Blob([bytes],{type:"image/webp"}),signal);
        };
        let next=0;
        const pending=new Map();
        const launch=()=>{
            if(next===files.length)return;
            const index=next++;
            pending.set(index,decode(index).then(image=>({index,image}),error=>({index,error})));
        };
        try{
            launch();launch();
            while(pending.size){
                const result=await Promise.race([aborted,...pending.values()]);
                pending.delete(result.index);
                if("error" in result)throw result.error;
                const {image,index}=result;
                try{
                    const stride=4*image.width,rows=Math.floor(SurfaceTransfers.burst/stride);
                    if(!(rows>0&&stride>0&&image.height>0))throw new Error("Invalid surface dimensions.");
                    for(let y=0;y<image.height;y+=rows){
                        const height=Math.min(rows,image.height-y),bytes=height*stride;
                        if(this.copies>=2||this.bytes+bytes>SurfaceTransfers.burst)await this.pause(aborted);
                        owner.assertActive();
                        await copy(image,index,y,height);
                        counts.surfaceBytes+=bytes;
                        counts.surfaceCopies++;
                        this.bytes+=bytes;
                        this.copies++;
                        counts.maxSurfaceBurst=Math.max(counts.maxSurfaceBurst,this.bytes);
                        counts.maxSurfaceCopies=Math.max(counts.maxSurfaceCopies,this.copies);
                    }
                }finally{image.close();}
                owner.assertActive();
                this.progress?.(++this.loaded,this.total);
                owner.assertActive();
                launch();
            }
        }finally{
            jobs.controller.signal.removeEventListener("abort",stop);
            stop();
            for(const task of pending.values())task.then(({image})=>image?.close());
        }
    }
}
// @end

// Surface staging. Validate the entire table in Rust before doing
// any asynchronous I/O. Swap all arrays together so a failed load remains
// recoverable, including during an interactive change of scene.
Schwartz.prototype.mountSurfaces = async function(pack, read, progress) {
    this.assertActive();
// @if city_stream
    this.city.requireFree();
// @end
    if (this.loadingSurfaces) throw new Error("A surface set is already loading.");
    const {device,api}=this, gl=device.gl;
    const {layers, materials, instances=[], decals=[], images=[], lightmaps=[]}=pack;
    const sources=["a","b","c"].map(key=>layers.map(layer=>layer[key])).concat([images,lightmaps]);
    const maxLayers=
// @if wgsl
        device.surfaces?device.gpu.limits.maxTextureArrayLayers:
// @end
        gl.getParameter(gl.MAX_ARRAY_TEXTURE_LAYERS);
    if (pack.version!==1 || typeof read!=="function" ||
        sources.some(files=>files.length>Math.min(256,maxLayers)) ||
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
    if(pack.surfaceLayers!==undefined) {
// @if material_layers
        const options=pack.surfaceLayers;
        if(!Array.isArray(options)||options.length!==materials.length)
            throw new Error("Provide one surfaceLayers entry per material.");
        for (const layer of options) {
            if(layer!==null && (typeof layer!=="object"||Array.isArray(layer)))
                throw new Error("Expected an optical layer or null.");
            const {coat=0,coatRoughness=.2,anisotropy=0,direction=0,detail=-1,repeat=[1,1],
                detailStrength=1,coverage=0,contrast=0,baseHeight=.5,wetness=0}=layer??{};
            if(!Array.isArray(repeat)||repeat.length!==2)
                throw new Error("Detail repeat requires two scale factors.");
            record([coat,coatRoughness,anisotropy,direction,detail,...repeat,
                detailStrength,coverage,contrast,baseHeight,wetness],12);
        }
// @else
        throw new Error("This build needs the material_layers module.");
// @end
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
// @if wgsl
    if(device.surfaces){
        this.loadingSurfaces=true;
        try {
            // Scene edits during image decoding may reuse the Wasm buffer.
            await device.surfaces.mount(this,pack,sources,this.buffer(floats).slice(),read,progress,
// @if landscapes
                land,
// @end
            );
            this.reset=true;
        }finally{this.loadingSurfaces=false;}
        return;
    }
// @end
    const temp=[], target=gl.TEXTURE_2D_ARRAY;
    const maxSize=gl.getParameter(gl.MAX_TEXTURE_SIZE);
    let loaded=0;
    const total=sources.reduce((n,row)=>n+row.length,0);
// @if jobs
    const stage=new SurfaceTransfers(this,read,progress,total);
// @end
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
            // Hardware filtering and mip generation operate on linear RGB.
            // Alpha still carries unmodified occlusion or decal coverage.
            // C is emissive sRGB in the ordinary pack. Landscape packs
            // share it with a linear height field.
            const format=i===0||i===3||(i===2&&!pack.environment)?gl.SRGB8_ALPHA8:gl.RGBA8;
            const allocate=(w,h)=>{
                if(w>maxSize || h>maxSize) throw new Error("Surface texture exceeds GPU limits.");
                gl.bindTexture(target,texture);
                gl.texStorage3D(target,mip?1+Math.floor(Math.log2(Math.max(w,h))):1,
                    format,w,h,Math.max(1,files.length));
                gl.texParameteri(target,gl.TEXTURE_WRAP_S,i<3||i===6?gl.REPEAT:gl.CLAMP_TO_EDGE);
                gl.texParameteri(target,gl.TEXTURE_WRAP_T,i<3?gl.REPEAT:gl.CLAMP_TO_EDGE);
                gl.texParameteri(target,gl.TEXTURE_MIN_FILTER,mip?gl.LINEAR_MIPMAP_LINEAR:gl.LINEAR);
                gl.texParameteri(target,gl.TEXTURE_MAG_FILTER,gl.LINEAR);
                if (device.aniso && i<=3) gl.texParameterf(target,device.aniso.TEXTURE_MAX_ANISOTROPY_EXT,
                    Math.min(8,gl.getParameter(device.aniso.MAX_TEXTURE_MAX_ANISOTROPY_EXT)));
            };
            if(!files.length) allocate(1,1);
            let width,height;
// @if jobs
            await stage.upload(files,async (bmp,layer,y,rows)=>{
                if(!width)allocate(width=bmp.width,height=bmp.height);
                if(bmp.width!==width||bmp.height!==height)
                    throw new Error("Mismatched texture sizes within an array.");
                const source=rows===height?bmp:await createImageBitmap(bmp,0,y,width,rows,
                    {premultiplyAlpha:"none",colorSpaceConversion:"none"});
                try{
                    this.assertActive();
                    gl.bindTexture(target,texture);
                    gl.texSubImage3D(target,0,0,y,layer,width,rows,1,gl.RGBA,gl.UNSIGNED_BYTE,source);
                }finally{if(source!==bmp)source.close();}
            });
// @else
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
// @end
            gl.bindTexture(target,texture);
            let plants=null;
// @if canopy
            if(i===2 && environment)plants=plantFilters(layers,width,height);
// @end
            if(i===1||plants)filterSurfaceMips(device,texture,width,height,files.length,plants);
            else if(mip)gl.generateMipmap(target);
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
