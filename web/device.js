// A WebGL 2 host for the renderer in src/render.rs. Numeric handles belong to Rust.
class WebDevice {
    constructor(canvas) {
        this.canvas = canvas;
        const gl = canvas.getContext("webgl2", {
            antialias: false, depth: false, alpha: false, stencil: false,
            powerPreference: "high-performance", preserveDrawingBuffer: false
        });
        if (!gl) throw new Error("WebGL 2 is unavailable. Enable graphics acceleration in the browser and reload.");
        this.gl = gl;
        this.hdr = !!gl.getExtension("EXT_color_buffer_float");
        this.timer = gl.getExtension("EXT_disjoint_timer_query_webgl2");
// @if textures
        this.aniso = gl.getExtension("EXT_texture_filter_anisotropic");
// @end
// @if surfaces
        this.aniso ??= gl.getExtension("EXT_texture_filter_anisotropic");
// @end
        const debug = gl.getExtension("WEBGL_debug_renderer_info");
        this.name = debug ? gl.getParameter(debug.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER);
        this.textures = [];
        this.programs = [];
        this.targets = [];
        this.meshes = [];
        this.globals = gl.createBuffer();
        this.instances = gl.createBuffer();
        this.vertexless = gl.createVertexArray();
        this.decoder = new TextDecoder();
        this.queries = [];
        this.gpuMs = null;
        this.lastTimer = 0;
        this.query = null;
        this.instanceBytes = 0;
        this.globalBytes = 0;
        this.imports = {};
// @if card_occluders
        this.cardBoxes=gl.createBuffer();
        this.imports.card_boxes=(ptr,size)=>{
            gl.bindBuffer(gl.UNIFORM_BUFFER,this.cardBoxes);
            gl.bufferData(gl.UNIFORM_BUFFER,this.bytes(ptr,size),gl.DYNAMIC_DRAW);
            gl.bindBufferBase(gl.UNIFORM_BUFFER,1,this.cardBoxes);
        };
// @end
// @if card_guides
        this.cardGuides=gl.createBuffer();
        this.imports.card_guides=(ptr,size)=>{
            gl.bindBuffer(gl.UNIFORM_BUFFER,this.cardGuides);
            gl.bufferData(gl.UNIFORM_BUFFER,this.bytes(ptr,size),gl.DYNAMIC_DRAW);
            gl.bindBufferBase(gl.UNIFORM_BUFFER,2,this.cardGuides);
        };
// @end
        for (const name of ["program","mesh","release","target","submit","pass","draws","finish"]) {
            this.imports[name] = this[name].bind(this);
        }
// @if texture_stream
        this.imports.tile_field=this.tile_field.bind(this);
// @if material_tiles
        // Core WebGL2 offers no guaranteed BC3 array texture format.
        this.imports.tile_bc3=()=>0;
        this.imports.tile_field_bc3=()=>{throw new Error("BC3 unavailable.");};
// @end
        this.imports.tile_upload=this.tile_upload.bind(this);
// @end
// @if rgba_upload
        this.uploadSizes=[];
        this.imports.upload_rgba8=this.upload_rgba8.bind(this);
// @end
// @if texture_limit
        this.imports.max_texture_size=()=>gl.getParameter(gl.MAX_TEXTURE_SIZE);
// @end
    }

    bytes(offset, length) { return new Uint8Array(this.memory.buffer, offset, length); }
    program(id, vs, vsLength, fs, fsLength) {
        const gl = this.gl;
        const prefix = "#version 300 es\nprecision highp float;\nprecision highp int;\nprecision highp sampler2D;\nprecision highp sampler2DArray;\nprecision highp sampler2DShadow;\n";
        const handle = gl.createProgram();
        const shaders = [];
        for (const [type, start, length] of [[gl.VERTEX_SHADER,vs,vsLength],[gl.FRAGMENT_SHADER,fs,fsLength]]) {
            const shader = gl.createShader(type);
            const source = prefix +
// @if surfaces
                "#define SC_SURFACES\n" +
// @if landscapes
                "#define SC_LANDSCAPES\n" +
// @end
// @end
                this.decoder.decode(this.bytes(start,length));
            gl.shaderSource(shader,source);
            gl.compileShader(shader);
            gl.attachShader(handle,shader);
            shaders.push(shader);
        }
        gl.linkProgram(handle);
        this.programs[id] = {handle,shaders};
    }

    linkPrograms() {
        const gl = this.gl;
        for (const [id,p] of this.programs.entries()) {
            if (!p || p.samplers) continue;
            const handle = p.handle;
            if (!gl.getProgramParameter(handle,gl.LINK_STATUS)) {
                let error = gl.getProgramInfoLog(handle);
                for (const shader of p.shaders) {
                    const log = gl.getShaderInfoLog(shader);
                    if (log) error += "\n" + log;
                }
                throw new Error("Shader pass " + id + " failed to link.\n" + error);
            }
            for (const shader of p.shaders) {
                gl.detachShader(handle,shader);
                gl.deleteShader(shader);
            }
            p.shaders.length=0;
            gl.useProgram(handle);
            const block = gl.getUniformBlockIndex(handle,"Globals");
            if (block !== gl.INVALID_INDEX) gl.uniformBlockBinding(handle,block,0);
// @if card_occluders
            const boxes=gl.getUniformBlockIndex(handle,"CardBoxes");
            if(boxes!==gl.INVALID_INDEX)gl.uniformBlockBinding(handle,boxes,1);
// @end
// @if card_guides
            const guides=gl.getUniformBlockIndex(handle,"CardGuides");
            if(guides!==gl.INVALID_INDEX)gl.uniformBlockBinding(handle,guides,2);
// @end
            p.param = gl.getUniformLocation(handle,"uPass");
            p.samplers = [];
            let lastSlot=31;
// @if layer_target
            lastSlot=42;
// @end
// @if rect_lights
            lastSlot=43;
// @end
// @if reflection_maps
            lastSlot=44;
// @end
// @if transmission
            lastSlot=45;
// @end
// @if exposure
            lastSlot=48;
// @end
// @if surface_cache
            lastSlot=58;
// @end
// @if radiosity
            lastSlot=59;
// @end
// @if horizon_ao
            lastSlot=62;
// @end
            for (let slot = 0; slot <= lastSlot; slot++) {
                const loc = gl.getUniformLocation(handle,"t"+slot);
                if (loc === null) continue;
                gl.uniform1i(loc,p.samplers.length);
                p.samplers.push(slot);
            }
        }
    }

// @if array
    array(slot, width, height, layers, repeat) {
        const gl = this.gl;
        const type = gl.TEXTURE_2D_ARRAY;
        const texture = gl.createTexture();
        this.textures[slot] = texture;
        gl.bindTexture(type, texture);
        const mipCount = 1+Math.floor(Math.log2(Math.max(width,height)));
        gl.texStorage3D(type,mipCount,gl.RGBA8,width,height,layers.length);
        gl.pixelStorei(gl.UNPACK_COLORSPACE_CONVERSION_WEBGL,gl.NONE);
        for (const [index,layer] of layers.entries()) {
            gl.texSubImage3D(type,0,0,0,index,width,height,1,gl.RGBA,gl.UNSIGNED_BYTE,layer);
        }
        gl.texParameteri(type,gl.TEXTURE_WRAP_S,repeat || slot===2 ? gl.REPEAT : gl.CLAMP_TO_EDGE);
        gl.texParameteri(type,gl.TEXTURE_WRAP_T,repeat ? gl.REPEAT : gl.CLAMP_TO_EDGE);
        gl.texParameteri(type,gl.TEXTURE_MIN_FILTER,gl.LINEAR_MIPMAP_LINEAR);
        gl.texParameteri(type,gl.TEXTURE_MAG_FILTER,gl.LINEAR);
        if (this.aniso && slot<2) gl.texParameterf(type,this.aniso.TEXTURE_MAX_ANISOTROPY_EXT,4);
        gl.generateMipmap(type);
    }

// @end
// @if webp
    async loadTextures(pack) {
        const decode = async name => createImageBitmap(new Blob([decodeBytes(pack[name])],{type:"image/webp"}),
            {premultiplyAlpha:"none", colorSpaceConversion:"none"});
        const upload=async ([slot,key,count]) => {
            if (this.disposed || !(key+0 in pack)) return;
            const results=await Promise.allSettled(Array.from({length:count},(_,i)=>decode(key+i)));
            const layers=results.filter(item=>item.status==="fulfilled").map(item=>item.value);
            try {
                const failure=results.find(item=>item.status==="rejected");
                if(failure)throw failure.reason;
                if(this.disposed)return;
                this.array(slot,layers[0].width,layers[0].height,layers,slot!==2);
            }finally{
                layers.forEach(layer=>layer.close());
            }
        };
        const arrays=[];
// @if textures
        const layers=Object.keys(pack).filter(k=>/^a[0-6]$/.test(k)).length;
        arrays.push([0,"a",layers],[1,"n",layers]);
// @end
// @if skies
        arrays.push([2,"sky",2]);
// @end
        if (typeof navigator!=="undefined" && (navigator.deviceMemory??4)<=4) {
            for(const a of arrays)await upload(a);
        } else {
            const results=await Promise.allSettled(arrays.map(upload));
            const failure=results.find(item=>item.status==="rejected");
            if(failure) throw failure.reason;
        }
    }

// @end
    mesh(id, vertices, bytes, indices, count) {
        const gl = this.gl;
        let item = this.meshes[id];
        if (!item) {
            item = {array:gl.createVertexArray(),vertex:gl.createBuffer(),index:gl.createBuffer(),first:-1};
            this.meshes[id] = item;
            gl.bindVertexArray(item.array);
            gl.bindBuffer(gl.ARRAY_BUFFER,item.vertex);
            let offset=0;
            for (const [loc,size] of [3,3,2,4].entries()) {
                gl.enableVertexAttribArray(loc);
                gl.vertexAttribPointer(loc,size,gl.FLOAT,false,48,offset);
                offset+=size*4;
            }
            gl.bindBuffer(gl.ARRAY_BUFFER,this.instances);
            for (let i=4;i<9;i++) {
                gl.enableVertexAttribArray(i);
                gl.vertexAttribDivisor(i,1);
            }
        }
        gl.bindVertexArray(item.array);
        gl.bindBuffer(gl.ARRAY_BUFFER,item.vertex);
        if (indices===0&&count===0) {
            gl.bufferData(gl.ARRAY_BUFFER,this.bytes(vertices,bytes),gl.DYNAMIC_DRAW);
            return;
        }
        gl.bufferData(gl.ARRAY_BUFFER,this.bytes(vertices,bytes),gl.STATIC_DRAW);
        gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER,item.index);
        gl.bufferData(gl.ELEMENT_ARRAY_BUFFER,this.bytes(indices,count*4),gl.STATIC_DRAW);
    }

    release(id) {
        const gl = this.gl;
        const item = this.meshes[id];
        if (!item) return;
        gl.deleteBuffer(item.vertex);
        gl.deleteBuffer(item.index);
        gl.deleteVertexArray(item.array);
        this.meshes[id] = null;
    }

// @if texture_stream
    tile_field(width,height,layers){
        const gl=this.gl, type=gl.TEXTURE_2D_ARRAY;
        if(this.textures[29])gl.deleteTexture(this.textures[29]);
        gl.bindTexture(type,this.textures[29]=gl.createTexture());
        gl.texStorage3D(type,1,gl.RGBA8,width,height,layers);
        gl.texParameteri(type,gl.TEXTURE_MIN_FILTER,gl.LINEAR);
        gl.texParameteri(type,gl.TEXTURE_MAG_FILTER,gl.LINEAR);
        gl.texParameteri(type,gl.TEXTURE_WRAP_S,gl.CLAMP_TO_EDGE);
        gl.texParameteri(type,gl.TEXTURE_WRAP_T,gl.CLAMP_TO_EDGE);
    }
    tile_upload(x,y,layer,data){
        const gl=this.gl, type=gl.TEXTURE_2D_ARRAY, edge=132;
        gl.bindTexture(type,this.textures[29]);
        gl.texSubImage3D(type,0,x,y,layer,edge,edge,1,gl.RGBA,gl.UNSIGNED_BYTE,this.bytes(data,edge*edge*4));
    }
// @end
// @if rgba_upload
    upload_rgba8(slot,width,height,data){
        const gl=this.gl, type=gl.TEXTURE_2D;
        const old=this.textures[slot];
        if(!old||this.uploadSizes[slot]?.width!==width||this.uploadSizes[slot]?.height!==height){
            if(old)gl.deleteTexture(old);
            const t=gl.createTexture();
            this.textures[slot]=t;
            gl.bindTexture(type,t);
            gl.texStorage2D(type,1,gl.RGBA8,width,height);
// @if reflection_maps
            const filter=slot===44?gl.LINEAR:gl.NEAREST;
// @else
            const filter=gl.NEAREST;
// @end
            gl.texParameteri(type,gl.TEXTURE_MIN_FILTER,filter);
            gl.texParameteri(type,gl.TEXTURE_MAG_FILTER,filter);
            gl.texParameteri(type,gl.TEXTURE_WRAP_S,gl.CLAMP_TO_EDGE);
            gl.texParameteri(type,gl.TEXTURE_WRAP_T,gl.CLAMP_TO_EDGE);
            this.uploadSizes[slot]={width,height};
        }else gl.bindTexture(type,old);
        gl.texSubImage2D(type,0,0,0,width,height,gl.RGBA,gl.UNSIGNED_BYTE,this.bytes(data,width*height*4));
    }
// @end
    target(id,width,height,format) {
        const gl=this.gl;
        const last=this.targets[id];
        if (last && last.width===width && last.height===height && last.format===format) return;
        const limit=gl.getParameter(gl.MAX_TEXTURE_SIZE);
        if(width>limit||height>limit)throw Object.assign(
            new Error("Render target "+id+" exceeds the WebGL 2 texture limit of "+limit+"."),{code:"limit"});
        const allocation=()=>Object.assign(new Error("Cannot allocate WebGL 2 target "+id+"."),{code:"memory"});
        const fbo=gl.createFramebuffer();
        if(!fbo)throw allocation();
        const target={width,height,format,fbo,slots:[]};
        const pending=[];
        gl.bindFramebuffer(gl.FRAMEBUFFER,fbo);
        const attach = (slot,place,internal,filter) => {
            const t=gl.createTexture();
            if(!t)throw allocation();
            pending.push(t);
            target.slots.push(slot);
            gl.bindTexture(gl.TEXTURE_2D,t);
            gl.texStorage2D(gl.TEXTURE_2D,1,internal,width,height);
            gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,filter);
            gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MAG_FILTER,filter);
            gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_WRAP_S,gl.CLAMP_TO_EDGE);
            gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_WRAP_T,gl.CLAMP_TO_EDGE);
            gl.framebufferTexture2D(gl.FRAMEBUFFER,place,gl.TEXTURE_2D,t,0);
        };
        try {
            if (format===3) {
                const channels=[gl.COLOR_ATTACHMENT0,gl.COLOR_ATTACHMENT1,gl.COLOR_ATTACHMENT2];
                channels.forEach((place,i)=>attach(id+i,place,gl.RGBA8,gl.NEAREST));
                attach(id+3,gl.DEPTH_ATTACHMENT,gl.DEPTH_COMPONENT24,gl.NEAREST);
// @if layer_target
                channels.push(gl.COLOR_ATTACHMENT3);
                attach(id===6?39:40,gl.COLOR_ATTACHMENT3,gl.RGBA8,gl.NEAREST);
// @end
                gl.drawBuffers(channels);
// @if probes
            } else if(format===5){
                attach(id,gl.COLOR_ATTACHMENT0,gl.RGBA8,gl.LINEAR);
                attach(id+1,gl.DEPTH_ATTACHMENT,gl.DEPTH_COMPONENT24,gl.NEAREST);
// @end
// @if rect_lights
            } else if(format===6){
                // Blocker search samples raw depths, unlike the sun's shadow sampler.
                attach(id,gl.DEPTH_ATTACHMENT,gl.DEPTH_COMPONENT24,gl.NEAREST);
                gl.drawBuffers([gl.NONE]);
                gl.readBuffer(gl.NONE);
// @end
            } else if (format===2) {
                attach(id,gl.DEPTH_ATTACHMENT,gl.DEPTH_COMPONENT24,gl.LINEAR);
                gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_COMPARE_MODE,gl.COMPARE_REF_TO_TEXTURE);
                gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_COMPARE_FUNC,gl.LEQUAL);
                gl.drawBuffers([gl.NONE]);
                gl.readBuffer(gl.NONE);
            } else {
                attach(id,gl.COLOR_ATTACHMENT0,this.hdr && format!==4 ? gl.RGBA16F : gl.RGBA8,gl.LINEAR);
            }
            const status=gl.checkFramebufferStatus(gl.FRAMEBUFFER);
            if(status!==gl.FRAMEBUFFER_COMPLETE){
                if(gl.getError()===gl.OUT_OF_MEMORY)throw allocation();
                throw Object.assign(new Error("Incomplete render target "+id+" ("+status+")"),{code:"limit"});
            }
        }catch(error){
            gl.deleteFramebuffer(fbo);
            for(const texture of pending)gl.deleteTexture(texture);
            throw error;
        }finally{gl.bindFramebuffer(gl.FRAMEBUFFER,null);}
        if(last){
            gl.deleteFramebuffer(last.fbo);
// @if transmission
            if(last.glassDepth)gl.deleteRenderbuffer(last.glassDepth);
// @end
            for(const slot of last.slots)gl.deleteTexture(this.textures[slot]);
        }
        this.targets[id]=target;
        target.slots.forEach((slot,i)=>this.textures[slot]=pending[i]);
    }

    pollTimers() {
        const gl=this.gl;
        if (!this.timer) return;
        const disjoint=gl.getParameter(this.timer.GPU_DISJOINT_EXT);
        while (this.queries.length) {
            const query=this.queries[0];
            if (!disjoint && !gl.getQueryParameter(query,gl.QUERY_RESULT_AVAILABLE)) break;
            if (!disjoint) this.gpuMs=gl.getQueryParameter(query,gl.QUERY_RESULT)*0.000001;
            gl.deleteQuery(query);
            this.queries.shift();
        }
    }

    submit(uniforms,bytes,data,instanceBytes) {
        const gl=this.gl;
        this.pollTimers();
        if (this.timer && this.queries.length<4 && performance.now()-this.lastTimer>146) {
            this.query=gl.createQuery();
            gl.beginQuery(this.timer.TIME_ELAPSED_EXT,this.query);
            this.lastTimer=performance.now();
        }
        gl.bindBuffer(gl.UNIFORM_BUFFER,this.globals);
        if (this.globalBytes!==bytes) {
            gl.bufferData(gl.UNIFORM_BUFFER,bytes,gl.DYNAMIC_DRAW);
            gl.bindBufferBase(gl.UNIFORM_BUFFER,0,this.globals);
            this.globalBytes=bytes;
        }
        gl.bufferSubData(gl.UNIFORM_BUFFER,0,this.bytes(uniforms,bytes));
        gl.bindBuffer(gl.ARRAY_BUFFER,this.instances);
        if (this.instanceBytes<instanceBytes) {
            this.instanceBytes=Math.max(65536,2**Math.ceil(Math.log2(instanceBytes)));
            gl.bufferData(gl.ARRAY_BUFFER,this.instanceBytes,gl.DYNAMIC_DRAW);
        }
        gl.bufferSubData(gl.ARRAY_BUFFER,0,this.bytes(data,instanceBytes));
    }

// @if transmission
    // Keep the opaque depth texture sampleable. Transparent layers share a
    // separate depth attachment and read the previous HDR image on t45.
    copyForGlass(target) {
        const gl=this.gl, copy=this.targets[45], {width,height}=target;
        if(!copy || copy.width!==width || copy.height!==height || copy===target)
            throw new Error("Missing or mismatched glass copy target.");
        if(!target.glassDepth){
            const depth=gl.createRenderbuffer();
            if(!depth)throw new Error("Cannot allocate glass depth.");
            gl.bindRenderbuffer(gl.RENDERBUFFER,depth);
            gl.renderbufferStorage(gl.RENDERBUFFER,gl.DEPTH_COMPONENT24,width,height);
            gl.framebufferRenderbuffer(gl.FRAMEBUFFER,gl.DEPTH_ATTACHMENT,gl.RENDERBUFFER,depth);
            gl.bindRenderbuffer(gl.RENDERBUFFER,null);
            if(gl.checkFramebufferStatus(gl.FRAMEBUFFER)!==gl.FRAMEBUFFER_COMPLETE){
                gl.deleteRenderbuffer(depth);
                throw new Error("Incomplete glass depth attachment.");
            }
            target.glassDepth=depth;
        }
        gl.disable(gl.SCISSOR_TEST);
        gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER,copy.fbo);
        gl.blitFramebuffer(0,0,width,height,0,0,width,height,gl.COLOR_BUFFER_BIT,gl.NEAREST);
        gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER,target.fbo);
    }
// @end

    pass(id,out,flags,x,y,z,w) {
        const gl=this.gl;
        const p=this.programs[id];
        const target=this.targets[out];
        gl.bindFramebuffer(gl.FRAMEBUFFER,target?.fbo || null);
// @if transmission
        if(flags&64){
            this.copyForGlass(target);
            flags|=2; // The first group clears depth only. PRESERVE keeps it.
        }
// @end
        gl.viewport(0,0,target?.width || this.canvas.width,target?.height || this.canvas.height);
// @if radiosity
        if(id===23)gl.viewport(0,y,target.width,z);
// @end
        gl.useProgram(p.handle);
        if (p.param!==null) gl.uniform4f(p.param,x,y,z,w);
        for (let unit=0;unit<p.samplers.length;unit++) {
            let slot=p.samplers[unit];
            if (slot===30) slot=x;
// @if radiosity
            if (slot===59) slot=x;
// @end
            if ((flags&4) && slot>=6 && slot<=9) slot+=16;
            gl.activeTexture(gl.TEXTURE0+unit);
// @if rect_lights
            if (out===43 && slot===43) {
                gl.bindTexture(gl.TEXTURE_2D,null);
                continue;
            }
// @end
// @if layer_target
            if ((flags&4) && slot===39) slot=40;
// @end
// @if surfaces
            const array=slot<4 || slot===29 || (slot>=33 && slot<=37) || slot===41 || slot===42;
// @else
            const array=slot<4 || slot===29;
// @end
            gl.bindTexture(array ? gl.TEXTURE_2D_ARRAY : gl.TEXTURE_2D,this.textures[slot]);
        }
        if (flags&1) {
            gl.enable(gl.DEPTH_TEST);
            gl.depthMask(true);
            gl.disable(gl.BLEND);
            gl.disable(gl.CULL_FACE);
// @if rect_lights
            if(out===43){
                // x is the light, y is the tile. The tile viewport also applies
                // to any subsequent geometry batch preserving this tile.
                const left=(y%4)*z,bottom=(y>>2)*z;
                gl.viewport(left,bottom,z,z);
                gl.enable(gl.SCISSOR_TEST);
                gl.scissor(left,bottom,z,z);
            }
// @end
            if(!(flags&16)){
// @if probes
                if(out===31){
                    const size=target.width/3,left=(x%3)*size,bottom=Math.floor(x/3)*size;
                    gl.viewport(left,bottom,size,size);
                    gl.enable(gl.SCISSOR_TEST);
                    gl.scissor(left,bottom,size,size);
                }
// @end
// @if shadow_pages
                if(out===27){
                    const tile=x-2, left=(tile%8)*w, bottom=(tile>>3)*w;
                    gl.viewport(left,bottom,w,w);
                    gl.enable(gl.SCISSOR_TEST);
                    gl.scissor(left,bottom,w,w);
                }
// @end
                gl.clearColor(0,0,0,0);
                gl.clear(gl.DEPTH_BUFFER_BIT | ((flags&2)?0:gl.COLOR_BUFFER_BIT));
// @if shadow_pages
                if(out===27)gl.disable(gl.SCISSOR_TEST);
// @end
// @if probes
                if(out===31)gl.disable(gl.SCISSOR_TEST);
// @end
            }
// @if rect_lights
            if(out===43)gl.disable(gl.SCISSOR_TEST);
// @end
        } else {
            gl.disable(gl.DEPTH_TEST);
            gl.bindVertexArray(this.vertexless);
            if(flags&32){
                gl.disable(gl.DITHER);
                gl.disable(gl.BLEND);
                gl.disable(gl.CULL_FACE);
                gl.clearColor(0,0,0,1);
                gl.clear(gl.COLOR_BUFFER_BIT);
                for(let i=0;i<z;i++)gl.drawArraysInstanced(gl.TRIANGLES,i*x*y,x,y);
                gl.clearColor(0,0,0,0);
                gl.enable(gl.DITHER);
            }else if(flags&8){
                gl.enable(gl.BLEND);
                gl.blendFuncSeparate(gl.ONE,gl.ONE,gl.ZERO,gl.ONE);
                gl.drawArrays(gl.TRIANGLES,0,x);
                gl.disable(gl.BLEND);
            }else{
                gl.drawArrays(gl.TRIANGLES,0,3);
            }
        }
    }

    draws(ptr,count) {
        const gl=this.gl;
        const data=new Uint32Array(this.memory.buffer,ptr,count*5);
        for (let i=0;i<data.length;i+=5) {
            const mesh=this.meshes[data[i]];
            gl.bindVertexArray(mesh.array);
            const first=data[i+1];
            if (mesh.first!==first) {
                for (let a=0;a<5;a++) gl.vertexAttribPointer(a+4,4,gl.FLOAT,false,80,first*80+a*16);
                mesh.first=first;
            }
            gl.drawElementsInstanced(gl.TRIANGLES,data[i+3],gl.UNSIGNED_INT,data[i+4]*4,data[i+2]);
        }
    }

    finish() {
        if (this.query) {
            this.gl.endQuery(this.timer.TIME_ELAPSED_EXT);
            this.queries.push(this.query);
            this.query=null;
        }
    }

    dispose(){
        if(this.disposed)return;
        this.finish();
        const gl=this.gl;
        gl.bindVertexArray(null);
        gl.bindFramebuffer(gl.FRAMEBUFFER,null);
        gl.useProgram(null);
        for(const query of this.queries)gl.deleteQuery(query);
        for(const item of this.programs)if(item){
            for(const shader of item.shaders)gl.deleteShader(shader);
            gl.deleteProgram(item.handle);
        }
        for(const target of this.targets)if(target)gl.deleteFramebuffer(target.fbo);
// @if transmission
        const depth=this.targets[19]?.glassDepth;
        if(depth)gl.deleteRenderbuffer(depth);
// @end
        for(const texture of this.textures)if(texture)gl.deleteTexture(texture);
        this.meshes.forEach((_,id)=>this.release(id));
        gl.deleteBuffer(this.globals);
// @if card_occluders
        gl.deleteBuffer(this.cardBoxes);
// @end
// @if card_guides
        gl.deleteBuffer(this.cardGuides);
// @end
        gl.deleteBuffer(this.instances);
        gl.deleteVertexArray(this.vertexless);
        this.programs.length=this.queries.length=this.targets.length=this.textures.length=this.meshes.length=0;
        this.memory=null;
        this.disposed=true;
    }

    pick(u,v) {
        const gl=this.gl;
        const t=this.targets[6];
        if (!t) return 0;
        gl.bindFramebuffer(gl.READ_FRAMEBUFFER,t.fbo);
        gl.readBuffer(gl.COLOR_ATTACHMENT2);
        const p=new Uint8Array(4);
        const x=Math.max(0,Math.min(t.width-1,Math.floor(t.width*u)));
        const y=Math.max(0,Math.min(t.height-1,Math.floor(t.height*(1-v))));
        gl.readPixels(x,y,1,1,gl.RGBA,gl.UNSIGNED_BYTE,p);
        gl.readBuffer(gl.COLOR_ATTACHMENT0);
        gl.bindFramebuffer(gl.READ_FRAMEBUFFER,null);
        return p[0]+256*p[1];
    }
}
