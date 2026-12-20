// Two vertex streams. The first is crate::mesh::Vertex, the second is
// crate::gpu::Instance. Draws use firstInstance, no per-draw bind groups.
struct Vertex {
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    @location(3) tint: vec4f,
    @location(4) r0: vec4f,
    @location(5) r1: vec4f,
    @location(6) r2: vec4f,
    @location(7) tintID: vec4f,
    @location(8) surface: vec4f,
}
struct Varyings {
// @if gpu_geometry
    // Keep the optional early depth raster identical to the material pass.
    @invariant
// @end
    @builtin(position) pos: vec4f,
    @location(0) world: vec3f,
    @location(1) normal: vec3f,
    @location(2) tint: vec3f,
    @location(3) @interpolate(flat) style: f32,
    @location(4) @interpolate(flat) tintID: vec4f,
    @location(5) @interpolate(flat) surface: vec4f,
// @if texture_stream
    @location(6) uv: vec2f,
// @end
}
fn worldPosition(v: Vertex) -> vec3f {
    let p = vec4f(v.position,1);
    var w = vec3f(dot(v.r0,p), dot(v.r1,p), dot(v.r2,p));
    if v.tint.w == -4.0 && g.sky.z > 0.0 {
        let t = g.eye.w * 1.7;
        let wave = sin(dot(w.xz,vec2f(0.57,0.98))-t)
            + 0.6*sin(dot(w.xz,vec2f(-1.32,2.1))-t*1.36);
        w.z += g.sky.z * v.uv.x * (0.39*sin(t*3.1-v.uv.x*8.6+w.y*2.35)+0.23*wave);
        w.y += v.uv.x * 0.088 * sin(t*2.3+v.uv.x*5.0);
    }
    return w;
}
fn project(matrix: mat4x4f, p: vec3f) -> vec4f {
    // The Rust cameras use OpenGL's [-w,w] clip depth.
    let h = matrix * vec4f(p,1);
    return vec4f(h.xy, (h.z + h.w) * 0.5, h.w);
}
@vertex fn mesh(v: Vertex) -> Varyings {
// @if visibility_buffer
    return meshOutput(v);
}
fn meshOutput(v: Vertex) -> Varyings {
// @end
    let p = worldPosition(v);
    let cofactors = mat3x3f(cross(v.r1.xyz,v.r2.xyz), cross(v.r2.xyz,v.r0.xyz), cross(v.r0.xyz,v.r1.xyz));
    return Varyings(project(g.clip,p),p,safeUnit(v.normal*cofactors),v.tint.rgb,v.tint.w,v.tintID,v.surface,
// @if texture_stream
        v.uv,
// @end
    );
}
// @if terrain
@vertex fn ground(v: Vertex) -> Varyings {
    return Varyings(project(g.clip,v.position),v.position,v.normal,v.tint.rgb,-1,vec4f(0),vec4f(0),
// @if texture_stream
        v.uv,
// @end
    );
}
// @end
// @if shadows
@vertex fn nearDepth(v: Vertex) -> @builtin(position) vec4f {
    return project(g.shadow0,worldPosition(v));
}
@vertex fn farDepth(v: Vertex) -> @builtin(position) vec4f {
    return project(g.shadow1,worldPosition(v));
}
// @end

// @if shadow_pages
@group(0) @binding(4) var<uniform> pageXY: vec4f;
@vertex fn pageDepth(v: Vertex) -> @builtin(position) vec4f {
    let p = g.pageClip * vec4f(worldPosition(v),1);
    let xy = (p.xy-pageXY.xy-0.5)*(2.0*g.pageParams.x);
    return vec4f(xy,(p.z+p.w)*0.5,p.w);
}
// @end

// @if textures
@group(0) @binding(1) var diffuseMaps: texture_2d_array<f32>;
@group(0) @binding(2) var normalMaps: texture_2d_array<f32>;
@group(0) @binding(3) var materialSampler: sampler;
struct Material {
    base: vec3f,
    n: vec3f,
    roughness: f32,
}
fn planar(p: vec3f, axis: i32) -> vec2f {
    if axis == 0 {return p.zy;}
    if axis == 1 {return p.xz;}
    return p.xy;
}
fn triplanar(p: vec3f, dx: vec3f, dy: vec3f, n: vec3f, layer: i32, scale: f32) -> Material {
    var w = n*n;
    w = max(w*w-0.026,vec3f(0));
    w /= max(0.001, dot(w,vec3f(1)));
    var base = vec3f(0);
    var perturb = vec3f(0);
    var roughness = 0.0;
    for(var axis=0; axis<3; axis++){
        let weight = w[axis];
        if weight < 0.001 {continue;}
        let uv = planar(p,axis)*scale;
        let du = planar(dx,axis)*scale;
        let dv = planar(dy,axis)*scale;
        base += textureSampleGrad(diffuseMaps,materialSampler,uv,layer,du,dv).rgb*weight;
        let data = textureSampleGrad(normalMaps,materialSampler,uv,layer,du,dv).rgb;
        roughness += data.b*weight;
        let grad = vec3f((data.rg*2.0-1.0)*weight,0);
        perturb += select(select(grad,grad.xzy,axis==1),grad.zyx,axis==0);
    }
    return Material(base,safeUnit(n+1.12*(perturb-n*dot(n,perturb))),roughness);
}
// @end
struct GBuffer {
    @location(0) base: vec4f,
    @location(1) normalMaterial: vec4f,
    @location(2) metadata: vec4f,
}
@fragment fn material(v: Varyings) -> GBuffer {
// @if texture_stream
    let stx = dpdx(v.uv);
    let sty = dpdy(v.uv);
// @end
// @if textures
    let dx = dpdx(v.world);
    let dy = dpdy(v.world);
// @end
// @if visibility_buffer
    return shadeMaterial(v,
// @if texture_stream
        stx,sty,
// @end
// @if textures
        dx,dy,
// @end
    );
}
fn shadeMaterial(v: Varyings,
// @if texture_stream
    stx: vec2f, sty: vec2f,
// @end
// @if textures
    dx: vec3f, dy: vec3f,
// @end
) -> GBuffer {
// @end
    var n = safeUnit(v.normal);
    var base = v.tintID.rgb * v.tint;
    var rough = v.surface.x;
    var metal = v.surface.y;
    var glow = v.surface.z;
    var ao = 1.0;
// @if texture_stream
    if (v.style==0.0 || v.style==8.0 || v.style==9.0) && v.surface.w == -6.0 && g.tiled.x>0.0 {
        base *= streamedColor(v.uv,stx,sty);
    }
// @end
// @if textures
    if v.style == 0.0 && v.surface.w >= 0.0 {
        let sample = triplanar(v.world,dx,dy,n,i32(v.surface.w),select(0.276,0.63,v.surface.w==3.0));
        base *= sample.base;
        n = sample.n;
        rough = clamp(rough*sample.roughness*1.35,0.06,1.0);
    }
// @end
// @if terrain
    if v.style == -1.0 {
        let stage = g.options.y >= 1.5;
        let tile = floor(v.world.xz);
        let checker = 0.052 * fract(0.5 * (tile.x+tile.y));
        let rock = vec3f(0.35,0.325,0.32);
        let soil = select(vec3f(0.20,0.32,0.14),vec3f(0.73,0.42,0.23),g.options.y>=0.5);
        base = select(mix(rock,soil,smoothstep(0.56,0.93,n.y)),vec3f(0.39,0.44,0.49)+checker,stage);
        rough = 0.73;
// @if textures
        if !stage {
            let layer = select(select(1,2,g.options.y>=0.5),0,n.y<0.7);
            let sample = triplanar(v.world,dx,dy,n,layer,0.28);
            base = sample.base;
            n = sample.n;
            rough = sample.roughness;
        }
// @end
        ao = v.tint.r;
    }
// @end
    if v.style == -4.0 {
        rough = 0.8;
        glow = 0.0;
        metal = 0.0;
    }
    if v.style > 0.0 {
        let style = i32(v.style);
        if style != 4 && style != 6 && style < 8 {base = v.tint;}
        if style != 3 && style != 4 {glow = 0.0;}
        switch style {
            case 1: {rough=0.54; metal=0.31;}
            case 2: {rough=0.41; metal=0.84;}
            case 3, 4: {rough=0.24; metal=0.0;}
            case 5: {rough=0.82; metal=0.03;}
            case 7: {rough=0.58; metal=0.70;}
            default: {}
        }
    }
    let id = u32(v.tintID.a) & 65535u;
    var materialClass = 0.0;
// @if terrain
    if v.style == -1.0 && g.options.y > 1.5 {materialClass=2.0;}
// @end
// @if upscale
    let record = u32(v.tintID.a) >> 16u;
    if record>2u {materialClass=f32(record);}
// @end
    return GBuffer(vec4f(base,ao),
        vec4f(packNormal(n),clamp(rough,0.045,1.0),metal),
        vec4f(f32(id & 255u)/255.0,f32(id >> 8u)/255.0,log2(1.0+max(glow,0.0))*0.125,materialClass/255.0));
}
