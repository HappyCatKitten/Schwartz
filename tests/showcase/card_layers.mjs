// Browser-side check loaded only by card_precision.py --layers.
window.inspectCardSamples=({d,gpu})=>{
    // Reconstruct opaque positions directly from depth with the inverse
    // jittered view-projection matrix. No lookup of the captured field here.
    async function visible(){
        const code=`
struct Frame { clip:mat4x4f, world:mat4x4f }
@group(0) @binding(0) var<uniform> g:Frame;
@group(0) @binding(1) var norm:texture_2d<f32>;
@group(0) @binding(2) var depth:texture_depth_2d;
@group(0) @binding(3) var<storage,read_write> output:array<vec4f>;
@compute @workgroup_size(8,8) fn main(@builtin(global_invocation_id) id:vec3u){
    let size=textureDimensions(depth);
    if(any(id.xy>=size)){return;}
    let pixel=vec2i(id.xy);
    let z=textureLoad(depth,pixel,0);
    let uv=(vec2f(pixel)+.5)/vec2f(size);
    let world=g.world*vec4f(uv*vec2f(2,-2)+vec2f(-1,1),z*2-1,1);
    let i=(id.x+id.y*size.x)*2u;
    output[i]=vec4f(world.xyz/world.w,z);
    output[i+1u]=textureLoad(norm,pixel,0);
}`;
        const pipeline=await gpu.createComputePipelineAsync({layout:"auto",
            compute:{module:gpu.createShaderModule({code}),entryPoint:"main"}});
        const {width:w,height:h}=d.textures[9].tex,size=w*h*32;
        const out=gpu.createBuffer({size,usage:GPUBufferUsage.STORAGE|GPUBufferUsage.COPY_SRC});
        const buffer=gpu.createBuffer({size,usage:GPUBufferUsage.MAP_READ|GPUBufferUsage.COPY_DST});
        try{
            const resources=[{buffer:d.globals},d.textures[7].view,d.textures[9].view,{buffer:out}];
            const group=gpu.createBindGroup({layout:pipeline.getBindGroupLayout(0),
                entries:resources.map((resource,binding)=>({binding,resource}))});
            const enc=gpu.createCommandEncoder(),pass=enc.beginComputePass();
            pass.setPipeline(pipeline);pass.setBindGroup(0,group);
            pass.dispatchWorkgroups(Math.ceil(w/8),Math.ceil(h/8));pass.end();
            enc.copyBufferToBuffer(out,0,buffer,0,size);gpu.queue.submit([enc.finish()]);
            await buffer.mapAsync(GPUMapMode.READ);
            return new Float32Array(buffer.getMappedRange().slice(0));
        }finally{buffer.destroy();out.destroy()}
    }
    function normal(u,v){
        const x=2*u-1,y=2*v-1,z=1-Math.abs(x)-Math.abs(y);
        const a=x+Math.min(0,z)*(x>=0?1:-1),b=y+Math.min(0,z)*(y>=0?1:-1);
        const length=Math.hypot(a,b,z);
        return [a/length,b/length,z/length];
    }
    function agreement(data,points,mask){
        const [nx,ny,nz,count]=new Uint32Array(data.buffer,8,4);
        const [x0,y0,z0,pitch]=new Float32Array(data.buffer,24,4);
        const cells=nx*ny*nz,padded=Math.ceil(count/512)*512;
        const field=new Uint32Array(data.buffer,64,cells);
        const index=64+Math.ceil(cells/2048)*8192,base=index+4*padded,norm=base+16*padded;
        let inside=0,matched=0,strict=0;
        function score(card,q,n){
            const k=data[index+4*card+3]&3,u=(k+1)%3,v=(k+2)%3;
            const ix=+(q[u]>=.5),iy=+(q[v]>=.5);
            const p=4*(2*(card%512)+2048*Math.floor(card/512)+ix+1024*iy);
            const alpha=data[base+p+3],area=data[norm+p+2]/255;
            if(!alpha||!area)return 0;
            const m=normal(data[norm+p]/255,data[norm+p+1]/255);
            const align=m[0]*n[0]+m[1]*n[1]+m[2]*n[2];
            const gap=Math.abs(m[k]*((alpha-1)/254-q[k])+
                m[u]*(.25+.5*ix-q[u])+m[v]*(.25+.5*iy-q[v]));
            if(align>=.85&&gap<=.08&&area>.2)return 2;
            return +(align>=.65&&gap<=.2);
        }
        for(let i=0;i<points.length;i+=8){
            const x=(points[i]-x0)/pitch,y=(points[i+1]-y0)/pitch,z=(points[i+2]-z0)/pitch;
            if(points[i+3]>=.999999||!(x>=0&&x<nx&&y>=0&&y<ny&&z>=0&&z<nz))continue;
            inside++;
            const word=field[Math.floor(x)+nx*(Math.floor(z)+nz*Math.floor(y))];
            const card=(word&0xfffff)-1;
            if(card<0)continue;
            const q=[x%1,y%1,z%1],n=normal(points[i+4],points[i+5]);
            let best=score(card,q,n);
            if(word&0x800000){
                const rank=(data[index+4*card+3]>>2)*2048+((word>>20)&7)*256+(word>>>24);
                best=Math.max(best,score(count-1-rank,q,n));
            }
            if(mask)mask[i/8]=best;
            matched+=best>=1;strict+=best===2;
        }
        return {inside,matched,strict};
    }

    return {visible,agreement};
};

window.compareLayers=async({e,d,gpu,film,check,file,read,stats,emission})=>{
    const result={adapter:d.name};

    const {visible,agreement}=window.inspectCardSamples({d,gpu});
    e.setRadiosity(0,4194304);
    e.api.rewind_effects();e.reset=true;
    for(let i=0;i<8;i++)film.draw(0);
    const points=await visible();
    for(const name of ["precise","capped","full"]){
        const data=await file(name+".bin");
        const row=result[name]=agreement(data,points);
        e.setSurfaceCache(data);e.configureSurfaceCache({emission});
        e.setRadiosity(4,4194304);
        e.api.rewind_effects();e.reset=true;
        for(let i=0;i<12;i++)film.draw(0);
        const {surfaceCache,radiosity}=stats();
        check(radiosity.visible===4,"Missing diffuse transfers");
        row.cards=surfaceCache.cards;row.staticBytes=surfaceCache.staticBytes;
        const ordinary=await read(59),hdr=await read(19);
        row.hdrMean=hdr.reduce((s,v,i)=>s+(i%4===3?0:v),0)/(hdr.length*.75);
        if(e.setTransportLinks){
            e.setTransportLinks(true);
            for(let i=0;i<15;i++)film.draw(0);
            const linked=await read(59);
            check(stats().transportLinks.ready,"Transport links unavailable");
            row.linkBytes=stats().transportLinks.allocatedBytes;
            row.changedBytes=linked.reduce((s,v,i)=>s+(v!==ordinary[i]),0);
            check(row.changedBytes<.0005*linked.length,"Replay disagreement");
            e.setTransportLinks(false);
        }
        e.configureSurfaceCache({emission,view:3});film.draw(0);
        const image=await read(19);
        row.missing=0;
        for(let i=0;i<image.length;i+=4)
            if(image[i]>.85&&image[i+1]<.02&&image[i+2]>.25)row.missing++;
    }
    check(result.full.matched>result.capped.matched&&result.capped.matched>result.precise.matched,
        "Expected more surfaces with both secondary budgets");
    check(result.precise.missing>result.capped.missing&&result.capped.missing>result.full.missing,
        "Coverage diagnostic did not improve");
    check(!d.error,String(d.error));
    return result;
};
