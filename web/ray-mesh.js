// A snapshot is acquired synchronously, including on the first asynchronous
// pipeline compilation. Replacing the level cannot redirect a pending query.
class TraceMesh {
    constructor(gpu){
        this.gpu=gpu;
        this.setTree(new Float32Array(4));
    }
    upload(label,data){
        const buffer=this.gpu.createBuffer({label,size:data.byteLength,
            usage:GPUBufferUsage.STORAGE,mappedAtCreation:true});
        try{
            new Float32Array(buffer.getMappedRange()).set(data);
            buffer.unmap();
            return buffer;
        }catch(error){buffer.destroy();throw error;}
    }
    release(snapshot){
        if(--snapshot.refs===0)snapshot.buffer?.destroy();
    }
    setTree(tree){
        const next={refs:1};
        if(this.gpu)next.buffer=this.upload("Triangle hierarchy",tree);
        else next.data=tree.slice();
        if(this.current)this.release(this.current);
        this.current=next;
        this.stats=Object.freeze({backend:this.gpu?"webgpu":"wasm",nodes:tree[0],
            triangles:tree[1],source:tree[2],bytes:tree.byteLength});
    }
    install(engine,records){
        if(records!==null&&(!(records instanceof Float32Array)||records.length%16||records.length>524288*16))
            throw new RangeError("Expected up to 524288 triangle records of 16 floats each.");
        const api=engine.api;
        if(!records?.length)this.setTree(new Float32Array(4));
        else{
            if(records.buffer===api.memory.buffer)records=records.slice();
            try{
                engine.buffer(records.length).set(records);
                const length=api.trace_mesh_build(records.length);
                if(!length)throw new RangeError("Invalid trace geometry or mesh build failed.");
                this.setTree(engine.buffer(length));
            }finally{api.trace_mesh_release();}
        }
// @if surface_cache
        if(this.gpu){
            // Lighting bind groups hold the previous table, even on a clear.
            engine.device.bindings=Object.create(null);
            api.trace_mesh_lighting(this.stats.triangles?1:0);
        }
// @end
        return this.stats;
    }
    async compile(){
        const module=this.gpu.createShaderModule({label:"Trace mesh",code:TRACE_MESH+TRACE_QUERY});
        const info=await module.getCompilationInfo();
        const errors=info.messages.filter(m=>m.type==="error");
        if(errors.length)throw new Error(errors.map(m=>m.lineNum+" "+m.message).join("\n"));
        return this.gpu.createComputePipelineAsync({label:"Trace mesh",layout:"auto",
            compute:{module,entryPoint:"meshQuery"}});
    }
    async trace(engine,rays){
        if(!(rays instanceof Float32Array)||rays.length%8||rays.length>131072*8)
            throw new RangeError("Expected up to 131072 rays of 8 floats each.");
        const count=rays.length/8;
        if(!count)return new Float32Array(0);
        for(let i=0;i<rays.length;i+=8){
            for(let j=i;j<i+8;j++)if(!Number.isFinite(rays[j]))
                throw new RangeError("Non-finite ray.");
            const x=rays[i+4],y=rays[i+5],z=rays[i+6];
            if(x*x+y*y+z*z<=1e-16||rays[i+3]<0||rays[i+3]>=rays[i+7])
                throw new RangeError("Invalid ray direction or interval.");
        }
        const {gpu,current}=this,api=engine.api;
        if(!gpu){
            if(rays.buffer===api.memory.buffer)rays=rays.slice();
            const tree=current.data;
            try{
                const data=engine.buffer(tree.length+rays.length);
                data.set(tree);
                data.set(rays,tree.length);
                const length=api.trace_mesh_batch(tree.length,count);
                if(length!==count*12)throw new Error("Ray batch failed.");
                return engine.buffer(length).slice();
            }finally{api.trace_mesh_release();}
        }
        current.refs++;
        let input,output,read;
        try{
            input=this.upload("Mesh rays",rays);
            const pipe=await (this.pipeline??=this.compile());
            engine.assertActive();
            const size=count*48;
            output=gpu.createBuffer({label:"Mesh hits",size,
                usage:GPUBufferUsage.STORAGE|GPUBufferUsage.COPY_SRC});
            read=gpu.createBuffer({label:"Mesh readback",size,
                usage:GPUBufferUsage.MAP_READ|GPUBufferUsage.COPY_DST});
            const group=gpu.createBindGroup({layout:pipe.getBindGroupLayout(0),entries:[
                {binding:121,resource:{buffer:current.buffer}},
                {binding:0,resource:{buffer:input}},
                {binding:1,resource:{buffer:output}}
            ]});
            const commands=gpu.createCommandEncoder();
            const pass=commands.beginComputePass();
            pass.setPipeline(pipe);
            pass.setBindGroup(0,group);
            pass.dispatchWorkgroups(Math.ceil(count/64));
            pass.end();
            commands.copyBufferToBuffer(output,0,read,0,size);
            gpu.queue.submit([commands.finish()]);
            await read.mapAsync(GPUMapMode.READ);
            engine.assertActive();
            if(engine.device.error)throw engine.device.error;
            return new Float32Array(read.getMappedRange()).slice();
        }finally{
            read?.destroy();
            input?.destroy();
            output?.destroy();
            this.release(current);
        }
    }
    dispose(){
        if(this.current)this.release(this.current);
        this.current=null;
        this.pipeline=null;
    }
}
