// Real WGSL/indirect rendering test with a CPU oracle independent of the
// engine's planner. A selected object writes exactly one identified pixel.
const check=(ok,message)=>{if(!ok)throw new Error(message);};
const identity=[1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1];
const perspective=[1,0,0,0,0,1,0,0,0,0,-1.02,-1,0,0,-.202,0];
const dot=(a,b)=>a.reduce((n,x,i)=>n+x*b[i],0);
const vertexShader=`
@vertex fn stamp(@builtin(vertex_index) vertex:u32,@location(7) color:vec4f)->@builtin(position) vec4f{
    let id=u32(color.w)&65535u;
    let base=vec2f(f32(id%128u),f32(id/128u));
    let offset=array<vec2f,3>(vec2f(0),vec2f(1.25,0),vec2f(0,1.25));
    return vec4f((base+offset[vertex])*vec2f(2.0/128.0,-2.0/32.0)+vec2f(-1,1),0,1);
}
@fragment fn color()->@location(0) vec4f{return vec4f(1);}
`;

function placement(object,x=0,y=0,z=0,angle=0,sx=1,sy=1,sz=1){
    const c=Math.cos(angle),s=Math.sin(angle);
    return {object,slot:0,generation:1,eye:[0,0,1.2],focal:10,
        rows:[[c*sx,-s*sy,0,x],[s*sx,c*sy,0,y],[0,0,sz,z]],nodes:[]};
}
function page(place,id,threshold=-1,error=0,parent=null){
    const node={place,id,parent,threshold,error,center:[0,0,0],extent:[.2,.2,.2],
        depth:parent?parent.depth+1:0,logical:(place.slot<<18)|id};
    place.nodes.push(node);
    return node;
}
function tree(object,score,generation=1){
    const p=placement(object);
    p.generation=generation;
    const root=page(p,0,1,score/10);
    page(p,1,-1,0,root);
    page(p,2,-1,0,root);
    return p;
}
// Transform all 8 corners in double precision and intersect homogeneous
// half spaces. The shader instead evaluates support distances per axis.
function visible(node,clip){
    const distances=[-Infinity,-Infinity,-Infinity,-Infinity,-Infinity,-Infinity];
    for(let b=0;b<8;b++){
        const point=node.center.map((c,k)=>c+((b>>k)&1?1:-1)*node.extent[k]);
        const world=[...node.place.rows.map(row=>dot(row,[...point,1])),1];
        const h=[0,1,2,3].map(r=>dot(world,[clip[r],clip[4+r],clip[8+r],clip[12+r]]));
        for(let i=0;i<6;i++)distances[i]=Math.max(distances[i],h[3]+(i%2?-1:1)*h[i>>1]);
    }
    return distances.every(v=>v>=-1e-7);
}
function jobsFor(views,clip,prior){
    const nodes=views.flatMap(p=>p.nodes).sort((a,b)=>a.logical-b.logical||a.place.object-b.place.object);
    const groups=[],history=new Set();
    nodes.forEach((n,i)=>{
        const p=n.place,key=[n.logical,p.object,p.generation].join("/");
        n.index=i;
        n.visible=visible(n,clip);
        n.prior=n.visible&&n.threshold>=0&&prior.has(key);
        const delta=n.center.map((x,k)=>Math.max(0,Math.abs(x-p.eye[k])-n.extent[k]));
        const error=n.error*p.focal/Math.max(1e-6,Math.hypot(...delta));
        n.split=n.visible&&n.threshold>=0&&(!n.threshold||error>n.threshold*(n.prior ? 0.85 : 1));
        if(n.split)history.add(key);
        const last=groups.at(-1);
        if(!last||last.logical!==n.logical||last.count===32)groups.push({logical:n.logical,first:i,count:1});
        else last.count++;
    });
    const data=new ArrayBuffer(views.length*32+nodes.length*48+groups.length*16);
    const u=new Uint32Array(data),f=new Float32Array(data);
    const transforms=new Float32Array((views.length+3)*20);
    transforms[15]=4095; // a normal direct draw immediately after the indirect draws
    views.forEach((p,i)=>{
        p.index=i;
        f.set([...p.eye,p.focal],8*i);
        u.set([i+3,p.object,p.generation,0],8*i+4);
        transforms.set([...p.rows.flat(),1,1,1,p.object+(37<<16)],(i+3)*20);
    });
    const start=views.length*8,groupStart=start+nodes.length*12;
    nodes.forEach((n,i)=>{
        n.selected=n.visible&&!n.split;
        for(let parent=n.parent;parent;parent=parent.parent)n.selected&&=parent.split;
        f.set([...n.center,n.error,...n.extent,n.threshold],start+12*i);
        u.set([n.parent?.index??0xffffffff,n.place.index,n.logical,n.depth],start+12*i+8);
    });
    groups.forEach((g,i)=>u.set([1,3,g.first,g.count],groupStart+i*4));
    return {data,transforms,nodes,history,args:[0,views.length,start*4,nodes.length,
        groupStart*4,groups.length,nodes.length]};
}

export async function testGpuGeometryOracle(device){
    const gpu=device.gpu,objects=[];
    const buffer=(size,usage)=>{
        const b=gpu.createBuffer({size,usage:usage|GPUBufferUsage.COPY_DST});
        objects.push(b);return b;
    };
    const host={gpu,frames:0,triangles:0,globals:buffer(32768,GPUBufferUsage.UNIFORM),
        instances:buffer(8192*80,GPUBufferUsage.VERTEX|GPUBufferUsage.STORAGE),
        meshes:[null,{vertices:buffer(144,GPUBufferUsage.VERTEX),indices:buffer(12,GPUBufferUsage.INDEX)}]};
    const work=new device.geometryJobs.constructor(host);
    try{
        await work.prepare(await device.shader("geometry-jobs"));
        const module=gpu.createShaderModule({code:vertexShader});
        const pipe=await gpu.createRenderPipelineAsync({layout:"auto",vertex:{module,entryPoint:"stamp",
            buffers:[null,{arrayStride:80,stepMode:"instance",attributes:[{shaderLocation:7,
                format:"float32x4",offset:48}]}]},fragment:{module,entryPoint:"color",targets:[{format:"rgba8unorm"}]}});
        const surface=gpu.createTexture({size:[128,32],format:"rgba8unorm",
            usage:GPUTextureUsage.RENDER_ATTACHMENT|GPUTextureUsage.COPY_SRC});
        objects.push(surface);
        gpu.queue.writeBuffer(host.meshes[1].indices,0,new Uint32Array([0,1,2]));
        let prior=new Set();
        const results=[];
        async function run(label,placements,clip=identity){
            const fixture=jobsFor(placements,clip,prior);
            prior=fixture.history;
            host.memory={buffer:fixture.data};
            check(work.stage(...fixture.args)===1,"Rejected "+label);
            gpu.queue.writeBuffer(host.instances,0,fixture.transforms);
            gpu.queue.writeBuffer(host.globals,0,new Float32Array(clip));
            host.encoder=gpu.createCommandEncoder();
            work.encode();
            host.open=host.encoder.beginRenderPass({colorAttachments:[{view:surface.createView(),
                loadOp:"clear",clearValue:[0,0,0,0],storeOp:"store"}]});
            host.open.setPipeline(pipe);
            work.draw();
            host.open.drawIndexed(3);
            host.open.end();
            const pixels=gpu.createBuffer({size:16384,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
            objects.push(pixels);
            host.encoder.copyTextureToBuffer({texture:surface},{buffer:pixels,bytesPerRow:512},[128,32]);
            gpu.queue.submit([host.encoder.finish()]);
            host.frames++;
            const [report]=await Promise.all([work.read(),pixels.mapAsync(GPUMapMode.READ)]);
            const mapped=new Uint8Array(pixels.getMappedRange());
            const expected=new Set([4095]);
            check(report.nodes.length===fixture.nodes.length,label+" candidate count");
            fixture.nodes.forEach((n,i)=>{
                const actual=report.nodes[i];
                for(const k of ["selected","visible","split","prior","depth"])
                    check(actual[k]===n[k],label+" node "+i+" wrong "+k);
                check(actual.object===n.place.object&&actual.slot===n.place.slot&&actual.page===n.id,
                    label+" identity "+i);
                if(n.selected)expected.add(n.place.object);
            });
            for(let i=0;i<4096;i++)
                check(mapped[4*i]===(expected.has(i)?255:0),label+" raster mismatch "+i);
            pixels.unmap();
            results.push({label,nodes:report.nodes.length,draws:report.indirectCalls,
                selected:report.pages,culled:report.culled,pixels:expected.size});
            return report;
        }

        const placements=[];
        for(let i=1;i<=180;i++){
            const p=placement(i,Math.sin(i*1.17)*1.5,Math.cos(i*.5)*1.4,Math.sin(i*.27)*1.3,
                i*.57,i%2?-.7:2.5,1.6,.6);
            p.slot=i<=136?0:255;
            page(p,0);
            placements.push(p);
        }
        // Exactly touching each clip plane must be retained.
        for(let axis=0;axis<6;axis++){
            const p=placement(200+axis);
            p.rows[axis>>1][3]=axis%2?1.2:-1.2;
            page(p,0);placements.push(p);
        }
        await run("reflected nonuniform boxes and six boundary planes",placements);
        const crossing=[-2,-.11,-.01,0,.07,.45,10].map((z,i)=>{
            const p=placement(300+i,0,0,z);page(p,0);return p;
        });
        await run("near plane and eye crossing",crossing,perspective);
        const alternating=Array.from({length:75},(_,i)=>tree(i+500,i%2?1.2:.6));
        await run("interleaved instance cuts",alternating);
        const jitter=await run("hysteresis after reordering",[tree(499,.9),tree(501,.9),tree(503,.9,2)]);
        check(jitter.splits===1,"A new object or replacement inherited a stale cut");
        check((await run("collapse below lower band",[tree(501,.8)])).splits===0,"Hysteresis stuck");

        const chain=placement(600);
        let last=null;
        for(let i=0;i<=48;i++)last=page(chain,i,i===48?-1:0,0,last);
        check((await run("deepest legal cut",[chain])).nodes[48].selected,"Missing deep leaf");
        chain.nodes[7].threshold=1;
        const stop=await run("stopped ancestor suppresses refinable descendants",[chain]);
        check(stop.nodes[7].selected&&stop.pages===1,"Descendant overlapped selected parent");
        const missing=placement(601);
        page(missing,0,-1,100);
        check((await run("terminal coarse fallback",[missing])).pages===1,"Lost fallback page");
        check(work.stage(0,1,0,8193,0,1,1)===0,"Oversized dispatch accepted");
        return results;
    }finally{
        work.dispose();
        for(const item of objects)item.destroy();
    }
}
