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
// @if mesh_uv
    @location(6) uv: vec2f,
// @end
// @if surfaces
    @location(7) tangent: vec4f,
// @end
// @if mesh_local
    @location(8) local: vec3f,
// @end
// @if coatings
    @location(9) localNormal: vec3f,
// @end
}
// @if surfaces
fn worldPosition(v: Vertex) -> vec3f {
    return surfacePlacement(v,false).world;
}
fn unbentPosition(v: Vertex) -> vec3f {
// @else
fn worldPosition(v: Vertex) -> vec3f {
// @end
    let p = vec4f(v.position,1);
    var w = vec3f(dot(v.r0,p), dot(v.r1,p), dot(v.r2,p));
    if v.tint.w == -4.0 && g.sky.z > 0.0 {
        let t = g.eye.w * 1.7;
        let wave = sin(dot(w.xz,vec2f(0.57,0.98))-t)
            + 0.6*sin(dot(w.xz,vec2f(-1.32,2.1))-t*1.36);
        w.z += g.sky.z * v.uv.x * (0.39*sin(t*3.1-v.uv.x*8.6+w.y*2.35)+0.23*wave);
        w.y += v.uv.x * 0.088 * sin(t*2.3+v.uv.x*5.0);
    }
// @if flora
    if v.tint.w<=-2.0 && v.tint.w!= -4.0 { return windPlacement(v,w); }
// @end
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
// @else
// @if water
    return meshOutput(v);
}
fn meshOutput(v: Vertex) -> Varyings {
// @end
// @end
// @if surfaces
    let place = surfacePlacement(v,false);
    return Varyings(project(g.clip,place.world),place.world,place.normal,v.tint.rgb,v.tint.w,v.tintID,v.surface,
// @else
    let p = worldPosition(v);
    let cofactors = mat3x3f(cross(v.r1.xyz,v.r2.xyz), cross(v.r2.xyz,v.r0.xyz), cross(v.r0.xyz,v.r1.xyz));
// @if instancing
    let parity = select(1.0, -1.0, dot(v.r0.xyz, cofactors[0]) < 0.0);
    return Varyings(project(g.clip,p),p,safeUnit(v.normal*cofactors)*parity,v.tint.rgb,v.tint.w,v.tintID,v.surface,
// @else
    return Varyings(project(g.clip,p),p,safeUnit(v.normal*cofactors),v.tint.rgb,v.tint.w,v.tintID,v.surface,
// @end
// @end
// @if mesh_uv
        v.uv,
// @end
// @if surfaces
        place.tangent,
// @end
// @if mesh_local
        v.position,
// @end
// @if coatings
        v.normal,
// @end
    );
}
// @if terrain
@vertex fn ground(v: Vertex) -> Varyings {
    return Varyings(project(g.clip,v.position),v.position,v.normal,v.tint.rgb,-1,vec4f(0),vec4f(0),
// @if mesh_uv
        v.uv,
// @end
// @if surfaces
        vec4f(0),
// @end
// @if mesh_local
        v.position,
// @end
// @if coatings
        v.normal,
// @end
    );
}
// @end
// @if shadows
// @if cutout
@vertex fn nearDepth(v: Vertex) -> SurfaceDepth {
    return SurfaceDepth(project(g.shadow0,casterPosition(v)),v.uv,v.tint.w,g.debug.w);
}
@vertex fn farDepth(v: Vertex) -> SurfaceDepth {
    return SurfaceDepth(project(g.shadow1,casterPosition(v)),v.uv,v.tint.w,g.debug.w);
}
// @else
@vertex fn nearDepth(v: Vertex) -> @builtin(position) vec4f {
    return project(g.shadow0,worldPosition(v));
}
@vertex fn farDepth(v: Vertex) -> @builtin(position) vec4f {
    return project(g.shadow1,worldPosition(v));
}
// @end
// @end

// @if shadow_pages
@group(0) @binding(4) var<uniform> pageXY: vec4f;
fn tilePosition(p:vec2f)->vec2f {
// @if stable_sun
    if pageXY.x>=16.0 {
        let header=g.pageTable[63];
        let q=(p+bitcast<vec2f>(header.xy))/bitcast<f32>(header.z);
        return (q-(pageXY.xy-vec2f(16,0))-0.5)*(2.0*g.pageParams.x);
    }
// @end
    return (p-pageXY.xy-0.5)*(2.0*g.pageParams.x);
}
// @if cutout
@vertex fn pageDepth(v: Vertex) -> SurfaceDepth {
    let p = g.pageClip * vec4f(casterPosition(v),1);
    let xy = tilePosition(p.xy);
    return SurfaceDepth(vec4f(xy,(p.z+p.w)*0.5,p.w),v.uv,v.tint.w,1.0/g.pageParams.z);
}
// @else
@vertex fn pageDepth(v: Vertex) -> @builtin(position) vec4f {
    let p = g.pageClip * vec4f(worldPosition(v),1);
    let xy = tilePosition(p.xy);
    return vec4f(xy,(p.z+p.w)*0.5,p.w);
}
// @end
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
fn triplanar(p:vec3f,dx:vec3f,dy:vec3f,n:vec3f,sourceLayer:i32,scale:f32,bump:f32) -> Material {
    let layer = sourceLayer;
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
    return Material(base,safeUnit(n+bump*(perturb-n*dot(n,perturb))),roughness);
}
// @end
struct GBuffer {
    @location(0) base: vec4f,
    @location(1) normalMaterial: vec4f,
    @location(2) metadata: vec4f,
// @if layer_target
    @location(3) irradiance: vec4f,
// @end
}
@fragment fn material(v: Varyings) -> GBuffer {
// @if water
    return commonMaterial(v,false);
}
@fragment fn mirrorMaterial(v: Varyings) -> GBuffer {
    return commonMaterial(v,true);
}
fn commonMaterial(v: Varyings, mirror: bool) -> GBuffer {
// @else
// @if surfaces
    let mirror = false;
// @end
// @end
// @if mesh_uv
    let stx = dpdx(v.uv);
    let sty = dpdy(v.uv);
// @end
// @if coatings
    let localX = dpdx(v.local);
    let localY = dpdy(v.local);
// @end
// @if stellar
    let localWidth = fwidth(v.local);
    let starNormal = safeUnit(v.normal);
    let bend = stellarBend(dpdx(starNormal),dpdy(starNormal));
// @end
// @if mesh_dx
    let dx = dpdx(v.world);
    let dy = dpdy(v.world);
// @end
// @if surfaces
    // Take all derivatives before rejecting any alpha-test helper lane.
    let sample = importSurface(v,stx,sty,dx,dy,dpdx(v.tint.xy),dpdy(v.tint.xy),mirror);
    let variance = normalSpread(dpdx(sample.n),dpdy(sample.n));
    let width = fwidth(sample.cover.opacity);
// @end
// @if water
    if mirror && v.world.y<g.lake.x-0.04 {discard;}
// @if weather
    if mirror && g.lake.z>1.5 && g.lake.z<2.5 && v.world.y<g.lake.x-0.001 {discard;}
// @end
// @end
// @if surfaces
    if v.style >= 32.0 {
        if clippedSurface(sample.cover,width,v.pos.xy,g.size.y,false) { discard; }
        return surfaceBuffer(v,sample,variance);
    }
// @end
// @if visibility_buffer
    return shadeMaterial(v,
// @if stellar
        localWidth,bend,
// @end
// @if mesh_uv
        stx,sty,
// @end
// @if mesh_dx
        dx,dy,
// @end
// @if coatings
        localX,localY,
// @end
    );
}
fn shadeMaterial(v: Varyings,
// @if stellar
    localWidth: vec3f, bend: f32,
// @end
// @if mesh_uv
    stx: vec2f, sty: vec2f,
// @end
// @if mesh_dx
    dx: vec3f, dy: vec3f,
// @end
// @if coatings
    localX: vec3f, localY: vec3f,
// @end
) -> GBuffer {
// @end
    var n = safeUnit(v.normal);
    var base = v.tintID.rgb * v.tint;
    var rough = v.surface.x;
    var metal = v.surface.y;
    var glow = v.surface.z;
    var ao = 1.0;
// @if material_layers
    var layerData = vec4f(0);
// @end
// @if texture_stream
// @if material_tiles
    if (v.style==0.0 || v.style==8.0 || v.style==9.0) && v.surface.w <= -6.0 && g.tiled.w>=4.0 {
        streamedMaterial(u32(-6.0-v.surface.w),v.uv,stx,sty,dx,dy,&base,&n,&rough,&metal,&glow,&ao);
    } else
// @end
    if (v.style==0.0 || v.style==8.0 || v.style==9.0) && v.surface.w == -6.0 && g.tiled.x>0.0 {
        base *= streamedColor(v.uv,stx,sty);
    }
// @end
// @if finishes
    if (v.style == 0.0 || v.style == 8.0 || v.style == 9.0) && v.surface.w < -1.5 && v.surface.w > -5.5 {
        finishSurface(v.surface.w, v.world, max(length(dx),length(dy)), &base, &n, &rough);
    }
// @end
// @if textures
    if (v.style == 0.0 || v.style == 8.0 || v.style == 9.0) && v.surface.w >= 0.0 {
        let p=v.world;
        var m=triplanar(p,dx,dy,n,i32(v.surface.w),select(0.276,0.63,v.surface.w==3.0),1.12);
        if v.surface.w==0.0 {
            let flow=p.xz*0.49+p.y*vec2f(0.18,0.42);
            let fleck=valueNoise(flow*4.9);
            let crag=valueNoise(flow*0.48+0.48*fleck);
            let strata=valueNoise(vec2f(0.22*(p.x+p.z),p.y*1.6)+0.4*crag);
            m.base*=(0.88+0.49*crag+0.29*strata+0.15*fleck)*vec3f(0.96,1.02,1.09);
            let moss=smoothstep(0.47,1.15,n.y+crag*0.39+0.2*(fleck-0.7))*
                smoothstep(0.92,2.4,p.y-g.lake.x)*smoothstep(0.2,0.88,crag);
            m.base=mix(m.base,m.base*vec3f(1.09,1.17,0.71)+vec3f(0.056,0.093,0.012),moss);
        }
        base *= m.base;
        n = m.n;
        rough = clamp(rough*m.roughness*1.35,0.06,1.0);
        if g.lake.z>0.5 {
            let wet=1.0-smoothstep(0.0,0.98,p.y-g.lake.x+0.25*valueNoise(p.xz*2.7));
            base*=1.0-0.32*wet;
            rough=mix(rough,0.17,wet);
        }
    }
// @end
// @if coatings
    if v.style == 8.0 || v.style == 9.0 {
        let glass = v.style == 9.0;
        if glass && any(v.tint < vec3f(0.999)) { base = v.tint; }
        coatSurface(glass, v, dx, dy, localX, localY, &n, &base, &rough, &metal);
// @if material_layers
        var water = 0.0;
// @if weather
        water = g.weather.y*(0.69+0.31*g.weather.x);
// @end
        if !glass {layerData=encodeLayer(n,dx,vec4f(0.9,0.17,0,0),water,0.0);}
// @end
    }
// @end
// @if terrain
    if v.style == -1.0 {
// @if textures
        let ground=groundMaterial(v.world,dx,dy,n,v.uv);
        base=ground.base;
        n=ground.n;
        rough=ground.roughness;
// @else
        let stage = g.options.y >= 1.5;
        let tile = floor(v.world.xz);
        let checker = 0.052 * fract(0.5 * (tile.x+tile.y));
        let pattern=valueNoise(v.world.xz*0.52)*0.07+valueNoise(v.world.xz*0.067)*0.18;
        let rock = vec3f(0.35,0.325,0.32)+pattern;
        let soil = select(vec3f(0.20,0.32,0.14),vec3f(0.73,0.42,0.23),g.options.y>=0.5);
        base = select(mix(rock,soil*(0.75+pattern),smoothstep(0.56,0.93,n.y)),vec3f(0.39,0.44,0.49)+checker,stage);
        rough = 0.73;
// @end
        ao = v.tint.r;
    }
// @end
// @if flora
    if v.style<=-2.0 {
        shadePlant(v,stx,sty,&n,&base,&ao);
        rough = 0.8;
        glow = 0.0;
        metal = 0.0;
        if v.style== -4.0 {
            n = safeUnit(cross(dy,dx));
            base *= 0.79+0.21*sin(v.uv.x*30.0);
        }
    }
// @else
    if v.style == -4.0 {
        rough = 0.8;
        glow = 0.0;
        metal = 0.0;
    }
// @end
// @if material_graph
    // @material_styles
// @end
    if v.style > 0.0 && v.style!=8.0 && v.style!=9.0 {
        let style = i32(v.style);
        if style != 4 && style != 6 {base = v.tint;}
        if style != 3 && style != 4 {glow = 0.0;}
        let dist=distance(g.eye.xyz,v.world);
        switch style {
            case 1: {rough=0.54; metal=0.31;}
            case 2: {rough=0.41; metal=0.84;}
            case 3, 4: {rough=0.24; metal=0.0;}
            case 5: {rough=0.82; metal=0.03;}
            case 7: {
                let grid=abs(fract(v.world.xz*vec2f(23,7))-0.5);
                let slit=smoothstep(0.45,0.49,max(grid.x,grid.y));
                base*=mix(0.48+0.52*slit,0.87,smoothstep(3.0,16.0,dist));
                rough=0.58; metal=0.70;
            }
            default: {}
        }
// @if textures
        if style!=3 && style!=4 && style!=5 && dist<185.0 {
            let rust=triplanar(v.world,dx,dy,n,3,0.37,0.59);
            let dirt=0.65*rust.base.r+0.35*valueNoise(v.world.xz*0.84+v.world.y*0.51);
            let wear=smoothstep(0.47,0.69,dirt)*0.74;
            base=mix(base*clamp(0.56+0.97*dirt,0.41,1.28),rust.base,wear);
            rough=mix(rough,0.81,wear);
            n=rust.n;
        }
// @end
    }
// @if stellar
    if g.star.w>0.0 && v.style>0.0 && v.style<=16.0 {
        let cellFootprint = abs(stx)+abs(sty);
        solarFinish(v.style,v.local,localWidth,v.uv,cellFootprint,dot(n,safeUnit(g.eye.xyz-v.world)),
                    stx,sty,dx,dy,&n,&base,&rough,&metal,&glow,&ao);
        rough = stellarRoughness(rough,metal,cellFootprint,bend);
    }
// @end
    let id = u32(v.tintID.a) & 65535u;
    var materialClass = 0.0;
// @if flora
    if v.style== -2.0 || v.style== -3.0 || v.style== -5.0 || v.style== -6.0 { materialClass=1.0; }
// @end
// @if terrain
    if v.style == -1.0 && g.options.y > 1.5 {materialClass=2.0;}
// @end
// @if upscale
    let record = u32(v.tintID.a) >> 16u;
    if record>2u {materialClass=f32(record);}
// @end
    return GBuffer(vec4f(base,ao),
        vec4f(packNormal(n),clamp(rough,0.045,1.0),metal),
// @if layer_target
        vec4f(f32(id & 255u)/255.0,f32(id >> 8u)/255.0,log2(1.0+max(glow,0.0))*0.125,materialClass/255.0),
// @if material_layers
        layerData);
// @else
        vec4f(0));
// @end
// @else
        vec4f(f32(id & 255u)/255.0,f32(id >> 8u)/255.0,log2(1.0+max(glow,0.0))*0.125,materialClass/255.0));
// @end
}
