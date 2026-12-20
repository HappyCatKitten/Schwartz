// Diagnostic only. Rasterise the same admitted hierarchy, transforms, camera,
// jitter and ordinary occluders twice inside the primary command encoder.
// The reference draws every admitted root in the pressure pass. With streaming
// it compacts the same LOD with the original scalar kernel, without Hi-Z.
// The candidate consumes this frame's actual post-cull indirect arguments.
// Neither pass writes to the renderer's targets or changes streaming policy.
export async function makeProbe(e){
    const d=e.device,{gpu,geometryJobs:jobs}=d,original=jobs.occlude;
    const {width,height,colors}=d.targets[6],n=colors.length;
    const records=[],buffer=(size,usage)=>{
        const b=gpu.createBuffer({size,usage});records.push(b);return b;
    };
    const storage=GPUBufferUsage.STORAGE,scalar={
        transforms:buffer(8192*80,storage|GPUBufferUsage.VERTEX),
        commands:buffer(8192*24,storage|GPUBufferUsage.INDIRECT)
    };
    const size=(n+3)*4;
    const counters=buffer(size,storage|GPUBufferUsage.COPY_DST|GPUBufferUsage.COPY_SRC);
    const copy=buffer(size,GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ);
    const make=()=>Array.from({length:n+1},(_,i)=>{
        const t=gpu.createTexture({size:[width,height],format:i?"rgba8unorm":"depth24plus",
            usage:GPUTextureUsage.RENDER_ATTACHMENT|GPUTextureUsage.TEXTURE_BINDING});
        records.push(t);
        return t.createView();
    });
    const before=make(),after=make();
    const layers=before.map((_,i)=>i);
    const inputs=[...before,...after];
    const sample=i=>"textureLoad(t"+i+", p, 0)";
    const code=inputs.map((_,i)=>"@group(0) @binding("+i+") var t"+i+": "+
        (i%(n+1)?"texture_2d<f32>":"texture_depth_2d")+";").join("\n")+
        "\n@group(0) @binding("+inputs.length+") var<storage, read_write> totals: array<atomic<u32>>;\n"+
        "@compute @workgroup_size(8,8) fn compare(@builtin(global_invocation_id) id: vec3u) {\n"+
        "let extent = textureDimensions(t0); if any(id.xy >= extent) { return; }\n"+
        "let p = vec2i(id.xy); if textureLoad(t0,p,0) < 1.0 { atomicAdd(&totals[0],1u); }\n"+
        layers.map(i=>"if "+(i?"any(":"(")+sample(i)+" != "+sample(n+1+i)+") {"+
            "atomicAdd(&totals["+(i+1)+"],1u); atomicMax(&totals["+(n+2)+"],id.y*extent.x+id.x+1u); }").join("\n")+"\n}";
    const module=gpu.createShaderModule({label:"same-frame visibility check",code});
    const pipeline=await gpu.createComputePipelineAsync({layout:"auto",compute:{module,entryPoint:"compare"}});
    const group=gpu.createBindGroup({layout:pipeline.getBindGroupLayout(0),entries:
        [...inputs,{buffer:counters}].map((resource,binding)=>({binding,resource}))});
    // Under root-only pressure there is no LOD choice. Submit every root
    // transform without looking at the renderer's frustum, split or depth
    // decisions. Hardware clipping determines the reference coverage.
    const allRoots=await gpu.createComputePipelineAsync({layout:"auto",compute:{
        entryPoint:"allRoots",module:gpu.createShaderModule({label:"unconditional root coverage",code:`
@group(0) @binding(1) var<storage, read> refViews: array<vec4u>;
@group(0) @binding(2) var<storage, read> refPages: array<vec4u>;
@group(0) @binding(3) var<storage, read> refBatches: array<vec4u>;
@group(0) @binding(6) var<storage, read> sourceRows: array<vec4u>;
@group(0) @binding(7) var<storage, read_write> drawRows: array<vec4u>;
@group(0) @binding(8) var<storage, read_write> drawWords: array<u32>;
@compute @workgroup_size(64)
fn allRoots(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= arrayLength(&refBatches) { return; }
    let b = refBatches[id.x];
    for (var j = 0u; j < b.w; j++) {
        let k = b.z + j;
        let view = refPages[k * 3u + 2u].y;
        let start = refViews[view * 2u + 1u].x;
        for (var row = 0u; row < 5u; row++) {
            drawRows[k * 5u + row] = sourceRows[start * 5u + row];
        }
    }
    let base = id.x * 6u;
    drawWords[base] = b.y;
    drawWords[base + 1u] = b.w;
    for (var word = 2u; word < 6u; word++) { drawWords[base + word] = 0u; }
}
`})}});
    let forceRoots=false;
    function assemble(p){
        const b=jobs.buffers;
        const entries=[[1,b.views,p.views*32],[2,b.nodes,p.candidates*48],[3,b.batches,p.batches*16],
            [5,p.state,p.candidates*16],[6,d.instances,p.sourceBytes],[7,scalar.transforms,p.candidates*80],
            [8,scalar.commands,p.batches*24]].map(([binding,buffer,size])=>({binding,resource:{buffer,size}}));
        const assembly=forceRoots?allRoots:jobs.assemble;
        const bind=gpu.createBindGroup({layout:assembly.getBindGroupLayout(0),
            entries:forceRoots?entries.filter(item=>item.binding!==5):entries});
        const pass=d.encoder.beginComputePass({label:"reference compaction"});
        pass.setPipeline(assembly);pass.setBindGroup(0,bind);
        pass.dispatchWorkgroups(Math.ceil(p.batches/64));pass.end();
    }
    function raster(cmd,views,source){
        const pass=d.encoder.beginRenderPass({label:"route coverage",
            colorAttachments:views.slice(1).map(view=>({view,loadOp:"clear",storeOp:"store",clearValue:[0,0,0,0]})),
            depthStencilAttachment:{view:views[0],depthClearValue:1,depthLoadOp:"clear",depthStoreOp:"store"}});
        pass.setPipeline(d.pipelines.mesh);pass.setBindGroup(0,d.group("mesh"));
        pass.setVertexBuffer(1,d.instances);
        let markers=0;
        for(let i=0;i<cmd.length;i+=5){
            if(cmd[i]===0xffffffff){
                if(markers++)continue;
                const g=jobs.groups;
                for(let j=0;j<jobs.current.batches;j++){
                    const mesh=d.meshes[g[4*j]];
                    pass.setVertexBuffer(0,mesh.vertices);
                    pass.setIndexBuffer(mesh.indices,"uint32");
                    pass.setVertexBuffer(1,source.transforms,g[4*j+2]*80,g[4*j+3]*80);
                    pass.drawIndexedIndirect(source.commands,j*24);
                }
                pass.setVertexBuffer(1,d.instances);
            }else{
                const mesh=d.meshes[cmd[i]];
                pass.setVertexBuffer(0,mesh.vertices);pass.setIndexBuffer(mesh.indices,"uint32");
                pass.drawIndexed(cmd[i+3],cmd[i+2],cmd[i+4],0,cmd[i+1]);
            }
        }
        pass.end();
        if(markers!==jobs.current.batches)throw Error("Indirect marker count changed");
    }
    let pending=false;
    jobs.occlude=function(cmd,target){
        if(pending||width!==target.width||height!==target.height||target.colors.length!==n)
            throw Error("Unexpected route resize or overlapping inspection");
        assemble(jobs.current);
        raster(cmd,before,scalar);
        original.call(this,cmd,target);
        raster(cmd,after,{transforms:jobs.buffers.compacted,commands:jobs.buffers.commands});
        d.encoder.clearBuffer(counters);
        const pass=d.encoder.beginComputePass({label:"check solid attachments"});
        pass.setPipeline(pipeline);pass.setBindGroup(0,group);
        pass.dispatchWorkgroups(Math.ceil(width/8),Math.ceil(height/8));pass.end();
        d.encoder.copyBufferToBuffer(counters,0,copy,0,size);
        pending=true;
    };
    return {
        width,height,attachments:n+1,
        set forceRoots(value){forceRoots=value},
        async read(){
            if(!pending)return null;
            await copy.mapAsync(GPUMapMode.READ);
            const data=new Uint32Array(copy.getMappedRange()).slice();
            copy.unmap();pending=false;
            return {covered:data[0],changed:Array.from(data.subarray(1,n+2)),lastPixel:data[n+2]-1};
        },
        dispose(){jobs.occlude=original;for(const item of records)item.destroy()}
    };
}

// Independent replay of the selection predicate on the inspected logical
// forest. A child of a retained parent cannot make a second draw. A visible
// terminal without a split ancestor chain cannot suppress the parent.
export function checkCut(cut,cache,roots){
    const require=(ok,why)=>{if(!ok)throw Error(why)};
    require(cache.resident<=cache.budget.pages&&cache.gpuBytes<=cache.budget.bytes,"Over budget");
    if(roots)require(cache.resident===roots&&cache.budget.pages===roots,"Unpinned root");
    if(!cut){
        require(!cache.instances,"Lost indirect draw list");
        return {roots:0,depth:0,visible:0,selected:[],blocked:[]};
    }
    const {nodes,commands}=cut;
    require(nodes.length===cut.candidates&&commands.length===cut.indirectCalls,"Lost page table");
    let offset=0,triangles=0,rootCount=0,depth=0,visible=0;
    const selected=[],blocked=[],keys=new Set();
    for(const c of commands){
        require(c.handle>0&&c.indices>0&&c.indices%3===0&&c.first===offset&&
            c.capacity>0&&c.capacity<=32&&!c.firstIndex&&!c.baseVertex&&!c.firstInstance,"Invalid indirect range");
        let count=0;
        for(let i=0;i<c.capacity;i++){
            const id=offset+i,node=nodes[id];
            require(node&&node.selected===!!((c.mask>>>i)&1),"Command mask mismatch");
            require(node.slot===nodes[offset].slot&&node.page===nodes[offset].page,"Batch mixed pages");
            const key=node.slot+"/"+node.object+"/"+node.generation;
            require(!keys.has(key+"/"+node.page),"Duplicate page");
            keys.add(key+"/"+node.page);
            require(node.depth<=48&&(!node.split||node.visible&&!node.terminal),"Invalid split");
            let wanted=node.visible&&!node.split,step=node;
            while(step.parent!==-1){
                const parent=nodes[step.parent];
                require(parent&&parent.depth+1===step.depth&&parent.slot===node.slot&&
                    parent.object===node.object&&parent.generation===node.generation&&!parent.terminal,
                    "Broken resident ancestry");
                wanted=wanted&&parent.visible&&parent.split;
                step=parent;
            }
            require(step.page===0&&step.depth===0,"No valid root");
            require(wanted===!!(node.selected||node.occluded)&&!(node.selected&&node.occluded),
                "Missing or overlapping selected page");
            if(node.page===0)rootCount++;
            if(roots)require(node.page===0&&node.terminal&&!node.split,"Detail exceeded the root budget");
            if(wanted)visible++;
            if(node.selected){selected.push(key);count++}
            if(node.occluded)blocked.push(key);
            depth=Math.max(depth,node.depth);
        }
        require(count===c.count&&(c.capacity===32||(c.mask>>>c.capacity)===0),"Indirect count mismatch");
        offset+=c.capacity;triangles+=count*c.indices/3;
    }
    require(offset===nodes.length&&triangles===cut.triangles&&triangles<=cut.triangleLimit&&
        selected.length===cut.pages&&blocked.length===cut.occluded,"Draw total mismatch");
    if(roots)require(rootCount===cut.views,"Incomplete placement roots");
    return {roots:rootCount,depth,visible,selected,blocked};
}

// An odd number of placements exercises both lane 31 and the partial final
// group. Warm the expanded hierarchy before the wall moves into view.
export async function checkGroups(e,health){
    const require=(ok,why)=>{if(!ok)throw Error(why)};
    const count=151,columns=16;
    e.camera=[0,100,28,0,0,60];e.actors=[];
    e.setGeometryMode(true,false,true);
    e.setGeometryBudget({pages:count*8+2,errorPx:0,triangles:16777216,bytes:128<<20,uploads:48});
    e.setGeometryTraversal(true,true);
    for(let i=0;i<count;i++){
        const a=e.createActor(101,[(i%columns-(columns-1)/2)*.75,
            99.63+(Math.floor(i/columns)-4.5)*.75,0]);
        a.splice(9,10,.68,.74,.72,.56,.11,.08,.72,.08,.54,-1);
        e.addActor(a);
    }
    const wall=e.createActor(0,[3,100,-10]);
    wall.splice(9,10,8,14,.2,.08,.26,.45,.72,.08,.54,-1);
    e.addActor(wall);e.updateActors();e.reset=true;
    const queue=e.device.gpu.queue;
    for(let i=0,stable=0;i<120;i++){
        e.draw(0);
        const c=health(),g=e.gpuGeometryStats();
        await queue.onSubmittedWorkDone();
        await new Promise(done=>setTimeout(done,1));
        stable=!c.pending&&!c.requested&&!c.fallbacks&&g.candidates>2*count?stable+1:0;
        if(stable>=3)break;
    }
    const probe=await makeProbe(e);
    const report={count,frames:[],checkedPixels:0,changedPixels:0};
    try{
        async function take(tag,z,reverse=false){
            wall[5]=z;e.updateActors();
            e.camera=reverse?[0,100,-28,Math.PI,0,60]:[0,100,28,0,0,60];
            e.draw(0);
            const c=health();
            const [cut,result]=await Promise.all([e.readGpuGeometry(),probe.read()]);
            require(result&&!result.changed.some(Boolean),"Coverage mismatch "+tag+" "+JSON.stringify(result));
            const tree=checkCut(cut,c,c.budget.pages===2?2:0);
            const t=cut.traversal;
            require(t.parallelAssembly&&cut.views===count&&cut.commands.some(q=>q.capacity===32)&&
                cut.commands.some(q=>q.capacity<32),"Scalar or incomplete dispatch "+tag);
            const visible=new Set(tree.selected);
            const row={tag,visible:visible.size,hidden:tree.blocked.length,selected:tree.selected.length,
                blockedInstances:t.blockedInstances,skippedDepthTests:t.skippedDepthTests,
                instanceDepth:t.instanceDepth,candidates:cut.candidates};
            report.frames.push(row);report.checkedPixels+=probe.width*probe.height;
            return visible;
        }
        const clear=await take("clear",-10);
        const blocked=await take("wall",7);
        const next=await take("reveal",-10);
        report.revealed=[...clear].filter(key=>!blocked.has(key)&&next.has(key)).length;
        require(clear.size===count&&next.size===count&&report.revealed>0,"Missed first-frame disocclusion");
        const hit=report.frames[1];
        require(hit.instanceDepth&&hit.blockedInstances&&hit.skippedDepthTests>=hit.blockedInstances,
            "Whole-instance depth did not run "+JSON.stringify(report));
        e.setGeometryBudget({pages:2});
        probe.forceRoots=true;
        const rear=await take("teleport",7,true);
        const front=await take("return",-10);
        require(front.size===count&&rear.size===count,"Lost root on teleport");
        return report;
    }finally{
        probe.dispose();
        e.setGeometryTraversal(false);
        require(!e.gpuGeometryStats().traversal.workspaceBytes,"Leaked traversal workspace");
    }
}
