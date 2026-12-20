// Executed inside a disposable WebGL 2 page by Playwright. Keep the two
// floating-point transfers on the GPU. Only the finished RGBA8 atlas is read.
export function setupCapture({edge, scale, samples, layout}) {
    const engine = window.film.e;
    const device = engine.device, {gl} = device;
    if (!device.hdr || !gl.getExtension("EXT_color_buffer_float"))
        throw Error("The bake needs a floating-point WebGL 2 lighting buffer.");
    engine.setReflectionMaps?.(null);
    engine.setRenderScale?.(100);
    engine.resolution = 1;
    engine.quality = 3;
    engine.taa = false;
    const side = edge * scale;
    // The camera pitch stops just short of vertical. Project back onto
    // exact cube axes using the live camera matrices and a little overscan.
    const size = side + 2 * Math.ceil(side * .012);
    const fov = 2 * Math.atan(size / side) * 180 / Math.PI;
    engine.canvas.width = engine.canvas.height = size;
    const width = 6 * (edge + 4), height = 2 * (edge + 4);
    const vertex = gl.createVertexArray();
    const fbo = gl.createFramebuffer();
    const frame = new Float32Array(84);
    const header = `#version 300 es
precision highp float;
precision highp int;
precision highp samplerCube;
precision highp sampler2D;
out vec4 result;
// Inverse of probeUv in shaders/probe.glsl, including the overscan.
vec3 direction(int face,vec2 p) {
    if(face<2)return face==0?vec3(1.,p.y,p.x):vec3(-1.,p.y,-p.x);
    if(face<4)return face==2?vec3(p.x,1.,p.y):vec3(p.x,-1.,-p.y);
    return face==4?vec3(-p.x,p.y,1.):vec3(p.x,p.y,-1.);
}
`;
    function program(fragment) {
        const handle = gl.createProgram();
        function shader(kind, code) {
            const s = gl.createShader(kind);
            gl.shaderSource(s, code);
            gl.compileShader(s);
            if (!gl.getShaderParameter(s,gl.COMPILE_STATUS)) throw Error(gl.getShaderInfoLog(s));
            gl.attachShader(handle,s);
            gl.deleteShader(s);
        }
        shader(gl.VERTEX_SHADER, `#version 300 es
void main(){
    vec2 p=vec2((gl_VertexID<<1)&2,gl_VertexID&2);
    gl_Position=vec4(p*2.-1.,0.,1.);
}`);
        shader(gl.FRAGMENT_SHADER, header + fragment);
        gl.linkProgram(handle);
        if (!gl.getProgramParameter(handle,gl.LINK_STATUS)) throw Error(gl.getProgramInfoLog(handle));
        gl.useProgram(handle);
        return {handle, uniform: name => gl.getUniformLocation(handle,name)};
    }

    const copy = program(`
uniform sampler2D radiance, depth;
uniform mat4 clip, world;
uniform vec3 eye;
uniform int face;
uniform float edge;
void main(){
    vec2 p=gl_FragCoord.xy*(2./edge)-1.;
    // Native cube sampling in GL reverses both axes on X and Z faces.
    vec3 ray=direction(face,face==2||face==3?p:-p);
    vec4 projected=clip*vec4(ray,0.);
    vec2 uv=projected.xy*(.5/projected.w)+.5;
    ivec2 size=textureSize(depth,0);
    ivec2 xy=ivec2(uv*vec2(size));
    float z=texelFetch(depth,xy,0).r;
    vec2 center=(vec2(xy)+.5)/vec2(size);
    vec4 hit=world*vec4(vec3(center,z)*2.-1.,1.);
    float radial=z>=.9999999?64.:min(64.,length(hit.xyz-eye*hit.w)/max(hit.w,1.e-6));
    result=vec4(textureLod(radiance,uv,0.).rgb,radial);
}`);
    gl.uniform1i(copy.uniform("radiance"),0);
    gl.uniform1i(copy.uniform("depth"),1);
    gl.uniform1f(copy.uniform("edge"),side);
    const filter = program(`
uniform samplerCube env;
uniform sampler2D kernel;
uniform vec2 origin;
uniform float edge, sourceEdge;
uniform int level, samples;
void main(){
    vec2 coord=gl_FragCoord.xy-origin;
    vec2 face=floor(coord/(edge+4.));
    vec2 p=(coord-face*(edge+4.)-2.)*(2./edge)-1.;
    vec3 n=normalize(direction(int(face.x+face.y*3.),p));
    vec4 value=textureLod(env,n,log2(sourceEdge/edge));
    if(level>0) {
        vec3 t=normalize(cross(abs(n.y)<.98?vec3(0,1,0):vec3(0,0,1),n));
        mat3 basis=mat3(t,cross(n,t),n);
        vec3 energy=vec3(0.);
        float weight=0.;
        for(int i=0;i<samples;++i) {
            vec4 s=texelFetch(kernel,ivec2(i,level-1),0);
            vec3 l=basis*s.xyz;
            vec3 a=abs(l);
            float axis=max(a.x,max(a.y,a.z));
            // Cubemap texel solid angle = 4*axis^3/sourceEdge^2.
            float lod=max(0.,s.w-1.5*log2(axis));
            energy+=s.z*textureLod(env,l,lod).rgb;
            weight+=s.z;
        }
        value.rgb=energy/weight;
    }
    result=vec4(log2(1.+32.*max(value.rgb,vec3(0.)))/11.,value.a/64.);
}`);
    gl.uniform1i(filter.uniform("env"),0);
    gl.uniform1i(filter.uniform("kernel"),1);
    gl.uniform1f(filter.uniform("sourceEdge"),side);
    gl.uniform1i(filter.uniform("samples"),samples);

    function texture(target, format, w, h, levels=1) {
        const handle=gl.createTexture();
        gl.bindTexture(target,handle);
        gl.texStorage2D(target,levels,format,w,h);
        gl.texParameteri(target,gl.TEXTURE_MIN_FILTER,levels===1?gl.NEAREST:gl.LINEAR_MIPMAP_LINEAR);
        gl.texParameteri(target,gl.TEXTURE_MAG_FILTER,levels===1?gl.NEAREST:gl.LINEAR);
        gl.texParameteri(target,gl.TEXTURE_WRAP_S,gl.CLAMP_TO_EDGE);
        gl.texParameteri(target,gl.TEXTURE_WRAP_T,gl.CLAMP_TO_EDGE);
        return handle;
    }
    const cube=texture(gl.TEXTURE_CUBE_MAP,gl.RGBA16F,side,side,1+Math.floor(Math.log2(side)));
    const output=texture(gl.TEXTURE_2D,gl.RGBA8,width,height);
    const kernel=texture(gl.TEXTURE_2D,gl.RGBA32F,samples,layout.length-1);
    // GGX importance sampling with V = N. Stratify the inverse CDF over
    // the visible half of the reflected distribution, discarding no rays.
    const rays=new Float32Array(samples*(layout.length-1)*4);
    for(const [j,{roughness}] of layout.slice(1).entries()) {
        const a2=roughness**4;
        for(let i=0;i<samples;i++){
            const u=(i+.5)/samples/(1+a2);
            const h2=(1-u)/(1+(a2-1)*u);
            const z=2*h2-1, r=Math.sqrt(1-z*z);
            const phi=2*Math.PI*i*.6180339887498949;
            const pdf=a2*(1+a2)/(4*Math.PI*(1+(a2-1)*h2)**2);
            const lod=.5*Math.log2(side*side/(4*samples*pdf));
            rays.set([Math.cos(phi)*r,Math.sin(phi)*r,z,lod],4*(j*samples+i));
        }
    }
    gl.texSubImage2D(gl.TEXTURE_2D,0,0,0,samples,layout.length-1,gl.RGBA,gl.FLOAT,rays);

    function target(program, image, attachment=gl.TEXTURE_2D) {
        gl.bindFramebuffer(gl.FRAMEBUFFER,fbo);
        gl.framebufferTexture2D(gl.FRAMEBUFFER,gl.COLOR_ATTACHMENT0,attachment,image,0);
        if(gl.checkFramebufferStatus(gl.FRAMEBUFFER)!==gl.FRAMEBUFFER_COMPLETE)
            throw Error("Incomplete bake framebuffer.");
        gl.bindVertexArray(vertex);
        gl.disable(gl.DEPTH_TEST);
        gl.disable(gl.BLEND);
        gl.disable(gl.CULL_FACE);
        gl.disable(gl.SCISSOR_TEST);
        gl.disable(gl.DITHER);
        gl.useProgram(program.handle);
    }
    function bind(unit,target,image) {
        gl.activeTexture(gl.TEXTURE0+unit);
        gl.bindTexture(target,image);
    }
    function check(stage) {
        const code=gl.getError();
        if(code || gl.isContextLost())throw Error("GL error "+code+" during "+stage);
    }
    check("setup");
    window.captureProbe = position => {
        for(const [face,[yaw,pitch]] of [[Math.PI/2,0],[-Math.PI/2,0],[0,1.567],[0,-1.567],[Math.PI,0],[0,0]].entries()){
            engine.camera=[...position,yaw,pitch,fov];
            engine.reset=true;
            // Settle the sliced dynamic irradiance cache at each new centre.
            for(let i=0;i<(face===0?6:1);i++)engine.draw(0);
            if(device.targets[11].width!==size || device.targets[11].height!==size)
                throw Error("The lighting buffer does not match the capture resolution.");
            gl.bindBuffer(gl.UNIFORM_BUFFER,device.globals);
            gl.getBufferSubData(gl.UNIFORM_BUFFER,0,frame);
            target(copy,cube,gl.TEXTURE_CUBE_MAP_POSITIVE_X+face);
            gl.viewport(0,0,side,side);
            gl.uniformMatrix4fv(copy.uniform("clip"),false,frame.subarray(0,16));
            gl.uniformMatrix4fv(copy.uniform("world"),false,frame.subarray(16,32));
            gl.uniform3fv(copy.uniform("eye"),frame.subarray(80,83));
            gl.uniform1i(copy.uniform("face"),face);
            // Linear, scene-referred lighting before SSR, film and exposure.
            bind(0,gl.TEXTURE_2D,device.textures[11]);
            bind(1,gl.TEXTURE_2D,device.textures[9]);
            gl.drawArrays(gl.TRIANGLES,0,3);
            gl.bindFramebuffer(gl.FRAMEBUFFER,null);
            check("capture face "+face);
        }
        target(filter,output);
        gl.clearBufferfv(gl.COLOR,0,new Float32Array(4));
        bind(0,gl.TEXTURE_CUBE_MAP,cube);
        gl.generateMipmap(gl.TEXTURE_CUBE_MAP);
        bind(1,gl.TEXTURE_2D,kernel);
        for(const [level,{x,y,side}] of layout.entries()){
            gl.viewport(x,y,3*(side+4),2*(side+4));
            gl.uniform1i(filter.uniform("level"),level);
            gl.uniform1f(filter.uniform("edge"),side);
            gl.uniform2f(filter.uniform("origin"),x,y);
            gl.drawArrays(gl.TRIANGLES,0,3);
        }
        const data=new Uint8Array(width*height*4);
        gl.readPixels(0,0,width,height,gl.RGBA,gl.UNSIGNED_BYTE,data);
        gl.bindFramebuffer(gl.FRAMEBUFFER,null);
        check("GGX prefilter");
        let binary="";
        for(let i=0;i<data.length;i+=32768)binary+=String.fromCharCode(...data.subarray(i,i+32768));
        return btoa(binary);
    };
    return {gpu:device.name,captureSide:side,renderSide:size};
}
