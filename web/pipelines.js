// One library per GPUDevice. Pipelines with auto layouts and bind groups
// cannot be shared across devices. The descriptor label is diagnostic only.
class PipelineLibrary {
    constructor(gpu){
        this.gpu=gpu;
        this.entries=new Map();
        this.ids=new WeakMap();
        this.next=0;
// @if profiling
        this.compiles=[];
        this.shaders=[];
        this.hits=0;
// @end
    }
    key({label,...descriptor}){
        // Keep array order, attachment state, constants and vertex layouts.
        // GPU handles are opaque and would otherwise all serialize as {}.
        return JSON.stringify(descriptor,(name,v)=>{
            if(typeof v==="number"&&!Number.isFinite(v))throw new TypeError("Non-finite pipeline state.");
            if(v===null||typeof v!=="object")return v;
            if(name==="module"||name==="layout"){
                if(!this.ids.has(v))this.ids.set(v,++this.next);
                return this.ids.get(v);
            }
            if(Array.isArray(v))return v;
            const out=Object.create(null);
            for(const k of Object.keys(v).sort())out[k]=v[k];
            return out;
        });
    }
    request(descriptor,sync=false){
        const key=this.key(descriptor);
        const hit=this.entries.get(key);
        if(hit){
            if(sync&&!hit.value)throw new Error("Wait for pending WebGPU pipeline preparation.");
// @if profiling
            this.hits++;
// @end
            return sync?hit.value:hit.ready;
        }
        const item={};
        const kind=descriptor.compute?"Compute":"Render";
// @if profiling
        const start=performance.now();
        const row={id:this.compiles.length+1,label:descriptor.label,kind,sync,ms:null};
        this.compiles.push(row);
// @end
        const finish=value=>{
// @if profiling
            row.ms=performance.now()-start;
// @end
            return item.value=value;
        };
        const value=this.gpu["create"+kind+"Pipeline"+(sync?"":"Async")](descriptor);
        item.ready=sync?Promise.resolve(finish(value)):value.then(finish,error=>{
            this.entries.delete(key);
            throw error;
        });
        this.entries.set(key,item);
        return sync?item.value:item.ready;
    }
// @if profiling
    report(){
        return {cached:this.entries.size,hits:this.hits,shaders:this.shaders.map(s=>({...s})),
            pipelines:this.compiles.map(p=>({...p}))};
    }
// @end
}
