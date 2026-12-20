'use strict';

// Runs only during a separate diagnostic draw, outside the timed benchmark.
// Gather the batches that the WebGL 2 renderer actually submits. Each named
// actor can span multiple resident instances and share an instanced draw.
module.exports = function installTrace() {
    const {engine:e,scene}=window.schwartz;
    const d=e.device, gl=d.gl;
    const labels=['','geometry','shadow','lighting','indirect','scatter','composition','temporal',
        'blur','presentation','terrain','solid','plants','particles','probe','transmission','meter','adapt'];
    const ids=new Map([[0,'Engine ground']]); // OWNER_TERRAIN in visibility.rs
    for(const a of scene.actors) {
        for(let i=0;i<a.count;i++) ids.set(e.actors[a.first+i][0],a.name);
    }

    function trace(time,dt=0) {
        const shaders=new Map(), batches=[],queries=[];
        const timer=time?d.timer:null;
        const oldTimer=d.timer;
        d.timer=null; // avoid nesting the built-in whole-frame timer
        let current,active,mesh;
        const originals={};
        const hook=(key,before)=>{
            originals[key]=gl[key];
            gl[key]=function(...args) {
                before(...args);
                return originals[key].apply(this,args);
            };
        };
        function closeQuery() {
            if(active) gl.endQuery(timer.TIME_ELAPSED_EXT);
            active=false;
        }
        try {
            const arrays=new Map(), programs=new Map();
            d.meshes.forEach(m=>{if(m)arrays.set(m.array,m)});
            d.programs.forEach((p,i)=>{if(p)programs.set(p.handle,i)});
            hook('bindVertexArray',a=>mesh=arrays.get(a));
            hook('useProgram',handle=>{
                closeQuery();
                const id=programs.get(handle);
                current=null;
                if(id==null)return;
                current=shaders.get(id)??{id,name:labels[id]||'other',draws:0,triangles:0,gpuMs:null};
                shaders.set(id,current);
                if(timer) {
                    const query=gl.createQuery();
                    if(query) {
                        gl.beginQuery(timer.TIME_ELAPSED_EXT,query);
                        queries.push({query,current});
                        active=true;
                    }
                }
            });
            hook('drawArrays',()=>{if(current)current.draws++});
            hook('drawArraysInstanced',()=>{if(current)current.draws++});
            hook('drawElementsInstanced',(mode,count,type,offset,n)=>{
                if(!current)return;
                current.draws++;
                if(mode!==gl.TRIANGLES)return;
                current.triangles+=count*n/3;
                // The three primary material passes use the opaque G-buffer.
                if(mesh && current.id>=10 && current.id<=12) {
                    batches.push({mesh,first:mesh.first,offset,count,n});
                }
            });
            e.draw(dt);
        } finally {
            closeQuery();
            Object.assign(gl,originals);
            d.timer=oldTimer;
        }
        return {batches,shaders,queries,timer};
    }

    // Measure allocated vertex and index storage separately. Shared meshes
    // count once globally and once for each actor that references them.
    function memory() {
        const sizes=new Map();
        let vertexBytes=0,indexBytes=0;
        const previous=gl.getParameter(gl.VERTEX_ARRAY_BINDING);
        const buffer=gl.getParameter(gl.ARRAY_BUFFER_BINDING);
        for(const mesh of d.meshes) {
            if(!mesh)continue;
            gl.bindVertexArray(mesh.array);
            gl.bindBuffer(gl.ARRAY_BUFFER,mesh.vertex);
            const v=gl.getBufferParameter(gl.ARRAY_BUFFER,gl.BUFFER_SIZE);
            const i=gl.getBufferParameter(gl.ELEMENT_ARRAY_BUFFER,gl.BUFFER_SIZE);
            sizes.set(mesh,v+i);
            vertexBytes+=v;
            indexBytes+=i;
        }
        gl.bindVertexArray(previous);
        gl.bindBuffer(gl.ARRAY_BUFFER,buffer);
        return {sizes,vertexBytes,indexBytes,instanceBytes:d.instanceBytes,globalBytes:d.globalBytes};
    }

    async function costs() {
        const {batches,shaders,queries,timer}=trace(true);
        const {sizes,...buffers}=memory();
        const instances=new Float32Array(d.instanceBytes/4);
        gl.bindBuffer(gl.ARRAY_BUFFER,d.instances);
        if(instances.length)gl.getBufferSubData(gl.ARRAY_BUFFER,0,instances);
        const names=new Map();
        const referenced=new Map();
        for(const {mesh,first,count,n} of batches) {
            for(let i=0;i<n;i++) {
                const id=instances[20*(first+i)+15];
                const key=ids.get(id)??('unnamed:'+id);
                const actor=names.get(key)??{name:key,triangles:0,instances:0,meshBytes:0};
                const seen=referenced.get(key)??new Set();
                if(!seen.has(mesh))actor.meshBytes+=sizes.get(mesh);
                referenced.set(key,seen.add(mesh));
                actor.triangles+=count/3;
                actor.instances++;
                names.set(key,actor);
            }
        }
        if(queries.length) {
            const available=()=>gl.getQueryParameter(queries.at(-1).query,gl.QUERY_RESULT_AVAILABLE);
            gl.flush();
            for(let n=0;n<100&&!available();n++)await new Promise(ok=>setTimeout(ok,5));
            const valid=available()&&!gl.getParameter(timer.GPU_DISJOINT_EXT);
            for(const {query,current} of queries) {
                if(valid) current.gpuMs=(current.gpuMs??0)+gl.getQueryParameter(query,gl.QUERY_RESULT)/1e6;
                gl.deleteQuery(query);
            }
        }
        return {
            attribution:'Separate draw at starting pose. Primary opaque triangles and referenced mesh storage per actor. Shared meshes count once in buffers. Shader GPU timings include pass setup when available.',
            buffers,
            objects:[...names.values()].sort((a,b)=>b.triangles-a.triangles).slice(0,20),
            shaders:[...shaders.values()].sort((a,b)=>b.gpuMs-a.gpuMs||b.triangles-a.triangles||b.draws-a.draws)
        };
    }

    let program,clip;
    function compile() {
        program=gl.createProgram();
        function attach(type,src) {
            const shader=gl.createShader(type);
            gl.shaderSource(shader,'#version 300 es\n'+src);
            gl.compileShader(shader);
            if(!gl.getShaderParameter(shader,gl.COMPILE_STATUS))throw Error(gl.getShaderInfoLog(shader));
            gl.attachShader(program,shader);
            gl.deleteShader(shader);
        }
        attach(gl.VERTEX_SHADER,`
            layout(location=0) in vec3 position;
            layout(location=4) in vec4 a;
            layout(location=5) in vec4 b;
            layout(location=6) in vec4 c;
            uniform mat4 clip;
            void main() {
                vec4 p=vec4(position,1.);
                gl_Position=clip*vec4(dot(a,p),dot(b,p),dot(c,p),1.);
                gl_Position.z-=.00005*gl_Position.w;
            }`);
        attach(gl.FRAGMENT_SHADER,`
            precision highp float;
            out vec4 color;
            void main(){color=vec4(.37,.84,.99,1.);}`);
        gl.linkProgram(program);
        if(!gl.getProgramParameter(program,gl.LINK_STATUS))throw Error(gl.getProgramInfoLog(program));
        clip=gl.getUniformLocation(program,'clip');
    }

    // Reuse the primary depth buffer for hidden-line removal. Rebuild the
    // element list in bounded chunks so a large mesh cannot triple GPU usage.
    function wireframe(dt=0) {
        const {batches}=trace(false,dt);
        if(!program)compile();
        const target=d.targets[6], width=target.width,height=target.height;
        const edge=gl.createBuffer();
        gl.bindFramebuffer(gl.FRAMEBUFFER,target.fbo);
        gl.drawBuffers([gl.COLOR_ATTACHMENT0]);
        gl.viewport(0,0,width,height);
        gl.clearBufferfv(gl.COLOR,0,new Float32Array([.036,.055,.084,1]));
        gl.enable(gl.DEPTH_TEST);
        gl.depthMask(false);
        gl.disable(gl.BLEND);
        gl.useProgram(program);
        gl.uniformMatrix4fv(clip,false,e.stats.subarray(16,32));
        const countLimit=3*32768,src=new Uint32Array(countLimit),lines=new Uint32Array(countLimit*2);
        gl.bindBuffer(gl.ARRAY_BUFFER,d.instances);
        for(const {mesh,first,offset,count,n} of batches) {
            gl.bindVertexArray(mesh.array);
            for(let i=0;i<5;i++) gl.vertexAttribPointer(i+4,4,gl.FLOAT,false,80,first*80+i*16);
            mesh.first=first;
            for(let j=0;j<count;j+=countLimit) {
                const size=Math.min(count-j,countLimit);
                gl.getBufferSubData(gl.ELEMENT_ARRAY_BUFFER,offset+j*4,src,0,size);
                for(let k=0;k<size;k+=3) {
                    const at=k*2;
                    lines[at]=lines[at+5]=src[k];
                    lines[at+1]=lines[at+2]=src[k+1];
                    lines[at+3]=lines[at+4]=src[k+2];
                }
                gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER,edge);
                gl.bufferData(gl.ELEMENT_ARRAY_BUFFER,lines.subarray(0,size*2),gl.STREAM_DRAW);
                gl.drawElementsInstanced(gl.LINES,2*size,gl.UNSIGNED_INT,0,n);
                gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER,mesh.index);
            }
        }
        gl.drawBuffers(target.slots.filter(i=>i!==9).map((_,i)=>gl.COLOR_ATTACHMENT0+i));
        gl.depthMask(true);
        gl.disable(gl.DEPTH_TEST);
        gl.bindVertexArray(null);
        gl.deleteBuffer(edge);
        gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER,null);
        gl.blitFramebuffer(0,0,width,height,0,0,e.canvas.width,e.canvas.height,gl.COLOR_BUFFER_BIT,gl.NEAREST);
        gl.bindFramebuffer(gl.READ_FRAMEBUFFER,null);
    }
    window.traceAgent={costs,wireframe};
};
