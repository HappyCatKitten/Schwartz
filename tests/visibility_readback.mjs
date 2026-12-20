// Browser diagnostics shared by the visibility regression and the raster benchmark.
export function visibilityReadback(check,errors,micro){
    // Read the compute-produced point stream separately from the rendered
    // IDs. Prove that each software sample names exactly the pixel that won.
    async function verifyPoints(e,data,ids,grid){
        if(!data?.pixels)return;
        const {gpu,visibility}=e.device;
        const bytes=data.pixels*16;
        const buffer=gpu.createBuffer({size:bytes,usage:GPUBufferUsage.MAP_READ|GPUBufferUsage.COPY_DST});
        try{
            const encoder=gpu.createCommandEncoder();
            encoder.copyBufferToBuffer(visibility.micro.buffers.pixels,0,buffer,0,bytes);
            gpu.queue.submit([encoder.finish()]);
            await buffer.mapAsync(GPUMapMode.READ);
            const words=new Uint32Array(buffer.getMappedRange()),depth=new Float32Array(words.buffer);
            const stride=Math.ceil(grid.width/32)*64,used=new Set();
            for(let i=0;i<words.length;i+=4){
                const address=words[i],x=address%grid.width,y=Math.floor(address/grid.width);
                const index=y*stride+2*x;
                check(!used.has(address)&&depth[i+1]>0&&depth[i+1]<1,"Bad compute pixel or duplicate owner");
                check(ids[index]===words[i+2]&&ids[index+1]===words[i+3],"Software point missed its pixel");
                used.add(address);
            }
        }finally{buffer.destroy()}
    }
    // Validate the complete compacted draw stream, including pages that
    // are wholly occluded or do not contribute a single raster sample.
    async function verifySpans(e,r){
        const {gpu,visibility:v}=e.device;
        const {args,rows}=v.batching;
        const copy=gpu.createBuffer({size:16+rows.size,usage:GPUBufferUsage.MAP_READ|GPUBufferUsage.COPY_DST});
        try{
            const encoder=gpu.createCommandEncoder();
            encoder.copyBufferToBuffer(args,0,copy,0,16);
            encoder.copyBufferToBuffer(rows,0,copy,16,rows.size);
            gpu.queue.submit([encoder.finish()]);
            await copy.mapAsync(GPUMapMode.READ);
            const data=new Uint32Array(copy.getMappedRange());
            let spans=0;
            for(const cmd of r.commands)for(let j=0;j<cmd.count;j++){
                const row=cmd.first+j;
                for(let k=0;k<cmd.indices/3;k+=64){
                    const base=4+4*spans++;
                    const code=row|((k/64)<<13)|(Math.min(cmd.indices/3-k,64)<<23);
                    for(let c=0;c<4;c++){
                        const expected=c===2?code:v.map[row*4+c];
                        check(data[base+c]===expected,"Invalid span "+spans+" for row "+row+" at "+k);
                    }
                }
            }
            check(data[0]===192&&data[1]===spans&&!data[2]&&!data[3],"Wrong indirect span count");
            return spans;
        }finally{copy.destroy()}
    }
    async function capture(e,layer=false){
        e.draw(0);
        const {gpu,context,textures,visibility}=e.device;
        const stats=e.visibilityBufferStats();
        const sources=[context.getCurrentTexture(),...textures.slice(6,9).map(t=>t.tex)];
        if(stats.active)sources.push(visibility.ids);
        if(layer)sources.push(textures[39].tex);
        const encoder=gpu.createCommandEncoder();
        const copies=sources.map(tex=>{
            const bpp=tex===visibility.ids?8:4;
            const stride=Math.ceil(tex.width*bpp/256)*256,size=stride*tex.height;
            const buffer=gpu.createBuffer({size,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
            encoder.copyTextureToBuffer({texture:tex},{buffer,bytesPerRow:stride},[tex.width,tex.height]);
            return buffer;
        });
        gpu.queue.submit([encoder.finish()]);
        try{
            const [r,hybrid]=await Promise.all([e.readGpuGeometry(),micro?e.readMicroTriangles():null,
                ...copies.map(b=>b.mapAsync(GPUMapMode.READ))]);
            check(!e.device.error&&!errors.length,e.device.error?.message||errors[0]);
            check(e.device.calls===e.stats[0]&&e.device.triangles===e.stats[1],"Primary counters changed");
            const planes=copies.map((b,i)=>sources[i]===visibility.ids?
                new Uint32Array(b.getMappedRange()).slice():new Uint8Array(b.getMappedRange()).slice());
            const [color,base,surface,tags]=planes;
            const ids=stats.active?planes[4]:undefined;
            const extra=layer?planes.at(-1):undefined;
            await verifyPoints(e,hybrid,ids,sources[1]);
            const spans=stats.batching?.active?await verifySpans(e,r):null;
            return {r,stats,hybrid,spans,color,base,surface,tags,ids,extra,viewport:sources[0],grid:sources[1]};
        }finally{for(const b of copies)b.destroy()}
    }
    function inspect(trial,isolated){
        const {stats,r,tags,ids}=trial;
        const rows=[];
        const pages=new Set(),triangles=new Set();
        for(const c of r.commands){
            let j=c.first;
            for(let i=c.first;i<c.first+c.capacity;i++){
                const n=r.nodes[i];
                if(n.selected)rows[j++]={key:(n.slot<<18)+n.page+1,object:n.object,limit:c.indices/3};
            }
            check(j===c.first+c.count,"Incorrect compacted row count");
        }
        let pixels=0,tracked=0;
        const stride=Math.ceil(stats.width/32)*64,tagStride=Math.ceil(stats.width/64)*256;
        for(let y=0;y<stats.height;y++)for(let x=0;x<stats.width;x++){
            const k=y*stride+2*x,t=y*tagStride+4*x;
            const key=ids[k],packed=ids[k+1],tag=tags[t]+256*tags[t+1];
            if(!key){
                check(!packed&&(!isolated||!tag),"Missing visible ID");
                continue;
            }
            const n=rows[packed>>>16];
            check(n?.key===key&&(packed&65535)<n.limit,"Page or triangle outside indirect range");
            if(isolated)check(tag===n.object,"Screen ID disagrees with compacted transform");
            pixels++;
            if(tags[t+3]>2)tracked++;
            pages.add(key);
            triangles.add(packed);
        }
        return {pixels,tracked,visiblePages:pages.size,visibleTriangles:triangles.size};
    }
    function error(a,b,{width,height},channels=4){
        check(a.length===b.length,"Attachment dimensions changed");
        const stride=Math.ceil(width/64)*256;
        let s=0,peak=0,large=0;
        for(let y=0;y<height;y++)for(let x=0;x<width;x++)for(let i=0;i<channels;i++){
            const j=y*stride+4*x+i;
            const d=Math.abs(a[j]-b[j]);
            s+=d*d;
            peak=Math.max(peak,d);
            large+=d>8;
        }
        return {rms:Math.sqrt(s/(width*height*channels)),peak,large};
    }
    return {capture,inspect,error};
}
