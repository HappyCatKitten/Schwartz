// Mount the same Rust-validated surface table on WebGPU. Keep in-flight
// sets detached from the render graph until every layer and mip is ready.
class GpuSurfaces {
    constructor(host){
        this.host=host;
        this.filters=Object.create(null);
    }
    image(slot,width=1,height=1,layers=1,format="rgba8unorm",mipLevelCount=1){
        const table=slot===38;
        const tex=this.host.gpu.createTexture({
            label:"surface "+slot,size:[width,height,layers],format,mipLevelCount,
            usage:GPUTextureUsage.COPY_DST|GPUTextureUsage.TEXTURE_BINDING|
                (table?0:GPUTextureUsage.RENDER_ATTACHMENT)
        });
        return {tex,view:tex.createView({dimension:table?"2d":"2d-array"})};
    }
    async prepare(src){
        const h=this.host, d=h.gpu;
        const linear={minFilter:"linear",magFilter:"linear",mipmapFilter:"linear"};
        this.repeat=d.createSampler({...linear,addressModeU:"repeat",addressModeV:"repeat",maxAnisotropy:8});
        this.clamp=d.createSampler({...linear,maxAnisotropy:8});
        // Empty sets must still be bindable when a scene starts without
        // imported surfaces or renders while the first set is in flight.
        for(let slot=33;slot<=37;slot++)h.textures[slot]=this.image(slot);
        h.textures[38]=this.image(38,256,1,1,"rgba32float");
// @if landscapes
        this.sky=d.createSampler({...linear,addressModeU:"repeat"});
        this.land=d.createBuffer({label:"landscape",size:192,usage:GPUBufferUsage.UNIFORM|GPUBufferUsage.COPY_DST});
        for(let slot=41;slot<=42;slot++)h.textures[slot]=this.image(slot);
// @end
        const module=src.surface_mips;
        const filter=async(name,entryPoint,format="rgba8unorm")=>{
            this.filters[name]=await this.host.library.request({
                label:"surface "+name,layout:"auto",vertex:{module,entryPoint:"fullScreen"},
                fragment:{module,entryPoint,targets:[{format}]}
            });
        };
        await Promise.all([
            filter("linear","surfaceAverage"),
            filter("srgb","surfaceAverage","rgba8unorm-srgb"),
            filter("normal","surfaceNormalMip"),
// @if canopy
            filter("plant","surfaceCorrect"),
// @end
        ]);
    }

    bind(key,bind,mirror){
        const image=(slot,source=slot)=>bind(slot,this.host.textures[source].view);
        switch(key){
// @if water
            case "mirrorMesh":
// @end
            case "mesh":case "ground":case "visibilityMaterial":
                image(33);image(34);image(36);image(37);bind(65,this.clamp);
// @if landscapes
                image(42);bind(44,{buffer:this.land});
// @end
                // The prepass and visibility ID shader test exactly the
                // same opacity texture through the same anisotropic sampler.
            case "nearDepth":case "farDepth":case "pageDepth":case "panelDepth":
            case "earlyGeometry":case "visibilityId":
                image(35);image(38);bind(64,this.repeat);return;
// @if water
            case "mirrorLighting":mirror=true;break;
// @end
            case "lighting":break;
            case "resolve":
// @if landscapes
// @if ocean
                image(37);bind(65,this.clamp);
// @end
// @end
// @if reflections
                break;
// @else
// @if screen_effects
                this.bindSky(bind,image);
// @end
                return;
// @end
            default:return;
        }
        image(39,mirror?40:39);
        this.bindSky(bind,image);
    }
    bindSky(bind,image){
// @if landscapes
        image(41);bind(44,{buffer:this.land});bind(66,this.sky);
// @end
    }

    // Limit error scopes to one synchronous submission. Async reads and
    // progress callbacks may run other rendering work on the same device.
    async checked(upload){
        const d=this.host.gpu;
        d.pushErrorScope("out-of-memory");
        d.pushErrorScope("validation");
        try {upload();}
        finally {
            const [invalid,oom]=await Promise.all([d.popErrorScope(),d.popErrorScope()]);
            if(invalid||oom)throw new Error("Surface texture upload failed. "+(invalid||oom).message);
        }
    }

    mips(tex,first,count,normal,plants){
        const h=this.host, d=h.gpu;
        const levels=tex.mipLevelCount;
        if(levels===1&&!plants)return;
        const encoder=d.createCommandEncoder({label:"surface mip chain"});
        const filter=normal?"normal":tex.format==="rgba8unorm-srgb"?"srgb":"linear";
        const render=(name,src,dst,params=null)=>{
            const pipe=this.filters[name];
            const entries=[{binding:1,resource:src}];
            if(name==="linear"||name==="srgb")entries.push({binding:2,resource:h.linear});
            if(params)entries.push({binding:3,resource:params});
            const group=d.createBindGroup({layout:pipe.getBindGroupLayout(0),entries});
            const pass=encoder.beginRenderPass({colorAttachments:[
                {view:dst,loadOp:"clear",storeOp:"store",clearValue:[0,0,0,0]}]});
            pass.setPipeline(pipe);
            pass.setBindGroup(0,group);
            pass.draw(3);
            pass.end();
        };
// @if canopy
        // The base transfer curve precedes mip generation. Correct alpha
        // only after the chain is complete so scales never accumulate.
        let scratch,params;
        try {
            const stride=d.limits.minUniformBufferOffsetAlignment;
            const data=plants?new Float32Array(count*levels*stride/4):null;
            const correct=(layer,k,src,plant)=>{
                const factor=plant.scales?.[k]??1;
                if(k===0?plant.power===1&&plant.gain===1:factor===1)return;
                if(!scratch){
                    scratch=d.createTexture({label:"foliage mask",size:[tex.width,tex.height],
                        mipLevelCount:levels,format:"rgba8unorm",
                        usage:GPUTextureUsage.RENDER_ATTACHMENT|GPUTextureUsage.COPY_SRC});
                    params=d.createBuffer({size:data.byteLength,usage:GPUBufferUsage.UNIFORM|GPUBufferUsage.COPY_DST});
                }
                const offset=((layer-first)*levels+k)*stride;
                data.set([factor,plant.power,plant.gain,+(k===0)],offset/4);
                const dst=scratch.createView({baseMipLevel:k,mipLevelCount:1});
                render("plant",src,dst,{buffer:params,offset,size:16});
                encoder.copyTextureToTexture({texture:scratch,mipLevel:k},
                    {texture:tex,mipLevel:k,origin:[0,0,layer]},[Math.max(1,tex.width>>k),Math.max(1,tex.height>>k)]);
            };
// @end
            for(let layer=first;layer<first+count;layer++){
                const views=Array.from({length:levels},(_,k)=>tex.createView({dimension:"2d",
                    baseArrayLayer:layer,arrayLayerCount:1,baseMipLevel:k,mipLevelCount:1}));
// @if canopy
                const plant=plants?.find(p=>p.index===layer);
                if(plant)correct(layer,0,views[0],plant);
// @end
                for(let k=1;k<levels;k++)render(filter,views[k-1],views[k]);
// @if canopy
                if(plant)for(let k=1;k<levels;k++)correct(layer,k,views[k],plant);
// @end
            }
// @if canopy
            if(params)d.queue.writeBuffer(params,0,data);
// @end
            d.queue.submit([encoder.finish()]);
// @if canopy
        } finally {scratch?.destroy();params?.destroy();}
// @end
    }

    async mount(owner,pack,sources,table,read,progress,land){
        const h=this.host, d=h.gpu, temp=[];
        const total=sources.reduce((n,row)=>n+row.length,0);
// @if jobs
        const stage=new SurfaceTransfers(owner,read,progress,total);
// @else
        let loaded=0;
// @end
        try {
            await this.checked(()=>{
                const item=temp[38]=this.image(38,256,table.length/1024,1,"rgba32float");
                d.queue.writeTexture({texture:item.tex},table,{bytesPerRow:4096},[256,table.length/1024]);
            });
            for(const [i,files] of sources.entries()){
                if(i===5)continue;
                const slot=i<5?33+i:35+i;
                let width,height,plants;
                const allocate=(w,h)=>{
                    if(w>d.limits.maxTextureDimension2D||h>d.limits.maxTextureDimension2D)
                        throw new Error("Surface texture exceeds GPU limits.");
                    const format=i===0||i===3||(i===2&&!pack.environment)?"rgba8unorm-srgb":"rgba8unorm";
                    const levels=i===4?1:1+Math.floor(Math.log2(Math.max(w,h)));
                    temp[slot]=this.image(slot,w,h,Math.max(1,files.length),format,levels);
// @if canopy
                    if(i===2&&pack.environment)plants=plantFilters(pack.layers,w,h);
// @end
                };
                if(!files.length)await this.checked(()=>allocate(1,1));
// @if jobs
                await stage.upload(files,(source,layer,y,rows)=>this.checked(()=>{
                    if(!width)allocate(width=source.width,height=source.height);
                    if(source.width!==width||source.height!==height)
                        throw new Error("Mismatched texture sizes within an array.");
                    d.queue.copyExternalImageToTexture({source,origin:[0,y]},{texture:temp[slot].tex,
                        origin:[0,y,layer],premultipliedAlpha:false},[width,rows]);
                    if(y+rows===height)this.mips(temp[slot].tex,layer,1,i===1,plants);
                }));
// @else
                for(let start=0;start<files.length;start+=4){
                    const results=await Promise.allSettled(files.slice(start,start+4).map(async file=>{
                        const bytes=await read(file);
                        return createImageBitmap(new Blob([bytes],{type:"image/webp"}),
                            {premultiplyAlpha:"none",colorSpaceConversion:"none"});
                    }));
                    try {
                        owner.assertActive();
                        await this.checked(()=>{
                            for(const [j,result] of results.entries()){
                                if(result.status==="rejected")throw result.reason;
                                const source=result.value;
                                if(!width)allocate(width=source.width,height=source.height);
                                if(source.width!==width||source.height!==height)
                                    throw new Error("Mismatched texture sizes within an array.");
                                d.queue.copyExternalImageToTexture({source},{texture:temp[slot].tex,
                                    origin:[0,0,start+j],premultipliedAlpha:false},[width,height]);
                            }
                            this.mips(temp[slot].tex,start,results.length,i===1,plants);
                        });
                    } finally {
                        for(const result of results)if(result.status==="fulfilled")result.value.close();
                    }
                    loaded+=results.length;
                    progress?.(loaded,total);
                }
// @end
            }
            await d.queue.onSubmittedWorkDone();
            owner.assertActive();
            if(h.error)throw h.error;
// @if landscapes
            d.queue.writeBuffer(this.land,0,land);
// @if render_graph
            h.renderGraph.upload("landscape",land.byteLength);
// @end
// @end
            temp.forEach((value,i)=>{
                h.textures[i]?.tex.destroy();
                h.textures[i]=value;
// @if render_graph
                const t=value.tex;
                h.renderGraph.upload(i,t.width*t.height*t.depthOrArrayLayers*(i===38?16:4));
// @end
            });
            temp.length=0;
            h.bindings=Object.create(null);
        } finally {for(const item of temp)item?.tex.destroy();}
    }
    dispose(){
// @if landscapes
        this.land?.destroy();
// @end
        this.filters=null;
    }
}
