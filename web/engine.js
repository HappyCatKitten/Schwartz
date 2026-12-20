class Schwartz {
// @if webgpu
    constructor(canvas,{backend="auto"}={}) {
        if(!["auto","webgpu","webgl2"].includes(backend))
            throw new RangeError("Choose auto, webgpu or webgl2.");
        this.canvas=canvas;
        this.requestedBackend=backend;
        this.backend=null;
        this.fallbackReason=null;
        this.device=null;
// @else
    constructor(canvas) {
        this.canvas=canvas;
        this.device=new WebDevice(canvas);
// @end
// @if stream_budget
        this.streamOpened=performance.now();
// @end
        this.quality=2;
        this.resolution=1;
        this.debug=0;
        this.selected=0;
        this.grid=false;
        this.taa=true;
        this.cursor=[0,0,0,0];
        this.reset=true;
        this.stats=new Float32Array(64);
        this.waypoint=new Float32Array(4);
        this.input=new Float32Array(11);
        this.replay=null;
        this.fov=0;
        this.disposed=false;
// @if jobs
        this.jobs=new PageJobs();
// @end
// @if virtual_geometry
        this.virtual=new GeometryPages(this);
// @end
// @if partition
        this.partition=new PartitionPages(this);
// @end
// @if texture_stream
        this.texturePages=new TexturePages(this);
// @end
// @if audio
        this.outputs=new Set();
// @end
    }
    assertActive(){
        if(this.disposed)throw new Error("This Schwartz runtime has been disposed.");
    }
// @if webgpu
    async chooseDevice(){
        if(this.requestedBackend!=="webgl2"){
            try{
// @if wgsl
                const device=await WebGpuDevice.create(this.canvas,()=>this.disposed,this.requestedBackend==="webgpu");
                if(this.disposed){device.dispose();this.assertActive();}
                this.device=device;
                this.backend="webgpu";
                return;
// @else
                throw new Error("WebGL 2 required for "+GPU_FALLBACK.join(", ")+".");
// @end
            }catch(error){
                this.assertActive();
                if(this.requestedBackend==="webgpu")throw error;
                this.fallbackReason=String(error.message||error);
            }
        }
        this.device=new WebDevice(this.canvas);
        this.backend="webgl2";
    }
// @end
    async init(preset=0,pack=null,project=null) {
        if(this.started||this.disposed)throw new Error("Create a fresh Schwartz instance to initialize a new runtime.");
        this.started=true;
// @if webgpu
        await this.chooseDevice();
        this.assertActive();
// @end
// @if webp
        // The browser can decode the first texture array while the Wasm
        // module compiles and constructs the world. Joining both tasks before
        // returning also makes the error path safe for immediate disposal.
        const jobs=await Promise.allSettled([
            this.prepare(preset,pack,project),
            this.device.loadTextures(pack?.textures??JSON.parse(document.getElementById("assets").textContent))
        ]);
        this.assertActive();
        for(const result of jobs)if(result.status==="rejected")throw result.reason;
    }
    async prepare(preset,pack,project){
// @end
// @if transport_links
        this.device.imports.transport_links??=()=>0;
// @end
// @if gpu_geometry
        this.device.imports.geometry_jobs??=()=>0;
// @if geometry_residency
        this.device.imports.geometry_residency??=()=>0;
// @end
// @end
// @if geometry_feedback
        this.device.imports.geometry_feedback??=()=>0;
// @end
// @if tiled_lights
        this.device.imports.light_grid??=()=>{};
// @end
// @if geometry_traversal
        this.device.imports.geometry_traversal??=()=>0;
// @end
// @if city_stream
        this.city=new CityPages(this);
        this.device.imports.city_layer=(slot,ptr,n)=>{
            try{
                const data=new Uint8Array(this.api.memory.buffer,ptr,n);
                return Number(this.city.textures.layer(slot,data));
            }catch(error){
                this.city.lastError=String(error.message||error);
                return 0;
            }
        };
// @end
// @if delivery
        const {instance,module}=await WebAssembly.instantiate(await decodePayload(pack?.wasm??document.getElementById("wasm").textContent),{gpu:this.device.imports});
        this.delivery=new PageDelivery(this,module);
// @else
        const {instance}=await WebAssembly.instantiate(await decodePayload(pack?.wasm??document.getElementById("wasm").textContent),{gpu:this.device.imports});
// @end
        this.assertActive();
        this.api=instance.exports;
// @if triangle_trace
        this.device.rayMesh=new TraceMesh(this.device.gpu);
// @end
        const names=new Uint8Array(this.api.memory.buffer,this.api.modules_ptr(),this.api.modules_len());
        this.modules=Object.freeze(new TextDecoder().decode(names).split(","));
        this.taa=this.taa&&this.modules.includes("taa");
        this.device.memory=this.api.memory;
// @if flora
        const first=this.api.foliage();
        const size=512*512*4;
        this.device.array(3,512,512,[this.device.bytes(first,size),this.device.bytes(first+size,size)],false);
// @end
// @if levels
        if(project?.data){
            const bytes=await decodePayload(project.data);
            this.assertActive();
// @if models
            if(project.model)this.importModel(bytes,0,true);
            else
// @end
            this.loadLevel(bytes);
        } else
// @end
        {
            this.api.init(preset);
            this.readScene();
        }
        this.device.linkPrograms();
// @if partition
        if(project?.partition){
            const item=project.partition;
            await this.mountPartition(item.url??PageSource.embedded(item.data));
        }
// @end
// @if texture_stream
        if(project?.texture){
            const item=project.texture;
            await this.mountTexture(item.url??PageSource.embedded(item.data));
        }
// @end
// @if virtual_geometry
        if(project?.geometry) {
            for(const item of project.geometry){
                await this.mountGeometry(item.slot,item.url??PageSource.embedded(item.data));
            }
        }
// @end
    }
// @if levels
    loadLevel(bytes) {
        const data=bytes instanceof Uint8Array?bytes:new Uint8Array(bytes);
        if(data.length>64*1024*1024)throw new RangeError("Level larger than 64 MiB.");
        this.copyBytes(data);
        if(!this.api.load_level(data.length))throw new Error("Invalid Schwartz level.");
// @if city_stream
        this.city.reset();
// @end
// @if virtual_geometry
        this.virtual.reset();
// @end
// @if partition
        this.partition.reset();
// @end
// @if texture_stream
        this.texturePages.reset();
// @end
        this.readScene();
    }
// @end
// @if models
    importModel(bytes,slot=0,showcase=false){
// @if city_stream
        this.city.requireFree();
// @end
        const data=typeof bytes==="string"?new TextEncoder().encode(bytes):
            bytes instanceof Uint8Array?bytes:new Uint8Array(bytes);
        if(data.length>64*1024*1024||!Number.isInteger(slot)||slot<0||slot>=256)throw new RangeError("Invalid model size or slot.");
        this.copyBytes(data);
        const kind=this.api.load_model(data.length,slot,Number(showcase));
        if(!kind)throw new Error("Cannot import this model. Expected static GLB or OBJ geometry.");
// @if virtual_geometry
        if(showcase)this.virtual.reset();else this.virtual.remove(slot);
// @end
// @if partition
        if(showcase)this.partition.reset();
// @end
// @if texture_stream
        if(showcase)this.texturePages.reset();
// @end
        if(showcase)this.readScene();
        return kind;
    }
// @end
// @if occlusion
    setOcclusion(value){
        this.assertActive();
        if(typeof value!=="boolean")throw new TypeError("Expected a boolean.");
        this.api.set_occlusion(+value);
    }
    occlusionStats(){
        this.assertActive();
        this.api.occlusion_stats();
        const b=this.buffer();
        return {enabled:!!b[0],width:b[1],height:b[2],levels:b[3],covered:b[4],occluders:b[5],
            tested:b[6],hidden:b[7],clusterTests:b[8],hiddenClusters:b[9]};
    }
// @end
// @if upscale
    setRenderScale(percent){
        this.assertActive();
        if(!Number.isInteger(percent)||percent<50||percent>100)throw new RangeError("Render scale must be an integer from 50 to 100.");
        this.api.set_render_scale(percent);
    }
// @if supersample
    setSupersampling(percent){
        this.assertActive();
        if(!Number.isInteger(percent)||percent<100||percent>200)throw new RangeError("Supersampling must be an integer from 100 to 200.");
        this.api.set_render_scale(percent);
    }
// @end
// @end
// @if buoyancy
    createBoat(options={}){
        this.assertActive();
        return createBoat(this,options);
    }
    setWake(options){
        this.assertActive();
        if(options!==null){
            const pair=p=>Array.isArray(p)&&p.length===2&&Number.isFinite(p[0])&&Number.isFinite(p[1]);
            const {origin,heading,speed,halfWidth,trail}=options??{};
            if(!pair(origin)||!Array.isArray(trail)||trail.length!==4||
               !Array.from(trail).every(pair)||![heading,speed,halfWidth].every(Number.isFinite))
                throw new TypeError("Expected stern XZ, heading, speed, half-width and four past XZ positions.");
            this.buffer(13).set([...origin,heading,speed,halfWidth,...trail.flat()]);
        }
        if(!this.api.set_wake(+(options!==null)))throw new RangeError("Invalid wake parameters.");
    }
// @end
// @if swell
    setSwell(options={}){
        this.assertActive();
        if(options!==null){
            const check=(object,keys)=>{
                if(Object.prototype.toString.call(object)!=="[object Object]"||
                   Object.keys(object).some(key=>!keys.includes(key)))
                    throw new TypeError("Invalid swell preset.");
            };
            const read=(object,key,fallback)=>Object.hasOwn(object,key)?object[key]:fallback;
            check(options,["amplitude","direction","speed","time","waveA","waveB","intensity","ranges"]);
            const weather=Object.hasOwn(options,"intensity")||Object.hasOwn(options,"ranges");
            const t=read(options,"intensity",.375), ranges=read(options,"ranges",{});
            if(!Number.isFinite(t)||t<0||t>1)throw new RangeError("Expected intensity between 0 and 1.");
            check(ranges,["amplitude","speed","steepness","foam","roughness","clarity"]);
            const interpolate=(key,a,b,max,fraction=t)=>{
                const values=read(ranges,key,[a,b]);
                if(!Array.isArray(values)||values.length!==2||
                   !Array.from(values).every(v=>Number.isFinite(v)&&v>=0&&v<=max))
                    throw new RangeError("Invalid swell range for "+key+".");
                return values[0]+(values[1]-values[0])*fraction;
            };
            const amplitude=read(options,"amplitude",weather?interpolate("amplitude",.55,1.75,8):1);
            const speed=read(options,"speed",weather?interpolate("speed",.65,1.45,8):1);
            const steepness=weather?interpolate("steepness",.75,1.2,8):1;
            const blend=weather?t:Object.hasOwn(options,"amplitude")&&Number.isFinite(amplitude)?
                Math.max(0,Math.min(1,(amplitude-.55)/1.2)):-1;
            const material=blend<0?[1,.15,.75]:[interpolate("foam",.5,1.6,2.54,blend),
                interpolate("roughness",.12,.6,1,blend),interpolate("clarity",1,.45,1,blend)];
            const wave=(key,[xz,a,l,w,q])=>{
                const record=read(options,key,{});
                check(record,["direction","amplitude","wavelength","speed","steepness"]);
                const dir=read(record,"direction",xz);
                if(!Array.isArray(dir)||dir.length!==2)throw new TypeError("Expected XZ travel direction.");
                return [...dir,read(record,"amplitude",a),read(record,"wavelength",l),
                        read(record,"speed",w),read(record,"steepness",q*steepness)];
            };
            const values=[amplitude,read(options,"direction",0),
                speed,read(options,"time",-1),
                ...wave("waveA",[[1,.1],.6,30,.7,.18]),...wave("waveB",[[.3,.96],.3,15,1,.12]),...material];
            if(!values.every(Number.isFinite))throw new RangeError("Expected finite swell parameters.");
            this.buffer(19).set(values);
        }
        if(!this.api.set_swell(+(options!==null)))throw new RangeError("Invalid or folding swell preset.");
    }
    sampleSwell(x,z,seconds=-1){
        this.assertActive();
        if(![x,z,seconds].every(Number.isFinite)||Math.max(Math.abs(x),Math.abs(z),seconds)>1e6||
           (seconds<0&&seconds!==-1))throw new RangeError("Invalid swell sample.");
        const out=this.buffer(8);
        if(!this.api.sample_swell(x,z,seconds))return null;
        return {height:out[0],normal:Array.from(out.subarray(1,4)),velocity:Array.from(out.subarray(4,7)),compression:out[7]};
    }
// @end
// @if canopy
    setCanopy(options){
        this.assertActive();
        if(options!==null){
            const keys=["transmission","motion","speed","edge"];
            if(Object.prototype.toString.call(options)!=="[object Object]"||
               Object.keys(options).some(name=>!keys.includes(name)))
                throw new TypeError("Expected canopy settings or null.");
            const values=keys.map(name=>Object.hasOwn(options,name)?options[name]:1);
            if(!values.every(x=>Number.isFinite(x)&&x>=0&&x<=3))
                throw new RangeError("Canopy settings must be between 0 and 3.");
            this.buffer().set(values);
        }
        if(!this.api.set_canopy(+(options!==null)))throw new RangeError("Invalid canopy settings.");
    }
// @end
// @if satellite
    setSatellite(options){
        this.assertActive();
        if(options!==null){
            const center=options?.center;
            const radius=options?.radius;
            if(!Array.isArray(center)||center.length!==3||!Array.from(center).every(n=>Number.isFinite(n)&&Math.abs(n)<=1e6)||
                !Number.isFinite(radius)||radius<.01||radius>1e5)
                throw new RangeError("Invalid satellite centre or radius.");
            this.buffer().set([...center,radius]);
        }
        if(!this.api.set_satellite(+(options!==null)))throw new RangeError("Invalid satellite.");
    }
// @end
// @if stellar
    setStellar(options){
        this.assertActive();
        if(options!==null){
            const fields=[
                ["radius",1,.01,1e5],["brightness",1,0,8],["corona",1,0,8],["stars",1,0,8],
                ["activity",1,0,8],["time",-1,-1,1e6],["output",1,0,8],
                ["rotation",0,-1e5,1e5],["dust",1,0,8]
            ];
            if(Object.prototype.toString.call(options)!=="[object Object]"||
               Object.keys(options).some(name=>name!=="center"&&!fields.some(([key])=>key===name)))
                throw new TypeError("Expected stellar settings or null.");
            const center=Object.hasOwn(options,"center")?options.center:[0,0,0];
            if(!Array.isArray(center)||center.length!==3||!Array.from(center).every(n=>Number.isFinite(n)&&Math.abs(n)<=1e6))
                throw new RangeError("Expected three finite world coordinates within ±1,000,000.");
            const values=fields.map(([key,initial,low,high])=>{
                const value=Object.hasOwn(options,key)?options[key]:initial;
                if(!Number.isFinite(value)||value<low||value>high||(key==="time"&&value<0&&value!==-1))
                    throw new RangeError("Invalid stellar "+key+".");
                return value;
            });
            this.buffer().set([...center,...values]);
        }
        if(!this.api.set_stellar(+(options!==null)))throw new RangeError("Invalid stellar settings.");
    }
// @end
// @if aerial
    setAerial(options){
        this.assertActive();
        if(options!==null){
            const fields=[
                ["strength",1,0,3],["aerosol",1,0,3],["anisotropy",.7,0,.95],
                ["height",60,1,5000],["turbulence",.45,0,3],["shadows",.8,0,3]
            ];
            if(Object.prototype.toString.call(options)!=="[object Object]"||
               Object.keys(options).some(name=>name!=="wind"&&!fields.some(([key])=>key===name)))
                throw new TypeError("Expected aerial settings or null.");
            const values=fields.map(([name,initial,low,high])=>{
                const value=Object.hasOwn(options,name)?options[name]:initial;
                if(!Number.isFinite(value)||value<low||value>high)
                    throw new RangeError(name+" must be between "+low+" and "+high+".");
                return value;
            });
            const wind=Object.hasOwn(options,"wind")?options.wind:[.2,.1];
            if(!Array.isArray(wind)||wind.length!==2||!Array.from(wind).every(x=>Number.isFinite(x)&&Math.abs(x)<=20))
                throw new RangeError("Wind must contain X and Z speeds between -20 and 20 m/s.");
            values.splice(4,0,...wind);
            this.buffer().set(values);
        }
        if(!this.api.set_aerial(+(options!==null)))throw new RangeError("Invalid aerial settings.");
    }
// @end
// @if exposure
    setExposure(options){
        this.assertActive();
        if(options!==null){
            if(Object.prototype.toString.call(options)!=="[object Object]")
                throw new TypeError("Expected exposure settings or null.");
            // Validate before narrowing to f32 so an out-of-range value
            // cannot be rounded back into the supported interval.
            const fields=[
                ["key",.18,.001,2],["minEV",-2,-8,8],["maxEV",2,-8,8],
                ["strength",1,0,1],["brighten",1.5,.01,20],["darken",3,.01,20],
                ["grade",1,0,1],["warmth",0,-1,1],["tint",0,-1,1],["toe",0,-1,1]
            ];
            const bands=["shadows","midtones","highlights"];
            for(const name of Object.keys(options))
                if(!fields.some(([key])=>key===name)&&!bands.includes(name))
                    throw new TypeError("Unknown exposure setting "+name);
            const values=fields.map(([name,initial,low,high])=>{
                const value=Object.hasOwn(options,name)?options[name]:initial;
                if(!Number.isFinite(value)||value<low||value>high)
                    throw new RangeError(name+" must be between "+low+" and "+high+".");
                return value;
            });
            if(values[1]>values[2])throw new RangeError("minEV must not exceed maxEV.");
            for(const band of bands){
                const rgb=Object.hasOwn(options,band)?options[band]:[0,0,0];
                if(!Array.isArray(rgb)||rgb.length!==3||!Array.from(rgb).every(x=>Number.isFinite(x)&&Math.abs(x)<=2))
                    throw new RangeError(band+" must contain three stop offsets between -2 and +2.");
                values.push(...rgb);
            }
            this.buffer().set(values);
        }
        if(!this.api.set_exposure(+(options!==null)))throw new RangeError("Invalid exposure settings.");
    }
// @end
// @if radiance
    // Omit center for a scrolling volume. An anchored field keeps authored
    // indoor lighting stable even when cutting between distant cameras.
    configureRadiance({center=null,spacing=.5,maps=new Uint8Array()}={}){
        this.assertActive();
        if(center!==null&&(!Array.isArray(center)||center.length!==3||!center.every(Number.isFinite)))
            throw new TypeError("Expected three finite world coordinates or null.");
        if(!Number.isFinite(spacing)||spacing<.125||spacing>4)
            throw new RangeError("Voxel spacing must be between 0.125 and 4 metres.");
        const bytes=this.stageRadianceMaps(maps);
        if(!this.api.configure_radiance(+(center!==null),...(center??[0,0,0]),spacing,bytes))
            throw new Error("Invalid radiance volume or material table.");
    }
    stageRadianceMaps(maps){
        if(!(maps instanceof Uint8Array)||maps.length>8388608)
            throw new TypeError("Expected a material table of at most 8 MiB.");
        if(maps.length){
            if(maps.buffer===this.api.memory.buffer)maps=maps.slice();
            const dst=this.buffer(Math.ceil(maps.length/4));
            new Uint8Array(dst.buffer,dst.byteOffset,maps.length).set(maps);
        }
        return maps.length;
    }
// @if radiance_stream
    configureRadianceStream({spacing=.5,surfacesPerFrame=2048,maps=new Uint8Array()}={}){
        this.assertActive();
        if(!Number.isFinite(spacing)||spacing<.125||spacing>1)
            throw new RangeError("Near spacing must be between 0.125 and 1 metre.");
        if(!Number.isInteger(surfacesPerFrame)||surfacesPerFrame<32||surfacesPerFrame>16384)
            throw new RangeError("Expected 32 to 16384 surface evaluations per frame.");
        if(!this.api.configure_radiance_stream(spacing,this.stageRadianceMaps(maps),surfacesPerFrame))
            throw new Error("Invalid radiance stream or material table.");
    }
    radianceStreamStats(){
        this.assertActive();
        if(!this.api.radiance_stream_stats())return null;
        const b=this.buffer();
        const level=i=>({
            origin:[b[i],b[i+1],b[i+2]],spacing:b[i+3],occupied:b[i+4],active:b[i+5],
            limit:b[i+6],relit:b[i+7],fresh:b[i+8],visible:b[i+9],
            queued:b[i+10],queuedVisible:b[i+11],oldest:b[i+12],slices:b[i+13],
            rays:b[i+14],retained:b[i+15],scrolled:!!b[i+16],cold:!!b[i+17]
        });
        return {near:level(0),far:level(18)};
    }
// @end
    setRadiance(on){
        this.assertActive();
        if(typeof on!=="boolean")throw new TypeError("Expected a boolean.");
        this.api.set_radiance(+on);
    }
// @end
// @if tiled_lights
    setTiledLights(enabled=true){
        this.assertActive();
        if(typeof enabled!=="boolean")throw new TypeError("Expected a boolean light setting.");
        const grid=this.device.lightGrid;
        if(grid)grid.enabled=enabled;
        this.api.set_tiled_lights(+(enabled&&!!grid));
        return enabled&&!!grid;
    }
    tiledLightStats(){
        this.assertActive();
        const grid=this.device.lightGrid;
        return grid?{supported:true,enabled:grid.enabled,...grid.stats}:
            {supported:false,enabled:false,active:false,reason:"WebGPU required"};
    }
    setLightProfile(actor,profile=null,cell=null){
        this.assertActive();
        if(!Number.isInteger(actor)||actor<1||actor>60000||
           (cell!==null&&(!Number.isInteger(cell)||cell<0||cell>=0xffffffff)))
            throw new RangeError("Invalid light actor or cell ID.");
        if(profile!==null&&(typeof profile!=="object"||Array.isArray(profile)||
            Object.keys(profile).some(key=>key!=="falloff"&&key!=="candela")))
            throw new TypeError("Expected {falloff, candela} or null.");
        const {falloff=2,candela=[]}=profile??{};
        if(!Number.isFinite(falloff)||falloff<0.25||falloff>8)
            throw new RangeError("Light falloff must be between 0.25 and 8.");
        if(!(Array.isArray(candela)||ArrayBuffer.isView(candela))||
           !Number.isInteger(candela.length)||candela.length===1||candela.length>181)
            throw new RangeError("Expected 2 to 181 axial candela samples, or none.");
        for(const v of candela)if(!Number.isFinite(v)||v<0||!Number.isFinite(Math.fround(v)))
            throw new RangeError("Expected non-negative, finite candela samples.");
        if(candela.length)this.buffer(candela.length).set(candela);
        if(!this.api.set_light_profile(actor,cell===null?0:cell+1,falloff,candela.length))
            throw new RangeError("Empty candela curve or light profile capacity exceeded.");
    }
// @end
// @if local_shadows
    setLocalShadowBudget(pages){
        this.assertActive();
        if(!Number.isInteger(pages)||pages<0||pages>16||!this.api.set_local_shadow_budget(pages))
            throw new RangeError("Expected 0 to 16 local shadow pages.");
    }
    localShadowStats(){
        this.assertActive();
        this.api.local_shadow_stats();
        const b=this.buffer();
        return {budget:b[0],requested:b[1],resident:b[2],refreshed:b[3],points:b[4],spots:b[5],
            panels:b[6],skipped:b[7],storage:b[8],tileSize:b[9]};
    }
// @end
// @if rect_lights
    setRectLights(enabled,shadows=true){
        this.assertActive();
        if(typeof enabled!=="boolean"||typeof shadows!=="boolean")throw new TypeError("Expected boolean light and shadow settings.");
        this.api.set_rect_lights(+enabled,+shadows);
    }
// @end
// @if horizon_ao
    setHorizonAO(options){
        this.assertActive();
        if(options===null){this.api.set_horizon_ao(0,0,0,0);return;}
        if(Object.prototype.toString.call(options)!=="[object Object]")throw new TypeError("Expected AO options or null.");
        const {radius=1.6,strength=1,thickness=.15,full=false}=options;
        if(Object.keys(options).some(k=>!["radius","strength","thickness","full"].includes(k))||
           typeof full!=="boolean"||![radius,strength,thickness].every(Number.isFinite)||
           radius<.05||radius>8||strength<0||strength>2||thickness<.005||thickness>2||
           !this.api.set_horizon_ao(radius,strength,thickness,full?2:1))
            throw new RangeError("Invalid horizon AO settings.");
    }
// @end
// @if triangle_trace
    setTraceGeometry(records){
        this.assertActive();
        return this.device.rayMesh.install(this,records);
    }
    traceStats(){
        this.assertActive();
        return this.device.rayMesh.stats;
    }
    async traceRays(rays){
        this.assertActive();
        return this.device.rayMesh.trace(this,rays);
    }
// @end
// @if surface_cache
    setSurfaceCache(data){
        this.assertActive();
        let header;
        if(data!==null){
            if(!(data instanceof Uint8Array))throw new TypeError("Expected surface cache bytes or null.");
            if(data.length<64||data.length>94371904)throw new RangeError("Invalid surface cache size.");
            header=String.fromCharCode(...data.subarray(0,8));
            if(header!=="SCCARDS1"&&header!=="SCCARDS2")
                throw new Error("Unsupported surface cache header.");
// @if layered_cards
// @else
            if(header==="SCCARDS2")throw new Error("SCCARDS2 requires the layered_cards module.");
// @end
            if(data.buffer===this.api.memory.buffer)data=data.slice();
            const dst=this.buffer(Math.ceil(data.length/4));
            new Uint8Array(dst.buffer,dst.byteOffset,data.length).set(data);
        }
        if(!this.api.set_surface_cache(data?.length??0))
            throw new Error("Invalid "+header+" surface cache or unsupported texture dimensions.");
    }
// @if card_occluders
    setSurfaceOccluders(ids){
        this.assertActive();
        if(ids===null)ids=[];
        if(!Array.isArray(ids)||ids.length>8||!ids.every(id=>Number.isInteger(id)&&id>=1&&id<=60000))
            throw new RangeError("Expected up to eight surface occluder actor IDs.");
        this.buffer().set(ids);
        if(!this.api.set_surface_occluders(ids.length))
            throw new RangeError("Install a capture and use unique, opaque, untextured box actors.");
    }
// @end
// @if adaptive_probes
    setAdaptiveProbes(enabled,limit=32768){
        this.assertActive();
        if(typeof enabled!=="boolean")throw new TypeError("Expected a boolean.");
        if(!Number.isInteger(limit)||limit<1||limit>262144||!this.api.set_adaptive_probes(enabled?limit:0))
            throw new RangeError("Expected a limit of 1–262144 extra probes.");
    }
// @end
// @if transport_links
    async warmTransportLinks(){
        this.assertActive();
        if(this.backend!=="webgpu")return false;
        await this.device.warmTransportLinks();
        this.assertActive();
        return true;
    }
    setTransportLinks(enabled,{maxBytes=33554432,maxLookups=4194304}={}){
        this.assertActive();
        if(typeof enabled!=="boolean")throw new TypeError("Expected a boolean.");
        const on=enabled&&this.backend==="webgpu";
        if(on&&this.device.warmingLinks)
            throw new Error("Await warmTransportLinks() before enabling transport links.");
        if(!Number.isInteger(maxBytes)||maxBytes<1||maxBytes>134217728||
           !Number.isInteger(maxLookups)||maxLookups<1||maxLookups>41943040||
           !this.api.set_transport_links(on?maxBytes:0,on?maxLookups:0))
            throw new RangeError("Expected 1–134217728 bytes and 1–41943040 lookups.");
        return on;
    }
// @end
// @if radiosity
    setRadiosity(bounces,rayBudget=196608){
        this.assertActive();
        if(!Number.isInteger(bounces)||bounces<0||bounces>4||
           !Number.isInteger(rayBudget)||rayBudget<16384||rayBudget>4194304||
           !this.api.set_radiosity(bounces,rayBudget))
            throw new RangeError("Expected 0–4 diffuse transfers and 16384–4194304 rays per frame.");
    }
// @end
    configureSurfaceCache({diffuse=1,specular=1,emission=1,view=0}={}){
        this.assertActive();
        if(!Number.isInteger(view)||view<0||view>4||
           !Number.isFinite(emission)||emission<0||emission>128||
           ![diffuse,specular].every(n=>Number.isFinite(n)&&n>=0&&n<=1)||
           !this.api.configure_surface_cache(diffuse,specular,emission,view))
            throw new RangeError("Invalid surface cache mix or diagnostic mode.");
    }
// @end
// @if reflection_maps
    setReflectionMaps(data,gain=1){
        this.assertActive();
        if(!Number.isFinite(gain)||gain<0||gain>16)throw new RangeError("Reflection gain must be from 0 to 16.");
        if(data!==null){
            if(!(data instanceof Uint8Array))throw new TypeError("Expected SCRE bytes or null.");
            if(data.length<16||data.length>25958672)throw new RangeError("Invalid reflection atlas size.");
            // transfer() may grow Wasm memory and detach an aliased source.
            if(data.buffer===this.api.memory.buffer)data=data.slice();
            const dst=this.buffer(Math.ceil(data.length/4));
            new Uint8Array(dst.buffer,dst.byteOffset,data.length).set(data);
        }
        if(!this.api.set_reflection_maps(data?.length??0,gain))
            throw new Error("Invalid SCRE reflection atlas or unsupported texture dimensions.");
    }
// @end
// @if render_graph
    setRenderGraph(enabled,pins=[]){
        this.assertActive();
        if(typeof enabled!=="boolean"||!Array.isArray(pins))throw new TypeError("Expected boolean and slot list.");
        for(const slot of pins)if(slot!=="pyramid"&&(!Number.isInteger(slot)||slot<1||slot>127))
            throw new RangeError("Expected render target slots 1..127 or pyramid.");
        this.device.renderGraph?.set(enabled,pins);
    }
    setRenderGraphBatching(enabled=true){
        this.assertActive();
        if(typeof enabled!=="boolean")throw new TypeError("Expected boolean batching mode.");
        if(this.device.renderGraph)this.device.renderGraph.batching=enabled;
    }
    renderGraphStats(){
        this.assertActive();
        return this.device.renderGraph?.stats()??{supported:false,enabled:false,active:false,
            reason:"WebGPU required",frames:0,compiled:0,reused:0,copiedBytes:0,logicalTargets:0,
            physicalTargets:0,logicalBytes:0,allocatedBytes:0,savedBytes:0,passes:0,pruned:0,
            pinned:[],inactive:[],lifetimes:[],forwarded:[],dependencies:[],prefix:[],memory:null,
            batching:false,merged:0,mergedAtlas:0,attachmentBytes:0};
    }
// @end
// @if hierarchical_reflections
    setHierarchicalReflections(on){
        this.assertActive();
        if(typeof on!=="boolean")throw new TypeError("Expected a boolean.");
        this.device.reflectionDepth?.setEnabled(on);
    }
    hierarchicalReflectionStats(){
        this.assertActive();
        return this.device.reflectionDepth?.stats()??{supported:false,enabled:false,active:false,
            reason:"WebGPU required",width:0,height:0,levels:0,frames:0,workspaceBytes:0,allocatedBytes:0};
    }
// @end
// @if stable_sun
    setStableSun(on){
        this.assertActive();
        if(typeof on!=="boolean")throw new TypeError("Expected a boolean.");
        this.api.stable_sun(+on);
    }
    sunPageStats(){
        this.assertActive();
        this.api.sun_page_stats();
        const [enabled,near,far,missing,retained,invalidated,heldSun,sunErrorRadians]=this.buffer();
        return {enabled:!!enabled,near,far,missing,retained,invalidated,heldSun:!!heldSun,sunErrorRadians};
    }
// @end
// @if shadow_pages
    setShadowPages(on){
        this.assertActive();
        if(typeof on!=="boolean")throw new TypeError("Expected a boolean.");
        this.api.set_shadow_pages(+on);
// @if shadow_feedback
        this.device.shadowFeedback?.setPages(on);
// @end
    }
// @if shadow_feedback
    setShadowFeedback(on){
        this.assertActive();
        if(typeof on!=="boolean")throw new TypeError("Expected a boolean.");
        this.device.shadowFeedback?.setEnabled(on);
        this.api.set_shadow_feedback(+!!this.device.shadowFeedback?.enabled);
    }
// @end
// @end
// @if advanced
    lightingStats(){
        this.assertActive();
        this.api.lighting_stats();
        const b=this.buffer();
        return {width:b[0],height:b[1],outputWidth:b[2]||b[0],outputHeight:b[3]||b[1],scale:b[4]||100,
            shadowPages:{requested:b[5],resident:b[6],hits:b[7],drawn:b[8],evicted:b[9],refreshed:b[10]},
// @if shadow_feedback
            shadowFeedback:{supported:!!this.device.shadowFeedback,...(this.device.shadowFeedback?.stats()??
                {enabled:false,submitted:0,received:0,dropped:0,rejected:0,errors:0,pending:0,bytes:0}),
                active:!!b[46],age:b[47],samples:b[48],observed:b[49],missing:b[50],coverage:b[51]},
// @end
// @if rect_lights
            panels:{lights:b[24],resident:b[25],refreshed:b[26],tileSize:b[27]},
// @end
// @if reflection_maps
            reflectionMaps:{count:b[28],edge:b[29],gain:b[30],width:b[31],height:b[32],allocatedBytes:b[33]},
// @end
// @if surface_cache
// @if adaptive_probes
            adaptiveProbes:{active:!!b[61],capacity:b[61],rayLimit:b[62],extraBytes:b[63]},
// @end
            surfaceCache:{cells:[b[34],b[35],b[36]],cards:b[37],pitch:b[38],staticBytes:b[39],
                updates:b[40],relit:!!b[41],probeWidth:b[42],probeHeight:b[43],history:!!b[44],reflections:!!b[45]},
// @if transport_links
            transportLinks:{supported:this.backend==="webgpu",enabled:!!b[64],maxBytes:b[64],maxLookups:b[65],
                requiredBytes:b[66],allocatedBytes:b[67],builtRows:b[68],generation:b[69],iterations:b[70],
                lookups:b[71],state:["off","idle","memory-limit","lookup-limit","dynamic-hit","unsupported",
                    "recording","ready"][b[72]],ready:!!b[73]},
// @end
// @if radiosity
            radiosity:{bounces:b[52],visible:b[53],raysPerCard:b[54],budget:b[55],rows:b[56],
                written:b[57],passes:b[58],bytes:b[59],active:!!b[60]},
// @end
// @end
            radiance:{active:b[11],occupied:b[12],updates:b[13],bytes:b[14],
                rays:b[20],pending:b[21],rasterizations:b[22],updated:!!b[23]},
            motion:{tracked:b[15],moving:b[16],rejected:b[17],history:!!b[18],cut:!!b[19]}};
    }
// @end
// @if virtual_geometry
// @if jobs
    async mountGeometry(slot,input){return this.virtual.mount(slot,this.jobs.source(input));}
// @else
    mountGeometry(slot,input){return this.virtual.mount(slot,input);}
// @end
    geometryStats(){return this.virtual.stats();}
// @if geometry_views
    setGeometryViews(enabled=true) {
        this.assertActive();
        if(typeof enabled!=="boolean")throw new TypeError("Expected boolean secondary view mode.");
        this.api.vg_views(+enabled);
    }
// @end
// @if gpu_geometry
    setGpuGeometry(enabled=true,hierarchicalZ=false){
        this.assertActive();
        if(typeof enabled!=="boolean"||typeof hierarchicalZ!=="boolean")
            throw new TypeError("Expected boolean geometry modes.");
        this.device.geometryJobs?.setEnabled(enabled,hierarchicalZ);
    }
    gpuGeometryStats(){
        this.assertActive();
        return this.device.geometryJobs?.stats()??{enabled:false};
    }
// @if geometry_residency
    setGeometryResidency(enabled=true){
        this.assertActive();
        if(typeof enabled!=="boolean")throw new TypeError("Expected a boolean residency mode.");
        this.device.geometryJobs?.setResidency(enabled);
    }
// @end
// @if geometry_feedback
    setGeometryFeedback(enabled=true){
        this.assertActive();
        if(typeof enabled!=="boolean")throw new TypeError("Expected a boolean feedback mode.");
        this.device.geometryJobs?.feedback.setEnabled(enabled);
    }
// @end
// @if geometry_traversal
    setGeometryTraversal(enabled=true,grouped=false){
        this.assertActive();
        if(typeof enabled!=="boolean"||typeof grouped!=="boolean")
            throw new TypeError("Expected boolean traversal and grouping modes.");
        this.device.geometryJobs?.traversal.setEnabled(enabled,grouped);
    }
// @end
    async readGpuGeometry(){
        this.assertActive();
        return this.device.geometryJobs?.read()??null;
    }
// @end
// @if visibility_buffer
    setVisibilityBuffer(enabled=true){
        this.assertActive();
        if(typeof enabled!=="boolean")throw new TypeError("Expected a boolean visibility mode.");
        this.device.visibility?.setEnabled(enabled);
    }
// @if visibility_batching
    setVisibilityBatching(enabled=true){
        this.assertActive();
        if(typeof enabled!=="boolean")throw new TypeError("Expected a boolean visibility batching mode.");
        this.device.visibility?.batching.setEnabled(enabled);
    }
// @end
    visibilityBufferStats(){
        this.assertActive();
// @if visibility_batching
        if(!this.device.visibility){
            const unavailable={enabled:false,active:false,workspaceBytes:0,reason:"WebGPU required"};
            return {...unavailable,batching:{...unavailable,layoutReused:false,layoutBytes:0}};
        }
// @end
        return this.device.visibility?.stats()??{enabled:false,active:false,workspaceBytes:0,reason:"WebGPU required"};
    }
// @end
// @if microtriangles
    setMicroTriangles(enabled=true){
        this.assertActive();
        if(typeof enabled!=="boolean")throw new TypeError("Expected a boolean microtriangle mode.");
        this.device.visibility?.micro?.setEnabled(enabled);
    }
    microTriangleStats(){
        this.assertActive();
        const visibility=this.device.visibility;
        return visibility?.micro?.stats()??{enabled:false,active:false,workspaceBytes:0,
            reason:visibility?"Cutout materials require hardware coverage":"WebGPU required"};
    }
    async readMicroTriangles(){
        this.assertActive();
        return this.device.visibility?.micro?.read()??null;
    }
// @end
    setGeometryBudget(options){
        this.virtual.configure(options);
// @if geometry_feedback
        this.device.geometryJobs?.invalidatePlans();
// @end
    }
    setGeometryMode(enabled,colors=false,flush=false){
        this.virtual.mode(enabled,colors,flush);
// @if geometry_feedback
        if(!enabled||flush)this.device.geometryJobs?.invalidatePlans();
// @end
    }
// @end
// @if texture_stream
// @if jobs
    async mountTexture(source,options){return this.texturePages.mount(this.jobs.source(source),options);}
// @else
    mountTexture(source,options){return this.texturePages.mount(source,options);}
// @end
    textureStats(){return this.texturePages.stats();}
    setTextureBudget(options){return this.texturePages.configure(options);}
// @end
// @if partition
// @if jobs
    async mountPartition(source){return this.partition.mount(this.jobs.source(source));}
// @else
    mountPartition(source){return this.partition.mount(source);}
// @end
    partitionStats(){return this.partition.stats();}
    setPartitionBudget(options){return this.partition.configure(options);}
    editCell(cell,local,opts){return this.partition.edit(cell,local,opts);}
    savePartition(){return this.partition.save();}
    restorePartition(bytes){return this.partition.restore(bytes);}
    findCell(x,z){return this.partition.find(x,z);}
// @end
// @if jobs
// @if delivery
    deliverySource(input,options){this.assertActive();return this.delivery.source(input,options);}
    validateDelivery(input,index,signal){this.assertActive();return this.delivery.verify(input,index,signal);}
    deliveryStats(){this.assertActive();return this.delivery.stats();}
    setDeliveryBudget(options){this.assertActive();this.delivery.configure(options);}
// @end
    jobStats(){this.assertActive();return this.jobs.stats();}
// @end
// @if profiling
// @if wgsl
    pipelineStats(){
        this.assertActive();
        return this.device.library?.report()??null;
    }
// @end
    startProfile(options) {
        this.assertActive();
        if(this.profiler)throw new Error("Already profiling.");
        this.profiler=new GameProfiler(this,options);
    }
    profileReport(){this.assertActive();return this.profiler?.report()??null;}
    stopProfile(){
        this.assertActive();
        const result=this.profiler?.stop()??null;
        this.profiler=null;
        return result;
    }
// @end
    resources(){
// @if webgpu
        const d=this.device??{programs:[],targets:[],textures:[],meshes:[]};
// @else
        const d=this.device;
// @end
        const count=entries=>entries.reduce((n,x)=>n+Number(Boolean(x)),0);
        return Object.freeze({modules:this.modules,programs:count(d.programs),targets:count(d.targets),
            textureArrays:count(d.textures.slice(0,4)),meshes:count(d.meshes),
            wasmMemoryBytes:this.api?.memory.buffer.byteLength??0});
    }
    dispose(){
        if(this.disposed)return;
// @if city_stream
        this.city?.reset();
// @end
// @if audio
        for(const output of this.outputs)output.dispose();
// @end
// @if virtual_geometry
        this.virtual.reset();
// @end
// @if partition
        this.partition.reset();
// @end
// @if texture_stream
        this.texturePages.reset();
// @end
// @if jobs
// @if delivery
        this.delivery?.close();
// @end
        this.jobs.close();
// @end
// @if profiling
        this.profiler?.dispose();
        this.profiler=null;
// @end
// @if webgpu
// @if triangle_trace
        this.device?.rayMesh?.dispose();
// @end
        this.device?.dispose();
// @else
        this.device.dispose();
// @end
        this.api=null;
        this.actors=[];
        this.disposed=true;
    }
    createActor(kind,position=[0,0,0]){
        if(!Number.isInteger(kind)||kind<0||kind>355||(kind>22&&kind<100)){
            throw new RangeError("Unknown actor kind");
        }
        if((kind>=5&&kind<=7)&&!this.modules.includes("scans"))throw new Error("This rock requires the scans module.");
        if([8,18,19].includes(kind)&&!this.modules.includes("flora"))throw new Error("This plant requires the flora module.");
        if(position.length!==3||!Array.from(position).every(Number.isFinite))throw new Error("Invalid actor position.");
        this.api.make_actor(kind);
        const row=Array.from(this.buffer().subarray(0,32));
        row[0]=1+this.actors.reduce((max,a)=>Math.max(max,a[0]),0);
        row.splice(3,3,...position);
        if(kind>=100)row.splice(12,3,1,1,1);
        return row;
    }
    addActor(row){
        if(row.length!==32||!row.every(Number.isFinite))throw new Error("Invalid actor data.");
        this.actors.push(row);
        return row[0];
    }
// @if levels
    copyBytes(data) {
        const buffer=this.buffer(Math.max(256,Math.ceil(data.length/4)));
        new Uint8Array(buffer.buffer,buffer.byteOffset,data.length).set(data);
    }
// @end
// @if worlds
    preset(index){
// @if city_stream
        this.city.reset();
// @end
// @if virtual_geometry
        this.virtual.reset();
// @end
// @if partition
        this.partition.reset();
// @end
// @if texture_stream
        this.texturePages.reset();
// @end
        this.api.preset(index);
        this.readScene();
    }
// @end
    buffer(n=256) {
        const ptr=this.api.transfer(n);
        if (!ptr) throw new Error("Scene data exceeds the transfer buffer.");
        return new Float32Array(this.api.memory.buffer,ptr,n);
    }
    readScene() {
// @if triangle_trace
        if(this.traceStats().source)this.setTraceGeometry(null);
// @end
        const count=this.api.read_scene();
        const values=this.buffer(46+32*count);
        this.settings=Array.from(values.subarray(0,40));
        this.camera=Array.from(values.subarray(40,46));
        this.actors=Array.from({length:count},(_,i)=>Array.from(values.subarray(46+i*32,78+i*32)));
        this.reset=true;
    }
// @if instancing
// @if virtual_geometry
    mountDetailGeometry(slot,input) {
// @if jobs
        input=this.jobs.source(input);
// @end
        return this.virtual.mount(slot,input,this.api.vg_mount_detail);
    }
// @end
    mountDetail(first,tier,bytes) {
// @if city_stream
        this.city.requireFree();
// @end
        this.assertActive();
        if(!(bytes instanceof Uint8Array)||!Number.isInteger(first)||first<0||first>=256||
            (tier!==1&&tier!==2)||!bytes.length||bytes.length>67108864)
            throw new RangeError("Invalid detail level.");
        const buf=this.buffer(Math.ceil(bytes.length/4));
        new Uint8Array(buf.buffer,buf.byteOffset,bytes.length).set(bytes);
        if(!this.api.load_detail(first,tier,bytes.length)) throw new Error("Missing model or invalid detail level.");
        this.reset=true;
    }
    mountInstances(rows) {
// @if city_stream
        this.city.requireFree();
// @end
        this.assertActive();
        if(!(rows instanceof Float32Array)||rows.length%16||rows.length>262144*16)
            throw new RangeError("Expected 16 floats per instance.");
        this.buffer(Math.max(256,rows.length)).set(rows);
        if(!this.api.set_instances(rows.length)) throw new Error("Invalid placement or mesh slot.");
        this.reset=true;
    }
// @end
    updateSettings() {
        this.buffer().set(this.settings);
        if (!this.api.settings()) throw new Error("Invalid world settings.");
    }
    updateActors() {
        const values=this.buffer(Math.max(256,this.actors.length*32));
        this.actors.forEach((a,i)=>values.set(a,i*32));
        if (!this.api.set_actors(this.actors.length)) throw new Error("Invalid actor data.");
    }
    resize() {
        const w=Math.min(4096,Math.round(this.canvas.clientWidth*devicePixelRatio));
        const h=Math.min(4096,Math.round(this.canvas.clientHeight*devicePixelRatio));
        if (w && h && (this.canvas.width!==w || this.canvas.height!==h)) {
            this.canvas.width=w;
            this.canvas.height=h;
            this.reset=true;
        }
    }
// @if gameplay
    setReducedMotion(active) {
        this.assertActive();
        if(typeof active!=="boolean")throw new TypeError("Expected a boolean.");
        this.api.reduced_motion(active);
    }
    play(mode) {
        this.api.play(mode);
        this.stats.set(this.buffer().subarray(0,64));
        this.input.fill(0);
        this.input[3]=this.stats[11];
        this.input[4]=this.stats[12];
        this.reset=true;
// @if chaos
        if(this.chaos && mode!==3 && mode!==4)this.chaos.start(mode);
// @end
    }
// @end
// @if checkpoint
    #checkpoint(input,restore){
        this.assertActive();
        let data=input instanceof ArrayBuffer ? new Uint8Array(input) : input;
        const max=restore?33554432:1048576;
        if(!(data instanceof Uint8Array)||data.length>max)
            throw new RangeError(restore?"Expected a checkpoint up to 32 MiB.":"Expected user data up to 1 MiB.");
        const api=this.api;
        if(data.buffer===api.memory.buffer)data=new Uint8Array(data);
        try{
            const ptr=api.cp_buffer(data.length);
            if(!ptr)throw new Error("Cannot reserve checkpoint data.");
            new Uint8Array(api.memory.buffer,ptr,data.length).set(data);
            const size=api.cp_apply(restore);
            const out=api.cp_buffer(Math.abs(size));
            const bytes=new Uint8Array(api.memory.buffer,out,Math.abs(size));
            if(size<0)throw new Error(new TextDecoder().decode(bytes));
            return bytes.slice();
        }finally{
            api.cp_clear();
        }
    }
    saveCheckpoint(userData=new Uint8Array()){
        return this.#checkpoint(userData,false);
    }
    loadCheckpoint(data){
        const userData=this.#checkpoint(data,true);
        this.stats.set(this.buffer().subarray(0,64));
        this.input.fill(0);
        this.input[3]=this.stats[11];
        this.input[4]=this.stats[12];
        this.replay=null;
        this.fov=0;
        this.reset=true;
        this.partition.pump();
        return userData;
    }
// @end
// @if probes
    setProbe(enabled){
        this.assertActive();
        if(typeof enabled!=="boolean")throw new TypeError("Expected a boolean.");
        this.api.set_probe(+enabled);
    }
    probeStats(){
        this.assertActive();
        this.api.probe_stats();
        const [active,side,faces,triangles,x,y,z]=this.buffer();
        return {active:!!active,side,faces,triangles,origin:[x,y,z]};
    }
// @end
// @if contact_shadows
    setContactMode(mode) {
        this.assertActive();
        if(mode!=="integrated"&&mode!=="legacy")throw new RangeError("Expected integrated or legacy contact shading.");
        this.api.contact_mode(+(mode==="integrated"));
    }
    setContactPatches(patches) {
        this.assertActive();
        if(!Array.isArray(patches)||patches.length>64)throw new RangeError("Expected up to 64 contact patches.");
        const b=this.buffer(Math.max(256,patches.length*9));
        let offset=0;
        for(const patch of patches){
            const {point,halfSize,yaw=0,feather=0.04,strength=0.86,roundness=0}=patch??{};
            if(!point||point.length!==3||!halfSize||halfSize.length!==2)
                throw new TypeError("Expected a patch point and two half extents.");
            const row=[...point,...halfSize,yaw,feather,strength,roundness];
            if(row.length!==9||!row.every(Number.isFinite))throw new RangeError("Invalid contact patch.");
            b.set(row,offset);
            offset+=9;
        }
        if(!this.api.contact_patches(patches.length))throw new RangeError("Invalid contact patch.");
    }
    contactStats(){
        this.assertActive();
        this.api.contact_stats();
        const [marked,submitted,rejected,distant,offscreen,overflow,active,slots,integrated,enabled]=this.buffer();
        return {marked,submitted,rejected,distant,offscreen,overflow,active,slots,
            mode:integrated?"integrated":"legacy",enabled:!!enabled};
    }
    setContactShadows(enabled){
        this.assertActive();
        if(typeof enabled!=="boolean")throw new TypeError("Expected a boolean.");
        this.api.set_contact_shadows(+enabled);
    }
// @end
// @if storm_sky
    setLightning(strike) {
        this.assertActive();
        if(strike===null){this.api.set_lightning(0,0,0);return;}
        if(!strike||typeof strike!=="object"||Array.isArray(strike))
            throw new TypeError("Expected a lightning sample or null.");
        const {azimuth,age,strength=1}=strike;
        if(![azimuth,age,strength].every(Number.isFinite)||age<0||strength<0||strength>1)
            throw new RangeError("Use finite azimuth degrees, a nonnegative age and strength in 0–1.");
        this.api.set_lightning(azimuth%360,age,strength);
    }
// @end
// @if weather
    setWeather(conditions,seconds=0) {
        this.assertActive();
        if(conditions===null){this.api.weather_control(0,0);return;}
        if(!conditions||typeof conditions!=="object"||!Number.isFinite(seconds)||seconds<0)
            throw new RangeError("Expected weather conditions and a nonnegative duration.");
        const {rain,wetness,clouds,mist,wind}={...this.weatherState(),...conditions};
        const levels=[rain,wetness,clouds,mist];
        if(!levels.every(x=>Number.isFinite(x)&&x>=0&&x<=1)||
           !Array.isArray(wind)||wind.length!==2||!wind.every(x=>Number.isFinite(x)&&Math.abs(x)<=32))
            throw new RangeError("Use weather levels in 0–1 and [windX, windZ] in −32…32 m/s.");
        this.buffer().set([...levels,...wind]);
        this.api.weather_control(1,seconds);
    }
    weatherState(){
        this.assertActive();
        this.api.weather_state();
        const [rain,wetness,clouds,mist,x,z]=this.buffer();
        return {rain,wetness,clouds,mist,wind:[x,z]};
    }
// @end
    draw(dt) {
        this.assertActive();
// @if city_stream
        this.city.tick(dt);
// @end
// @if profiling
        const profiler=this.profiler;
        profiler?.begin();
        try {
// @end
// @if shadow_feedback
        this.device.shadowFeedback?.apply(this);
// @end
// @if hierarchical_reflections
        this.device.reflectionDepth?.mode(this.quality,this.debug);
// @end
        const b=this.buffer();
        b.set([this.canvas.width*this.resolution,this.canvas.height*this.resolution,this.quality,
            this.debug,this.selected,Number(this.grid),Number(this.taa),...this.cursor,...this.camera,Number(this.reset)]);
        b.set(this.input,18);
        b[29]=Number(this.replay!==null);
        b[30]=this.replay||0;
        b[31]=this.fov;
        this.input.fill(0,6);
// @if geometry_feedback
        if(this.reset)this.device.geometryJobs?.invalidatePlans(true);
// @end
        const start=performance.now();
        const ptr=this.api.frame(dt);
        this.cpuMs=performance.now()-start;
        this.stats.set(new Float32Array(this.api.memory.buffer,ptr,64));
// @if stream_budget
        if(this.streamFirstUseful===undefined&&this.stats[4]>0)
            this.streamFirstUseful=performance.now()-this.streamOpened;
// @end
// @if render_graph
        // Every pruned screen pass would have issued one full-screen draw.
        const skipped=this.device.renderGraph?.pruned??0;
        this.stats[0]-=skipped;
        // Rust already counts primary geometry as one logical pass.
        this.stats[5]-=skipped+(this.device.renderGraph?.prefix?.mergedAtlas??0);
// @end
// @if virtual_geometry
        this.virtual.service();
// @end
// @if partition
        this.partition.pump();
// @end
// @if texture_stream
        this.texturePages.pump();
// @end
// @if delivery
        this.delivery.frame(this.camera);
// @end
// @if gameplay
        if(this.stats[63]&&this.api.waypoint())this.waypoint.set(this.buffer().subarray(0,4));
        if(this.stats[15]){
            this.input[3]=this.stats[11];
            this.input[4]=this.stats[12];
        }
// @end
        this.reset=false;
// @if profiling
        profiler?.sample();
        }finally{profiler?.end();}
// @end
    }
}
