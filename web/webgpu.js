// WebGPU implementation of the same handle-based ABI used by src/gpu.rs.
// The engine generates and culls every draw list. This host translates the
// selected passes into a single command buffer and one submission per frame.
class WebGpuDevice {
    static async create(canvas,cancelled,allowSoftware=false){
        const api=globalThis.navigator?.gpu;
        if(!api)throw new Error("WebGPU is not available in this browser context.");
        let adapter=await api.requestAdapter({powerPreference:"high-performance"});
        if(!adapter)throw new Error("No suitable WebGPU adapter.");
        if(cancelled())throw new Error("WebGPU startup cancelled.");
        if(!allowSoftware&&(adapter.info?.isFallbackAdapter??adapter.isFallbackAdapter))
            throw new Error("No hardware WebGPU adapter.");
// @if optional_gpu_features
        const requiredFeatures=[];
// @if profiling
        if(adapter.features.has("timestamp-query"))requiredFeatures.push("timestamp-query");
// @end
// @if material_tiles
        if(adapter.features.has("texture-compression-bc"))requiredFeatures.push("texture-compression-bc");
// @end
        let gpu;
        try{
            gpu=await adapter.requestDevice({label:"Schwartz",requiredFeatures});
        }catch(error){
            // Some browsers advertise features but deny them
            // during device creation. A consumed adapter cannot be requested twice.
            if(!requiredFeatures.length||cancelled())throw error;
            adapter=await api.requestAdapter({powerPreference:"high-performance"});
            if(!adapter||cancelled()||(!allowSoftware&&(adapter.info?.isFallbackAdapter??adapter.isFallbackAdapter)))
                throw error;
            gpu=await adapter.requestDevice({label:"Schwartz"});
        }
// @else
        const gpu=await adapter.requestDevice({label:"Schwartz"});
// @end
        const d=new WebGpuDevice(canvas,gpu,adapter.info,api.getPreferredCanvasFormat());
        try {
            // Do not lock the real canvas to WebGPU while there is still a
            // chance of falling back because shader or pipeline creation failed.
            await d.prepare();
            if(cancelled())throw new Error("WebGPU startup cancelled.");
            if(d.error)throw d.error;
            d.context=canvas.getContext("webgpu");
            if(!d.context)throw new Error("The canvas does not support WebGPU.");
            d.context.configure({device:gpu,format:d.format,alphaMode:"opaque",
                usage:GPUTextureUsage.RENDER_ATTACHMENT|GPUTextureUsage.COPY_SRC});
            return d;
        }catch(error){d.dispose();throw error;}
    }

    constructor(canvas,gpu,info,format){
        this.canvas=canvas;
        this.gpu=gpu;
        this.format=format;
        this.name=["WebGPU",info?.vendor,info?.architecture,info?.description].filter(Boolean).join(" ");
        this.hdr=true;
        this.gpuMs=null;
        this.timer=null;
        this.queries=[];
        this.meshes=[];
        this.programs=[];
        this.targets=[];
        this.textures=[];
        this.library=new PipelineLibrary(gpu);
        this.pipelines=Object.create(null);
        this.bindings=Object.create(null);
        this.error=null;
        this.disposed=false;
        this.frames=0;
// @if render_graph
        this.renderGraph=new RenderGraph(this);
// @end
// @if hierarchical_reflections
        this.reflectionDepth=new ReflectionDepth(this);
// @end
// @if shadow_feedback
        this.shadowFeedback=new ShadowFeedback(this);
// @end
// @if surfaces
        this.surfaces=new GpuSurfaces(this);
// @end
        this.imports={};
// @if tiled_lights
        this.lightGrid=new TiledLights(this);
        this.imports.light_grid=this.lightGrid.upload.bind(this.lightGrid);
// @end
// @if transport_links
        this.imports.transport_links=bytes=>{
            this.transportLinks?.destroy();
            this.transportLinks=null;
            this.bindings=Object.create(null);
            if(!bytes){
                for(const key of ["recordLinks","replayDirect","replayIndirect"])delete this.pipelines[key];
                return 1;
            }
            if(bytes>gpu.limits.maxStorageBufferBindingSize||bytes>gpu.limits.maxBufferSize)return 0;
            // Keep storage and the specialized pipelines lazy. Compiling a
            // links-capable SDK does not allocate them in an ordinary game.
            for(const descriptor of this.linkDescriptors()){
                this.pipelines[descriptor.label]??=this.library.request(descriptor,true);
            }
            this.transportLinks=gpu.createBuffer({label:"diffuse links",size:bytes,usage:GPUBufferUsage.STORAGE});
            return 1;
        };
// @end
// @if card_occluders
        this.imports.card_boxes=(ptr,size)=>{
            this.cardBoxes=this.write(this.cardBoxes,GPUBufferUsage.UNIFORM,ptr,size,"card occluders");
// @if render_graph
            this.renderGraph.upload("card occluders",size);
// @end
        };
// @end
// @if card_guides
        this.imports.card_guides=(ptr,size)=>{
            this.cardGuides=this.write(this.cardGuides,GPUBufferUsage.UNIFORM,ptr,size,"emitter guides");
// @if render_graph
            this.renderGraph.upload("emitter guides",size);
// @end
        };
// @end
        for(const name of ["program","mesh","release","target","submit","pass","draws","finish"])
            this.imports[name]=this[name].bind(this);
// @if texture_stream
        this.imports.tile_field=this.tile_field.bind(this);
// @if material_tiles
        this.imports.tile_bc3=()=>Number(this.gpu.features.has("texture-compression-bc"));
        this.imports.tile_field_bc3=(w,h,l)=>this.tile_field(w,h,l,"bc3-rgba-unorm");
// @end
        this.imports.tile_upload=this.tile_upload.bind(this);
// @end
// @if rgba_upload
        this.imports.upload_rgba8=this.upload_rgba8.bind(this);
// @end
// @if texture_limit
        this.imports.max_texture_size=()=>gpu.limits.maxTextureDimension2D;
// @end
// @if gpu_geometry
        this.geometryJobs=new GpuGeometryJobs(this);
        this.imports.geometry_jobs=this.geometryJobs.stage.bind(this.geometryJobs);
// @if geometry_residency
        this.imports.geometry_residency=(ptr,first,count)=>this.geometryJobs.reuse(ptr,first,count);
// @end
// @end
// @if geometry_feedback
        this.imports.geometry_feedback=(ptr,count)=>this.geometryJobs.feedback.request(ptr,count);
// @end
// @if geometry_traversal
        this.imports.geometry_traversal=(ptr,count,out,rows,revision)=>this.geometryJobs.traversal.request(ptr,count,out,rows,revision);
// @end
// @if visibility_buffer
        this.visibility=new VisibilityBuffer(this);
// @end
        gpu.onuncapturederror=event=>{
            if(!this.disposed&&!this.error)this.error=new Error("WebGPU: "+event.error.message);
        };
        gpu.lost.then(info=>{
            if(!this.disposed&&!this.error)this.error=new Error("WebGPU device lost. Reload this game. "+info.message);
        });
    }

// @if transport_links
    linkDescriptors(){
        const module=this.linkSource;
        return ["recordLinks","replayDirect","replayIndirect"].map(key=>({
            label:key,layout:"auto",vertex:{module,entryPoint:"fullScreen"},
            fragment:{module,entryPoint:key,targets:[{format:"rgba8unorm"}]}}));
    }
    warmTransportLinks(){
        return this.warmingLinks??=Promise.all(this.linkDescriptors().map(desc=>this.library.request(desc)))
            .finally(()=>{this.warmingLinks=null;});
    }
// @end
    async shader(name){
// @if profiling
        const start=performance.now();
// @end
        const code=(name==="mipmap"?"":WGSL.frame)+"\n"+WGSL[name];
        const module=this.gpu.createShaderModule({label:name,code});
        if(module.getCompilationInfo){
            const messages=(await module.getCompilationInfo()).messages.filter(m=>m.type==="error");
            if(messages.length)throw new Error(name+" WGSL\n"+messages.map(m=>m.lineNum+":"+m.linePos+" "+m.message).join("\n"));
        }
// @if profiling
        this.library.shaders.push({name,ms:performance.now()-start,validated:!!module.getCompilationInfo});
// @end
        return module;
    }
    async prepare(){
        const d=this.gpu;
        const linear={minFilter:"linear",magFilter:"linear",mipmapFilter:"linear"};
        this.linear=d.createSampler(linear);
// @if textures
        this.material=d.createSampler({...linear,addressModeU:"repeat",addressModeV:"repeat",maxAnisotropy:4});
// @end
// @if skies
        this.sky=d.createSampler({...linear,addressModeU:"repeat"});
// @end
// @if shadows
        this.compare=d.createSampler({minFilter:"linear",magFilter:"linear",compare:"less-equal"});
// @end
        const src=Object.create(null);
        await Promise.all(Object.keys(WGSL).filter(key=>key!=="frame").map(async key=>{
            src[key]=await this.shader(key);
        }));
        const attributes=(first,formats)=>{
            let offset=0;
            return formats.map((size,i)=>{
                const attr={shaderLocation:first+i,format:"float32x"+size,offset};
                offset+=size*4;
                return attr;
            });
        };
        const buffers=[
            {arrayStride:48,stepMode:"vertex",attributes:attributes(0,[3,3,2,4])},
            {arrayStride:80,stepMode:"instance",attributes:attributes(4,[4,4,4,4,4])}
        ];
        const work=[];
        const pipeline=(key,descriptor)=>{
            work.push(this.library.request({label:key,layout:"auto",...descriptor})
                .then(value=>{this.pipelines[key]=value;}));
        };
        const geometry=(entryPoint,depthOnly)=>{
            const module=src.geometry;
            const descriptor={vertex:{module,entryPoint,buffers},
                depthStencil:{format:"depth24plus",depthWriteEnabled:true,depthCompare:"less"}};
// @if surfaces
            descriptor.fragment=depthOnly?{module,entryPoint:"surfaceShadow",targets:[]}:
                {module,entryPoint:"material",targets:Array.from({length:4},()=>({format:"rgba8unorm"}))};
// @else
// @if flora
            if(depthOnly)descriptor.fragment={module,entryPoint:"surfaceShadow",targets:[]};
// @end
            if(!depthOnly)descriptor.fragment={module,entryPoint:"material",
// @if material_layers
                targets:Array.from({length:4},()=>({format:"rgba8unorm"}))};
// @else
                targets:Array.from({length:3},()=>({format:"rgba8unorm"}))};
// @end
// @end
// @if water
            if(entryPoint==="mirrorMesh")descriptor.fragment.entryPoint="mirrorMaterial";
// @end
            pipeline(entryPoint,descriptor);
        };
// @if surfaces
        work.push(this.surfaces.prepare(src));
// @end
// @if transmission
        pipeline("glass",{
            vertex:{module:src.lighting,entryPoint:"glassVertex",buffers},
            fragment:{module:src.lighting,entryPoint:"glass",targets:[{format:"rgba16float"}]},
            depthStencil:{format:"depth24plus",depthWriteEnabled:true,depthCompare:"less"}
        });
// @end
        geometry("mesh",false);
// @if probes
        const facePipeline=(name,vs,fs,clear)=>pipeline(name,{
            vertex:{module:src.geometry,entryPoint:vs,buffers:clear?[]:buffers},
            fragment:{module:src.geometry,entryPoint:fs,targets:[{format:"rgba8unorm"}]},
            depthStencil:{format:"depth24plus",depthWriteEnabled:true,depthCompare:clear?"always":"less"}
        });
        facePipeline("probeFace","probeVertex","probeColor",false);
        facePipeline("clearFace","clearFace","emptyFace",true);
        // Bind a fixed face number per pass. The six records are immutable.
        this.probeStride=Math.max(16,d.limits.minUniformBufferOffsetAlignment);
        this.probeIndices=d.createBuffer({label:"capture directions",size:6*this.probeStride,
            usage:GPUBufferUsage.UNIFORM,mappedAtCreation:true});
        const faces=new Uint32Array(this.probeIndices.getMappedRange());
        for(let i=0;i<6;i++)faces[i*this.probeStride/4]=i;
        this.probeIndices.unmap();
// @end
// @if water
        geometry("mirrorMesh",false);
// @end
// @if terrain
        geometry("ground",false);
// @end
// @if shadows
        geometry("nearDepth",true);
        geometry("farDepth",true);
// @if rect_lights
        geometry("panelDepth",true);
        pipeline("clearPanel",{vertex:{module:src.geometry,entryPoint:"clearPanel"},
            depthStencil:{format:"depth24plus",depthWriteEnabled:true,depthCompare:"always"}});
        // Queue writes for one submission must occupy independent records.
        this.panelStride=Math.max(16,d.limits.minUniformBufferOffsetAlignment);
        this.panelBuffer=d.createBuffer({label:"rectangular shadow tiles",size:16*this.panelStride,
            usage:GPUBufferUsage.UNIFORM|GPUBufferUsage.COPY_DST});
        this.panelParams=new Float32Array(4);
// @end
// @if shadow_pages
        geometry("pageDepth",true);
        pipeline("clearPage",{vertex:{module:src.lighting,entryPoint:"clearPage"},
            depthStencil:{format:"depth24plus",depthWriteEnabled:true,depthCompare:"always"}});
        // Each physical page is drawn at most once per submission. Queue
        // writes must use distinct, aligned offsets until the frame is sent.
        this.pageStride=Math.max(16,d.limits.minUniformBufferOffsetAlignment);
        this.pageBuffer=d.createBuffer({label:"shadow pages",size:64*this.pageStride,
            usage:GPUBufferUsage.UNIFORM|GPUBufferUsage.COPY_DST});
        this.pagePosition=new Float32Array(4);
// @end
// @end
        const screen=(module,entryPoint,format="rgba16float")=>pipeline(entryPoint,{
            vertex:{module,entryPoint:"fullScreen"},
            fragment:{module,entryPoint,targets:[{format}]}
        });
        screen(src.lighting,"lighting");
// @if horizon_ao
        screen(src.lighting,"horizonAO","rgba8unorm");
// @end
// @if shadow_feedback
        work.push(this.library.request({label:"shadow receivers",layout:"auto",
            compute:{module:src.lighting,entryPoint:"shadowReceivers"}})
            .then(pipeline=>{this.pipelines.shadowReceivers=pipeline;}));
// @end
// @if particles
        pipeline("particles",{
            vertex:{module:src.lighting,entryPoint:"particleVertex"},
            fragment:{module:src.lighting,entryPoint:"particles",targets:[{format:"rgba16float",blend:{
                color:{srcFactor:"one",dstFactor:"one"},alpha:{srcFactor:"zero",dstFactor:"one"}
            }}]}
        });
// @end
// @if volumetrics
        screen(src.lighting,"scatter");
// @end
// @if water
        screen(src.lighting,"mirrorLighting");
// @end
// @if surface_cache
        screen(src.lighting,"cardLight","rgba8unorm");
// @if radiosity
        screen(src.lighting,"cardBounce","rgba8unorm");
// @if transport_links
        this.linkSource=src.lighting;
// @end
// @end
        for(const name of ["screenProbe","probeFilter","cardView"])screen(src.lighting,name);
// @if reflections
        screen(src.lighting,"worldGloss");
// @end
// @end
// @if screen_effects
        src.compose=src.lighting;
// @end
// @if indirect
        screen(src.lighting,"indirect");
// @end
        screen(src.compose,"resolve");
// @if hierarchical_reflections
        work.push(this.reflectionDepth.prepare(src.reflection_depth));
// @end
// @if taa
        screen(src.temporal,"temporal");
// @end
// @if bloom
        for(const name of ["brightPass","blurX","blurY"])screen(src.compose,name);
// @end
// @if array
        screen(src.mipmap,"downsample","rgba8unorm");
// @end
// @if exposure
        screen(src.meter,"meter");
        work.push(this.library.request({label:"adapt",layout:"auto",
            compute:{module:src.meter,entryPoint:"adapt"}})
            .then(pipeline=>{this.pipelines.adapt=pipeline;}));
// @end
        screen(src.present,"present",this.format);
// @if gpu_geometry
        // Same position code and depth precision as the opaque material pass.
        pipeline("earlyGeometry",{vertex:{module:src.geometry,entryPoint:"mesh",buffers},
// @if cutout
            fragment:{module:src.geometry,entryPoint:"surfaceEarly",targets:[]},
// @end
            depthStencil:{format:"depth24plus",depthWriteEnabled:true,depthCompare:"less"}});
        work.push(this.geometryJobs.prepare(src["geometry-jobs"]));
// @end
// @if visibility_buffer
        work.push(this.visibility.prepare(src.geometry,pipeline));
// @end
        await Promise.all(work);
    }

    program(id){
        const name=({2:"nearDepth",3:"lighting",4:"indirect",6:"resolve",7:"temporal",8:"brightPass",9:"present",10:"ground",11:"mesh",
// @if horizon_ao
            24:"horizonAO",
// @end
// @if flora
            12:"mesh",
// @end
// @if volumetrics
            5:"scatter",
// @end
// @if water
            1:"mirrorMesh",
// @end
// @if probes
            14:"probeFace",
// @end
// @if particles
            13:"particles",
// @end
// @if transmission
            15:"glass",
// @end
// @if exposure
            16:"meter",17:"adapt",
// @end
// @if surface_cache
            18:"cardLight",19:"screenProbe",20:"probeFilter",22:"cardView",
// @if radiosity
            23:"cardBounce",
// @end
// @if reflections
            21:"worldGloss",
// @end
// @end
        })[id];
        const pipeline=this.pipelines[name];
        if(!pipeline)throw new Error("Missing WebGPU program "+id);
        this.programs[id]=pipeline;
    }
    linkPrograms(){} // All WGSL is compiled before acquiring the canvas.
    bytes(ptr,n){return new Uint8Array(this.memory.buffer,ptr,n);}
    write(old,usage,ptr,n,label){
        if(!old||old.size<n){
            old?.destroy();
            old=this.gpu.createBuffer({label,size:Math.max(n,4),usage:usage|GPUBufferUsage.COPY_DST});
        }
        if(n)this.gpu.queue.writeBuffer(old,0,this.bytes(ptr,n));
        return old;
    }
    mesh(id,vertices,bytes,indices,count){
        const m=this.meshes[id]??={};
// @if render_graph
        this.renderGraph.upload("meshes",bytes+count*4);
// @end
// @if gpu_geometry
        // Pinned roots use the normal custom mesh slots 1 + 3*(100..355).
        // Other streamed slots start at virtual_geometry::BASE. Catalog
        // bounds don't include the exceptional wind vertex displacement.
        const page=id>=2048||(id>=301&&id<=1066&&(id-301)%3===0)
// @if instancing
            // Detail sets pin their base in slot(custom,2).
            ||(id>=303&&id<=1068&&(id-303)%3===0)
// @end
            ;
        if(page){
// @if geometry_residency
            this.geometryJobs.retained=null;
// @end
            const data=new Float32Array(this.memory.buffer,vertices,bytes/4);
            m.deformed=false;
            for(let i=11;i<data.length;i+=12){
                if(data[i]===-4){m.deformed=true;break;}
// @if flora
                if(data[i]<=-2){m.deformed=true;break;}
// @end
// @if landscapes
                // Wind weights and cable widths can move a vertex beyond
                // the static cluster bound. Keep it out of depth rejection.
                if(data[i]>=32&&(data[i-2]>0||data[i-3]>0)){m.deformed=true;break;}
// @end
            }
// @if visibility_buffer
            m.vertexBytes=bytes;
            m.indexBytes=count*4;
            m.revision=++this.visibility.revision;
// @end
        }
// @end
// @if visibility_buffer
        const copy=page?GPUBufferUsage.COPY_SRC:0;
        m.vertices=this.write(m.vertices,GPUBufferUsage.VERTEX|copy,vertices,bytes,"vertices "+id);
        if(indices||count)m.indices=this.write(m.indices,GPUBufferUsage.INDEX|copy,indices,count*4,"indices "+id);
// @else
        m.vertices=this.write(m.vertices,GPUBufferUsage.VERTEX,vertices,bytes,"vertices "+id);
        if(indices||count)m.indices=this.write(m.indices,GPUBufferUsage.INDEX,indices,count*4,"indices "+id);
// @end
    }
    release(id){
        const m=this.meshes[id];
// @if geometry_residency
        if(m?.deformed!==undefined)this.geometryJobs.retained=null;
// @end
        if(m){m.vertices.destroy();m.indices?.destroy();this.meshes[id]=null;}
    }

// @if webp
    loadTextures(pack){return WebDevice.prototype.loadTextures.call(this,pack);}
// @end
// @if array
    array(slot,width,height,layers){
        const d=this.gpu;
        const mips=Math.floor(Math.log2(Math.max(width,height)))+1;
        const tex=d.createTexture({label:"surface "+slot,size:[width,height,layers.length],
            format:"rgba8unorm",mipLevelCount:mips,
            usage:GPUTextureUsage.TEXTURE_BINDING|GPUTextureUsage.COPY_DST|GPUTextureUsage.RENDER_ATTACHMENT});
        const pipe=this.pipelines.downsample;
        const layout=pipe.getBindGroupLayout(0);
        const encoder=d.createCommandEncoder();
        for(const [z,image] of layers.entries()){
// @if flora
            // Procedural branch and leaf masks are RGBA bytes in Wasm.
            if(ArrayBuffer.isView(image)){
                d.queue.writeTexture({texture:tex,origin:[0,0,z]},image,{bytesPerRow:width*4},[width,height]);
            }else
// @end
            d.queue.copyExternalImageToTexture({source:image},{texture:tex,origin:[0,0,z]},[width,height]);
            const view=level=>tex.createView({dimension:"2d",baseMipLevel:level,mipLevelCount:1,
                baseArrayLayer:z,arrayLayerCount:1});
            let input=view(0);
            for(let level=1;level<mips;level++){
                const output=view(level);
                const pass=encoder.beginRenderPass({colorAttachments:[{view:output,loadOp:"clear",storeOp:"store",clearValue:[0,0,0,0]}]});
                const binding=d.createBindGroup({layout,entries:[{binding:0,resource:input},{binding:1,resource:this.linear}]});
                pass.setPipeline(pipe);
                pass.setBindGroup(0,binding);
                pass.draw(3);
                pass.end();
                input=output;
            }
        }
        d.queue.submit([encoder.finish()]);
        this.textures[slot]?.tex.destroy();
        this.textures[slot]={tex,view:tex.createView({dimension:"2d-array"})};
// @if render_graph
        this.renderGraph.upload(slot,width*height*layers.length*4);
// @end
        this.bindings=Object.create(null);
    }
// @end
// @if texture_stream
    tile_field(width,height,layers,format="rgba8unorm"){
        this.textures[29]?.tex.destroy();
        const tex=this.gpu.createTexture({label:"texture tiles",size:[width,height,layers],format,
            usage:GPUTextureUsage.COPY_DST|GPUTextureUsage.TEXTURE_BINDING});
        this.textures[29]={tex,view:tex.createView({dimension:"2d-array"})};
        this.bindings=Object.create(null);
    }
    tile_upload(x,y,layer,data){
        const edge=132;
        let length=edge*edge*4;
// @if material_tiles
        // BC3 takes 16 bytes per 4×4 block. Both formats use 528 bytes per row.
        if(this.textures[29].tex.format==="bc3-rgba-unorm")length/=4;
// @end
// @if render_graph
        this.renderGraph.upload(29,length);
// @end
        this.gpu.queue.writeTexture({texture:this.textures[29].tex,origin:[x,y,layer]},
            this.bytes(data,length),{bytesPerRow:edge*4},[edge,edge,1]);
    }
// @end
// @if rgba_upload
    upload_rgba8(slot,width,height,data){
// @if render_graph
        if(data)this.renderGraph.upload(slot,width*height*4);
// @end
        let t=this.textures[slot];
        if(!t||t.tex.width!==width||t.tex.height!==height){
            t?.tex.destroy();
            const tex=this.gpu.createTexture({label:"atlas "+slot,size:[width,height],format:"rgba8unorm",
                usage:GPUTextureUsage.COPY_DST|GPUTextureUsage.TEXTURE_BINDING});
            t=this.textures[slot]={tex,view:tex.createView()};
            this.bindings=Object.create(null);
        }
        if(data)this.gpu.queue.writeTexture({texture:t.tex},this.bytes(data,width*height*4),
            {bytesPerRow:width*4},[width,height]);
    }
// @end
    target(id,width,height,format){
        const old=this.targets[id];
        if(old&&old.width===width&&old.height===height&&old.format===format)return;
        const limit=this.gpu.limits.maxTextureDimension2D;
        if(width>limit||height>limit)throw Object.assign(
            new Error("Render target "+id+" exceeds the WebGPU texture limit of "+limit+"."),{code:"limit"});
// @if render_graph
        if(this.renderGraph.target(id,width,height,format))return;
// @end
        const pending=[];
        const t={width,height,format,colors:[],slots:[]};
        const storage=(slot,fmt)=>{
            const tex=this.gpu.createTexture({label:"target "+slot,size:[width,height],format:fmt,
                usage:GPUTextureUsage.RENDER_ATTACHMENT|GPUTextureUsage.TEXTURE_BINDING|
// @if water
                    (slot===21?GPUTextureUsage.COPY_SRC:0)|
// @end
// @if visibility_buffer
                    (slot===6||slot===7?GPUTextureUsage.COPY_SRC:0)|
// @end
// @if probes
                    (slot===31?GPUTextureUsage.COPY_SRC:0)|
// @end
// @if layer_target
                    (slot===39||slot===40?GPUTextureUsage.COPY_SRC:0)|
// @end
// @if exposure
                    (slot===46?GPUTextureUsage.COPY_SRC:0)|
                    (slot===47||slot===48?GPUTextureUsage.COPY_SRC|GPUTextureUsage.STORAGE_BINDING:0)|
// @end
// @if surface_cache
                    (slot>=54&&slot<=58?GPUTextureUsage.COPY_SRC:0)|
// @if radiosity
                    (slot===59||slot===60?GPUTextureUsage.COPY_SRC:0)|
// @end
// @end
// @if transmission
                    (slot===45?GPUTextureUsage.COPY_DST|GPUTextureUsage.COPY_SRC:0)|
// @if render_graph
                    (slot===17||slot===18?GPUTextureUsage.COPY_DST:0)|
// @end
// @end
// @if horizon_ao
                    (slot===62?GPUTextureUsage.COPY_SRC:0)|
// @end
                    ([8,10,11,17,18,19].includes(slot)?GPUTextureUsage.COPY_SRC:0)});
            const record={tex};
            pending.push(record);
            record.view=tex.createView();
            t.slots.push(slot);
            return record.view;
        };
        try {
            if(format===3){
                // Primary and mirrored attachments live in separate contiguous runs.
                for(let i=0;i<3;i++)t.colors.push(storage(id+i,"rgba8unorm"));
// @if layer_target
                t.colors.push(storage(id===6?39:40,"rgba8unorm"));
// @end
                t.depth=storage(id+3,"depth24plus");
            }else if(format===2)t.depth=storage(id,"depth24plus");
// @if probes
            else if(format===5){
                t.colors.push(storage(id,"rgba8unorm"));
                t.depth=storage(id+1,"depth24plus");
            }
// @end
// @if rect_lights
            else if(format===6)t.depth=storage(id,"depth24plus");
// @end
// @if color_byte
            else if(format===4)t.colors.push(storage(id,"rgba8unorm"));
// @end
            else t.colors.push(storage(id,"rgba16float"));
        }catch(error){
            for(const item of pending)item.tex.destroy();
            throw error;
        }
// @if transmission
        old?.glassDepth?.destroy();
// @end
        if(old)for(const slot of old.slots)this.textures[slot].tex.destroy();
        this.targets[id]=t;
        t.slots.forEach((slot,i)=>this.textures[slot]=pending[i]);
        this.bindings=Object.create(null);
    }

    submit(uniforms,bytes,data,instanceBytes){
        if(this.error)throw this.error;
// @if radiance
        if(!this.textures[26])this.upload_rgba8(26,1,1,0);
// @end
// @if reflection_maps
        if(!this.textures[44])this.upload_rgba8(44,1,1,0);
// @end
// @if texture_stream
        if(!this.textures[28])this.upload_rgba8(28,1,1,0);
        if(!this.textures[29])this.tile_field(1,1,1);
// @end
        const prev=this.globals;
        this.globals=this.write(prev,GPUBufferUsage.UNIFORM,uniforms,bytes,"frame");
        if(prev!==this.globals)this.bindings=Object.create(null);
// @if gpu_geometry
        this.instances=this.write(this.instances,GPUBufferUsage.VERTEX|GPUBufferUsage.STORAGE,data,instanceBytes,"instances");
// @else
        this.instances=this.write(this.instances,GPUBufferUsage.VERTEX,data,instanceBytes,"instances");
// @end
        this.encoder=this.gpu.createCommandEncoder({label:"frame "+this.frames});
// @if render_graph
        this.renderGraph.begin(uniforms,bytes,instanceBytes);
// @end
        this.calls=0;
        this.triangles=0;
// @if gpu_geometry
        this.geometryJobs.encode();
// @if render_graph
        this.renderGraph.prefix?.select(this.geometryJobs.current);
// @end
// @end
// @if visibility_buffer
        this.visibility.reset();
// @end
    }
    group(key,offset=0,input=0){
        const index=(offset?key+":"+offset:key)+(input?"_"+input:"");
        let binding=this.bindings[index];
        if(binding)return binding;
        const entries=[];
        const bind=(index,resource)=>entries.push({binding:index,resource});
        const view=slot=>this.textures[slot].view;
        const frame=()=>bind(0,{buffer:this.globals});
        const image=slot=>{bind(1,view(slot));bind(2,this.linear);};
        const source=slot=>{bind(13,view(slot));bind(14,this.linear);};
        switch(key){
// @if horizon_ao
            case "horizonAO":frame();bind(2,view(7));bind(4,view(9));break;
// @end
// @if volumetrics
            case "scatter":
                frame();bind(4,view(9));
// @if shadows
                bind(5,view(4));bind(6,view(5));bind(7,view(20));bind(8,this.compare);
// @end
                break;
// @end
// @if water
            case "mirrorLighting":
// @end
            case "lighting":
                frame();
// @if tiled_lights
                bind(120,{buffer:this.lightGrid.current});
// @end
// @if horizon_ao
                bind(62,view(62));
// @end
// @if rect_lights
                bind(72,view(43));
// @end
// @if reflection_maps
                bind(70,view(44));bind(14,this.linear);
// @end
// @if probes
                bind(79,view(31));bind(80,this.linear);
// @end
                for(let i=0;i<4;i++)bind(1+i,view((key==="lighting"?6:22)+i));
// @if shadows
                bind(5,view(4));bind(6,view(5));bind(7,view(20));bind(8,this.compare);
// @end
// @if skies
                bind(9,view(2));bind(10,this.sky);
// @end
// @if radiance
                bind(11,view(26));
// @end
// @if shadow_pages
                bind(12,view(27));
// @end
                break;
// @if surface_cache
            case "cardLight":
                frame();
                for(let i=49;i<=53;i++)bind(i,view(i));
// @if triangle_trace
                bind(121,{buffer:this.rayMesh.current.buffer});
// @end
// @if card_occluders
                bind(101,{buffer:this.cardBoxes});
// @end
                break;
// @if radiosity
// @if transport_links
            case "replayDirect":case "replayIndirect":
                frame();bind(54,view(54));bind(59,view(input));
                bind(114,{buffer:this.transportLinks});
                break;
            case "recordLinks":
                bind(113,{buffer:this.transportLinks});
                // Recording and tracing share the complete visibility shader.
// @end
            case "cardBounce":
                frame();
                for(let i=49;i<=52;i++)bind(i,view(i));
                bind(54,view(54));bind(59,view(input));
// @if triangle_trace
                bind(121,{buffer:this.rayMesh.current.buffer});
// @end
// @if card_guides
                bind(108,{buffer:this.cardGuides});
// @end
// @if card_occluders
                bind(101,{buffer:this.cardBoxes});
// @end
                break;
// @end
            case "screenProbe":case "cardView":
// @if reflections
            case "worldGloss":
// @end
                frame();bind(4,view(9));
                for(let i=49;i<=52;i++)bind(i,view(i));
                bind(54,view(54));
// @if radiosity
                if(key!=="cardView")bind(59,view(input));
// @end
// @if triangle_trace
                if(key!=="cardView")bind(121,{buffer:this.rayMesh.current.buffer});
// @end
                if(key!=="cardView")bind(2,view(7));
// @if card_occluders
                if(key!=="cardView")bind(101,{buffer:this.cardBoxes});
// @end
                if(key==="screenProbe")source(11);
// @if card_guides
                if(key==="screenProbe")bind(108,{buffer:this.cardGuides});
// @end
                if(key==="cardView"){
                    bind(14,this.linear);bind(30,view(input));
// @if reflections
                    bind(58,view(58));
// @end
                }
                break;
            case "probeFilter":
                frame();bind(2,view(7));bind(4,view(9));
                bind(30,view(input));bind(55,view(55));break;
// @end
// @if indirect
            case "indirect":
                frame();bind(2,view(7));bind(4,view(9));source(11);
// @if surface_cache
                bind(30,view(input));
// @end
                break;
// @end
// @if particles
            case "particles":
                frame();bind(4,view(9));
// @if weather
// @if tiled_lights
                bind(120,{buffer:this.lightGrid.current});
// @end
// @end
                break;
// @end
// @if transmission
            case "glass":
                frame();bind(4,view(9));bind(74,view(45));
// @if tiled_lights
                bind(120,{buffer:this.lightGrid.current});
// @end
// @if shadows
                bind(5,view(4));bind(6,view(5));bind(7,view(20));bind(8,this.compare);
// @end
// @if shadow_pages
                bind(12,view(27));
// @end
// @if skies
                bind(9,view(2));bind(10,this.sky);
// @end
// @if landscapes
                this.surfaces.bindSky(bind,i=>bind(i,view(i)));
// @end
// @if reflection_maps
                bind(70,view(44));bind(14,this.linear);
// @end
// @if probes
                bind(79,view(31));bind(80,this.linear);
// @end
                break;
// @end
            case "resolve":
                frame();bind(13,view(11));
// @if horizon_ao
                bind(62,view(62));
// @end
// @if hierarchical_reflections
                this.reflectionDepth.bind(bind);
// @end
// @if resolve_filter
                bind(14,this.linear);
// @end
// @if reflection_maps
                bind(70,view(44));
// @end
// @if screen_effects
                bind(4,view(9));
// @if water
                bind(21,view(21));
// @end
// @if screen_materials
                bind(1,view(6));bind(2,view(7));
// @if contact_shadows
                bind(3,view(8));
// @end
// @end
// @if indirect
                bind(15,view(10));
// @end
// @if volumetrics
                bind(16,view(13));
// @end
// @if resolve_sky
                bind(9,view(2));bind(10,this.sky);
// @end
// @if reflections
// @if probes
                bind(79,view(31));bind(80,this.linear);
// @end
// @if surface_cache
                bind(58,view(58));
// @end
// @if radiance
                bind(11,view(26));
// @end
// @end
// @end
                break;
// @if taa
            case "temporal":
                frame();image(19);bind(3,view(input));
// @if upscale
                bind(4,view(8));
// @end
                break;
// @end
// @if bloom
            case "brightPass":source(input);break;
            case "blurX":source(14);break;
            case "blurY":source(15);break;
// @end
// @if exposure
            case "meter":bind(1,view(input));break;
            case "adapt":
                frame();bind(1,view(input));bind(2,view(46));bind(3,view(95-input));break;
// @end
            case "present":
// @if cinematic
                bind(7,view(15));
// @end
// @if exposure
                bind(8,view(offset||46));
// @end
                frame();image(input);bind(3,view(8));bind(4,view(9));
// @if bloom
                bind(5,view(14));bind(6,view(16));
// @end
                break;
// @if visibility_buffer
            case "visibilityId":
                frame();
                this.visibility.bind(bind,false);
                break;
            case "visibilityMaterial":
                this.visibility.bind(bind,true);
                // Fall through and share all material bindings with direct draws.
// @end
// @if water
            case "mirrorMesh":
// @end
            case "mesh":case "ground":
                frame();
// @if textures
                bind(1,view(0));bind(2,view(1));bind(3,this.material);
// @end
// @if texture_stream
                bind(5,view(28));bind(6,view(29));bind(7,this.linear);
// @end
                break;
// @if shadow_pages
            case "pageDepth":frame();bind(4,{buffer:this.pageBuffer,offset,size:16});break;
// @if shadow_feedback
            case "shadowReceivers":
                frame();bind(2,view(7));bind(4,view(9));
// @if surfaces
                bind(39,view(39));
// @end
                bind(91,{buffer:this.shadowFeedback.storage});
                break;
// @end
// @end
// @if rect_lights
            case "panelDepth":frame();bind(73,{buffer:this.panelBuffer,offset,size:16});break;
// @end
// @if probes
            case "probeFace":frame();bind(81,{buffer:this.probeIndices,offset,size:4});break;
// @end
            default:frame();
        }
// @if surfaces
        this.surfaces.bind(key,bind,false);
// @else
// @if material_layers
        if(key==="lighting")bind(39,view(39));
// @if reflections
        if(key==="resolve")bind(39,view(39));
// @end
// @if water
        if(key==="mirrorLighting")bind(39,view(40));
// @end
// @end
// @end
// @if flora
        switch(key){
            case "mesh":case "ground":case "mirrorMesh":
            case "nearDepth":case "farDepth":case "pageDepth":case "panelDepth":
            case "earlyGeometry":case "visibilityId":case "visibilityMaterial":
                bind(67,view(3));bind(68,this.linear);break;
        }
// @end
        binding=this.gpu.createBindGroup({label:key,layout:this.pipelines[key].getBindGroupLayout(0),entries});
        this.bindings[index]=binding;
        return binding;
    }
    pass(id,out,flags,x,y,z,w){
// @if render_graph
        if(this.renderGraph.record(id,out,flags,x,y,z,w))return;
        if(!this.renderGraph.joined)this.open?.end();
// @else
        this.open?.end();
// @end
// @if hierarchical_reflections
        if(id===6)this.reflectionDepth.encode();
// @end
// @if shadow_feedback
        if(id===3&&out===11)this.shadowFeedback.encode();
// @end
// @if exposure
        if(id===17){
            // The camera histogram runs entirely within one workgroup.
            // There is no second queue submission or CPU readback.
            this.open=null;
            const pass=this.encoder.beginComputePass({label:"adapt exposure"});
            pass.setPipeline(this.pipelines.adapt);
            pass.setBindGroup(0,this.group("adapt",0,x));
            pass.dispatchWorkgroups(1);
            pass.end();
            this.calls++;
            return;
        }
// @end
// @if gpu_geometry
        // The solid list starts with virtual geometry. Wait for the list
        // before opening its render pass so cheap real draws can seed depth.
        this.deferSolid=id===11&&out===6&&flags===1&&!!this.geometryJobs.current&&(
// @if visibility_buffer
            this.visibility.enabled||
// @end
            this.geometryJobs.hierarchicalZ);
        if(this.deferSolid){this.open=null;return;}
        this.beginPass(id,out,flags,x,y,z,w);
    }
    beginPass(id,out,flags,x,y,z,w){
// @end
// @if render_graph
        if(!this.renderGraph.executing)this.renderGraph.prefix?.record(id,out,flags,x,y,z,w,this.renderGraph.joined);
// @end
        const t=this.targets[out];
        let key;
        switch(id){
            case 2:key=x<0.5?"nearDepth":"farDepth";break;
// @if water
            case 1:key="mirrorMesh";break;
            case 3:key=(flags&4)?"mirrorLighting":"lighting";break;
// @else
            case 3:key="lighting";break;
// @end
            case 4:key="indirect";break;
// @if horizon_ao
            case 24:key="horizonAO";break;
// @end
// @if volumetrics
            case 5:key="scatter";break;
// @end
            case 6:key="resolve";break;
            case 7:key="temporal";break;
            case 8:key=y===0?"brightPass":y===1?"blurX":"blurY";break;
            case 9:key="present";break;
            case 10:key="ground";break;
// @if flora
            case 12:key="mesh";break;
// @end
            case 11:key="mesh";break;
// @if probes
            case 14:key="probeFace";flags|=16;break;
// @end
// @if particles
            case 13:key="particles";flags|=16;break;
// @end
// @if transmission
            case 15:key="glass";break;
// @end
// @if exposure
            case 16:key="meter";break;
// @end
// @if surface_cache
            // Local relights discard unchanged texels in the persistent atlas.
            case 18:key="cardLight";flags|=16;break;
            case 19:key="screenProbe";break;
            case 20:key="probeFilter";break;
// @if reflections
            case 21:key="worldGloss";break;
// @end
            case 22:key="cardView";break;
// @if radiosity
// @if transport_links
            case 23:key=w<0?"recordLinks":w===0?"cardBounce":w===1?"replayDirect":"replayIndirect";break;
// @else
            case 23:key="cardBounce";break;
// @end
// @end
// @end
            default:throw new Error("Unknown WebGPU pass "+id);
        }
        let offset=0;
// @if exposure
        if(id===9)offset=y;
// @end
// @if probes
        if(id===14)offset=x*this.probeStride;
// @end
// @if rect_lights
        if(out===43){
            key="panelDepth";
            flags|=16;
            offset=y*this.panelStride;
            this.panelParams[0]=x;this.panelParams[1]=z;
            this.gpu.queue.writeBuffer(this.panelBuffer,offset,this.panelParams);
        }
// @end
// @if shadow_pages
        if(out===27){
            key="pageDepth";
            flags|=16;
            offset=(x-2)*this.pageStride;
            this.pagePosition[0]=y;this.pagePosition[1]=z;
            this.gpu.queue.writeBuffer(this.pageBuffer,offset,this.pagePosition);
        }
// @end
        const loadOp=(flags&16)?"load":"clear";
        const colors=t?t.colors:[this.context.getCurrentTexture().createView()];
        const attachments={label:key,colorAttachments:colors.map(view=>({
            view,loadOp,clearValue:[0,0,0,0],storeOp:"store"
        }))};
// @if transmission
        if(id===15){
            const copy=this.targets[45];
            if(out!==19||!copy||copy.width!==t.width||copy.height!==t.height)
                throw new Error("Missing or mismatched glass copy target.");
            // The previous layer stays sampleable while this group writes
            // to t19. Preserve color every time, depth only between groups.
            this.encoder.copyTextureToTexture({texture:this.textures[19].tex},
                {texture:this.textures[45].tex},[t.width,t.height]);
            if(!t.glassDepth){
                t.glassDepth=this.gpu.createTexture({label:"glass depth",size:[t.width,t.height],
                    format:"depth24plus",usage:GPUTextureUsage.RENDER_ATTACHMENT});
                t.glassView=t.glassDepth.createView();
            }
            attachments.colorAttachments[0].loadOp="load";
            attachments.depthStencilAttachment={view:t.glassView,depthClearValue:1,
                depthLoadOp:loadOp,depthStoreOp:"store"};
        }
// @end
        if(t?.depth)attachments.depthStencilAttachment={
            view:t.depth,depthClearValue:1,depthLoadOp:loadOp,depthStoreOp:"store"
        };
// @if visibility_buffer
        const resolve=id===11&&out===6&&flags===1&&this.visibility.active;
        if(resolve)attachments.depthStencilAttachment.depthLoadOp="load";
// @end
// @if render_graph
        let pass=this.renderGraph.joined?this.open:null;
        if(!pass){
// @if profiling
            this.profileTimer?.stamp(attachments);
// @end
            pass=this.encoder.beginRenderPass(attachments);
        }
// @else
// @if profiling
        this.profileTimer?.stamp(attachments);
// @end
        const pass=this.encoder.beginRenderPass(attachments);
// @end
        this.open=pass;
// @if visibility_buffer
        if(resolve)this.visibility.resolve(pass);
// @end
// @if shadow_pages
        if(out===27){
            // Clear exactly this tile. Reusing the atlas requires retaining
            // all the other pages, even if this draw list has no casters.
            const slot=x-2,left=(slot&7)*w,top=(7-(slot>>3))*w;
            pass.setViewport(left,top,w,w,0,1);
            pass.setScissorRect(left,top,w,w);
            pass.setPipeline(this.pipelines.clearPage);
            pass.draw(3);
        }
// @end
// @if rect_lights
        if(out===43){
            // Preserve all cached emitters, including when this tile goes empty.
            const left=(y&3)*z,top=(y>>2)*z;
            pass.setViewport(left,top,z,z,0,1);
            pass.setScissorRect(left,top,z,z);
            pass.setPipeline(this.pipelines.clearPanel);
            pass.draw(3);
        }
// @end
// @if probes
        if(id===14){
            const side=t.width/3,left=(x%3)*side,top=Math.floor(x/3)*side;
            pass.setViewport(left,top,side,side,0,1);
            pass.setScissorRect(left,top,side,side);
            pass.setPipeline(this.pipelines.clearFace);
            pass.draw(3);
        }
// @end
        pass.setPipeline(this.pipelines[key]);
        let input=id>=7&&id<=9?x:0;
// @if exposure
        if(id===16)input=x;
// @end
// @if surface_cache
        if(id===4||id===20||id===22)input=x;
// @if radiosity
        if(id===19||id===21||id===23)input=x;
        if(id===23)pass.setViewport(0,y,t.width,z,0,1);
// @end
// @end
        pass.setBindGroup(0,this.group(key,offset,input));
// @if particles
        // firstInstance carries the split between ambient and splash vertices.
        if(id===13){pass.draw(x,1,0,y);this.calls++;this.triangles+=x/3;return;}
// @end
        if(flags&1)pass.setVertexBuffer(1,this.instances);
        else{pass.draw(3);this.calls++;}
    }
    draws(ptr,count){
// @if render_graph
        if(this.renderGraph.commands){this.renderGraph.draws(ptr,count);return;}
        const cmd=ptr instanceof Uint32Array?ptr:new Uint32Array(this.memory.buffer,ptr,count*5);
// @else
        const cmd=new Uint32Array(this.memory.buffer,ptr,count*5);
// @end
// @if gpu_geometry
        if(this.deferSolid){
            this.deferSolid=false;
            this.geometryJobs.occlude(cmd,this.targets[6]);
// @if visibility_buffer
            if(this.visibility.enabled)this.visibility.encode(cmd,this.targets[6]);
// @end
            this.beginPass(11,6,1,0,0,0,0);
        }
// @end
        let last=null;
        for(let i=0;i<cmd.length;i+=5){
// @if gpu_geometry
            if(cmd[i]===0xffffffff){
                this.geometryJobs.draw();
                last=null;
                continue;
            }
// @end
            const mesh=this.meshes[cmd[i]];
            if(mesh!==last){
                this.open.setVertexBuffer(0,mesh.vertices);
                this.open.setIndexBuffer(mesh.indices,"uint32");
                last=mesh;
            }
            this.open.drawIndexed(cmd[i+3],cmd[i+2],cmd[i+4],0,cmd[i+1]);
            this.triangles+=cmd[i+2]*cmd[i+3]/3;
        }
        this.calls+=count;
    }
    finish(){
// @if render_graph
        this.renderGraph.execute();
// @end
        this.open?.end();
        this.open=null;
// @if geometry_feedback
        const requests=this.geometryJobs.feedback.encode(this.encoder);
// @end
// @if geometry_traversal
        const proposals=this.geometryJobs.traversal.encode(this.encoder);
// @end
// @if profiling
        this.profileTimer?.resolve(this.encoder);
// @end
        this.gpu.queue.submit([this.encoder.finish()]);
// @if geometry_feedback
        if(requests)this.geometryJobs.feedback.read(requests);
// @end
// @if geometry_traversal
        if(proposals)this.geometryJobs.traversal.read(proposals);
// @end
        this.encoder=null;
        this.frames++;
// @if shadow_feedback
        this.shadowFeedback.submittedFrame();
// @end
    }
    dispose(){
        if(this.disposed)return;
        this.disposed=true;
// @if render_graph
        this.renderGraph.dispose();
// @end
// @if hierarchical_reflections
        this.reflectionDepth.dispose();
// @end
// @if shadow_feedback
        this.shadowFeedback.setEnabled(false);
// @end
// @if profiling
        this.profileTimer?.dispose();
// @end
        for(let i=0;i<this.meshes.length;i++)this.release(i);
// @if surfaces
        this.surfaces.dispose();
// @end
// @if transmission
        this.targets[19]?.glassDepth?.destroy();
// @end
        for(const item of this.textures)item?.tex.destroy();
// @if shadow_pages
        this.pageBuffer?.destroy();
// @end
// @if rect_lights
        this.panelBuffer?.destroy();
// @end
// @if probes
        this.probeIndices?.destroy();
// @end
// @if gpu_geometry
        this.geometryJobs.dispose();
// @end
// @if visibility_buffer
        this.visibility.setEnabled(false);
// @end
        this.instances?.destroy();
        this.globals?.destroy();
// @if tiled_lights
        this.lightGrid.dispose();
// @end
// @if transport_links
        this.transportLinks?.destroy();
        this.linkSource=null;
// @end
// @if card_occluders
        this.cardBoxes?.destroy();
// @end
// @if card_guides
        this.cardGuides?.destroy();
// @end
        this.gpu.onuncapturederror=null;
        this.context?.unconfigure();
        this.gpu.destroy();
        this.instances=this.globals=this.context=this.open=this.encoder=null;
        this.library.entries.clear();
        this.pipelines=this.bindings=null;
        this.meshes.length=this.textures.length=this.programs.length=this.targets.length=0;
    }
}
