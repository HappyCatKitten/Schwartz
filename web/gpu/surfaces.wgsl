// World materials from the surface_table ABI. Texture arrays share layer
// indices but preserve independent sizes, colour spaces and mip filters.
@group(0) @binding(33) var pigments: texture_2d_array<f32>;
@group(0) @binding(34) var reliefs: texture_2d_array<f32>;
@group(0) @binding(35) var masks: texture_2d_array<f32>;
@group(0) @binding(36) var decals: texture_2d_array<f32>;
@group(0) @binding(37) var lightmaps: texture_2d_array<f32>;
@group(0) @binding(38) var surfaceTable: texture_2d<f32>;
@group(0) @binding(64) var surfaceSampler: sampler;
@group(0) @binding(65) var atlasSampler: sampler;

fn surfaceRow(i: i32) -> vec4f {
    return textureLoad(surfaceTable,vec2i(i & 255,i >> 8u),0);
}
fn surfaceAxis(n: vec3f) -> vec3f {
    return select(vec3f(0,1,0),vec3f(0,0,1),abs(n.z)<0.95);
}
// @if canopy
fn crownSlope(p: vec3f, root: vec2f, axis: vec3f, height: f32) -> vec3f {
    let wind = vec2f(0.8,0.6);
    let across = vec2f(-0.6,0.8);
    let t = g.eye.w*g.canopy.z;
    let run = dot(root,wind);
    let lateral = dot(root,across);
    let swell = sin(0.39*run-0.92*t+0.48*sin(0.29*lateral+0.36*t));
    let wave = sin(0.94*run+0.38*lateral-2.21*t);
    let envelope = 0.30+0.70*(0.5+0.5*swell)*(0.5+0.5*swell);
    let flutter = sin(2.18*dot(p.xz,wind)+3.6*p.y-4.8*t);
    let lean = 0.40+0.79*swell+envelope*(1.12*wave+0.39*smoothstep(0.04,0.31,height)*flutter);
    let twist = 0.40*sin(lateral*0.63+run*0.27-1.42*t);
    let flow = wind*lean+across*twist;
    let bend = vec3f(flow.x,0,flow.y);
    return (bend-axis*dot(bend,axis))*(0.032*min(3.0,g.sky.z*g.canopy.y));
}
// @end

struct Placement {
    world: vec3f,
    normal: vec3f,
    tangent: vec4f,
}
fn surfacePlacement(v: Vertex, shadow: bool) -> Placement {
    var p = unbentPosition(v);
    let cofactors = mat3x3f(cross(v.r1.xyz,v.r2.xyz),cross(v.r2.xyz,v.r0.xyz),cross(v.r0.xyz,v.r1.xyz));
    var n = safeUnit(v.normal*cofactors);
    var signT = sign(v.tint.z);
// @if landscapes
// @if canopy
    var stem = vec3f(0);
    var slope = vec3f(0);
// @end
    if v.tintID.a == 60007.0 && v.tint.y > 0.0 {
        let root = vec2f(v.r0.w,v.r2.w);
// @if canopy
        var flexible = false;
        if any(g.canopy>vec4f(0)) && v.tint.w>=32.0 && v.tint.w<1056.0 {
            let at = 3*(i32(v.tint.w)-31);
            if (at >> 8u)<i32(textureDimensions(surfaceTable).y) {
                flexible = (i32(surfaceRow(at).x) & 384)!=0;
            }
        }
        if flexible {
            let up = vec3f(v.r0.y,v.r1.y,v.r2.y);
            stem = safeUnit(up);
            let h = v.tint.y*(1.0/0.032)*length(up);
            slope = crownSlope(p,root,stem,h);
            p += h*(slope-stem*(0.5*dot(slope,slope)));
            n = safeUnit(n-stem*dot(n,slope));
        } else
// @end
        {
            let phase = g.eye.w*1.72-dot(root,vec2f(0.73,0.85));
            let gust = sin(phase)+0.36*sin(phase*1.93+dot(p.xz,vec2f(1.43,2.4)));
            p += vec3f(0.71,0,0.55)*(g.sky.z*gust*v.tint.y);
        }
    }
// @end
// @if instancing
    let parity = select(1.0,-1.0,dot(v.r0.xyz,cofactors[0])<0.0);
    n *= parity;
    signT *= parity;
// @if landscapes
    if !shadow && v.tintID.a == 60007.0 && v.tint.x>0.0 {
        let yScale = length(vec3f(g.clip[0].y,g.clip[1].y,g.clip[2].y));
        let pixel = abs((g.clip*vec4f(p,1)).w)*2.0*g.size.w/max(0.01,yScale);
        p += n*clamp(v.tint.x*pixel-0.008,0.0,0.047);
    }
// @end
// @end
    var tangent = vec4f(0);
    if !shadow && v.tint.w>=32.0 {
        // A signed rotation about the normal leaves both UV sets intact.
        let u = safeUnit(cross(surfaceAxis(v.normal),v.normal));
        let a = abs(v.tint.z)-4.0;
        let t = cos(a)*u+sin(a)*cross(v.normal,u);
        var transformed = t*mat3x3f(v.r0.xyz,v.r1.xyz,v.r2.xyz);
// @if canopy
        transformed += slope*dot(transformed,stem);
// @end
        tangent = vec4f(safeUnit(transformed),signT);
    }
    return Placement(p,n,tangent);
}

struct Coverage {
    opacity: f32,
    cutoff: f32,
    mode: i32,
}
const SURFACE_BIAS = 0.840896415; // exp2(-0.25)
fn clippedSurface(c: Coverage, width: f32, pos: vec2f, height: f32, shadow: bool) -> bool {
    if (c.mode & 1)==0 { return false; }
    var threshold = c.cutoff;
// @if canopy
    if (c.mode & 384)!=0 && g.canopy.w>0.0 {
        let pixel = vec2f(pos.x,height-pos.y);
        let grain = fract(52.982*fract(dot(pixel,vec2f(0.06711056,0.00583715))));
        var phase = 0.0;
// @if taa
        if !shadow { phase = g.outputGrid.z*g.size.x; }
// @end
        threshold += min(0.20,0.43*width)*g.canopy.w*(fract(grain+phase)-0.5);
    }
// @end
    return c.opacity<threshold;
}
fn depthCoverage(uv: vec2f, style: f32, dx: vec2f, dy: vec2f, shadow: bool) -> Coverage {
    if style<32.0 || style>=32.0+surfaceRow(0).x {return Coverage();}
    let at = 1+3*(i32(style)-32);
    let flags = surfaceRow(at+2);
    let mode = i32(flags.x);
    if (mode & 1)==0 {return Coverage();}
    let layer = i32(surfaceRow(at).w);
    if layer<0 {return Coverage();}
    var bias = select(SURFACE_BIAS,1.0,shadow);
// @if canopy
    if (mode & 384)!=0 && g.canopy.w>0.0 { bias=SURFACE_BIAS; }
// @end
    let value = textureSampleGrad(masks,surfaceSampler,uv*flags.zw,layer,dx*flags.zw*bias,dy*flags.zw*bias);
    return Coverage(value.a,flags.y,mode);
}

struct Imported {
    n: vec3f,
    albedo: vec3f,
    rough: f32,
    metal: f32,
    light: vec3f,
    ao: f32,
    kind: f32,
    baked: vec4f,
// @if material_layers
    optics: vec4f,
    water: f32,
// @end
    cover: Coverage,
}
fn applyPaint(s: ptr<function,Imported>, first: i32, count: i32, p: vec3f, dx: vec3f, dy: vec3f) {
    for(var i=0;i<count;i++){
        let at = i32(surfaceRow(first+(i >> 2u))[i & 3]);
        let a = surfaceRow(at);
        let b = surfaceRow(at+1);
        let c = surfaceRow(at+2);
        let q = vec4f(p,1)*mat3x4f(a,b,c);
// @if material_layers
        // Integrate the projected box against the pixel footprint. The
        // upper bound also covers a decal entirely inside a single pixel.
        let axes = mat3x3f(a.xyz,b.xyz,c.xyz);
        let width = max(vec3f(0.0001),abs(dx*axes)+abs(dy*axes));
        let span = clamp((1.0-abs(q))/width+0.5,vec3f(0),min(vec3f(1),2.0/width));
        if any(span<=vec3f(0)) {continue;}
        let center = 0.5*(max(vec3f(-1),q-0.5*width)+min(vec3f(1),q+0.5*width));
// @else
        if any(abs(q)>vec3f(1)) { continue; }
// @end
        let tint = surfaceRow(at+3);
        let emission = surfaceRow(at+4);
        let edge = surfaceRow(at+5);
        let scale = vec2f(0.5,-0.5);
// @if material_layers
        let uv = 0.5+scale*center.yz;
// @else
        let uv = 0.5+scale*q.yz;
// @end
        let projectors = mat2x3f(b.xyz,c.xyz);
        let rgba = textureSampleGrad(decals,atlasSampler,uv,i32(tint.a),
                                     scale*(dx*projectors),scale*(dy*projectors));
        // Premultiplied glyph edges must be unscaled before projector fade.
        let ink = select(rgba.rgb,min(vec3f(1),rgba.rgb/max(rgba.a,1.0/255.0)),edge.y>0.0);
// @if material_layers
        var opacity = rgba.a*span.x*span.y*span.z;
        if edge.x>0.0 {opacity*=saturate((1.0-abs(center.x))*edge.x);}
        if edge.z>0.0 {
            let cosine = abs(dot((*s).n,safeUnit(a.xyz)));
            opacity *= smoothstep(0.0,edge.z,cosine);
        }
        let preserve = 1.0-opacity*saturate(edge.w);
        (*s).optics *= vec4f(preserve,1,preserve,1);
        (*s).water *= preserve;
// @else
        let opacity = rgba.a*select(1.0,saturate((1.0-abs(q.x))*edge.x),edge.x>0.0);
// @end
        (*s).albedo = mix((*s).albedo,tint.rgb*ink,opacity);
        (*s).light += emission.rgb*ink*opacity;
        (*s).rough = mix((*s).rough,select(emission.a,ink.r,emission.a<0.0),opacity);
        (*s).metal *= 1.0-opacity;
    }
}
// @if landscapes
@group(0) @binding(42) var paintWeights: texture_2d_array<f32>;
fn groundLayers(s: ptr<function,Imported>, v: Varyings, dx: vec2f, dy: vec2f, ax: vec2f, ay: vec2f) {
    var paint = textureSampleGrad(paintWeights,atlasSampler,v.tint.xy,0,ax,ay);
    paint.a = max(0.0,paint.a-1.0/255.0);
    let residual = max(0.0,1.0-dot(paint,vec4f(1)));
    var sum = 0.0;
    var shift = vec2f(0);
    var base = vec4f(0);
    var props = vec2f(0);
    for(var i=0;i<i32(land[1].z);i++){
        var coverage = residual;
        var scale = land[1].w;
        if i<4 {coverage=paint[i]; scale=land[2][i];}
        if coverage<0.001 { continue; }
        let st = v.uv*scale;
        let a = textureSampleGrad(pigments,surfaceSampler,st,i,dx*scale,dy*scale);
        let b = textureSampleGrad(reliefs,surfaceSampler,st,i,dx*scale,dy*scale);
        var weight = coverage;
        if coverage<0.999 {
            let h = textureSampleGrad(masks,surfaceSampler,st,i,dx*scale,dy*scale).r;
            weight *= 0.65+0.7*h;
        }
        base += weight*a;
        shift += weight*(2.0*b.xy-1.0);
        props += weight*b.zw;
        sum += weight;
    }
    let inv = 1.0/max(sum,0.0001);
    let q = v.world.xz;
    let grain = valueNoise(0.021*q)*0.9+valueNoise(0.163*q)*0.65+valueNoise(q*0.811)*0.31;
    (*s).albedo = base.rgb*(inv*(0.78+0.23*grain));
    (*s).rough = props.x*inv;
    (*s).metal = props.y*inv;
    (*s).ao = base.a*inv;
    shift *= inv;
    let n = (*s).n;
    let t = safeUnit(vec3f(1,0,0)-n.x*n);
    (*s).n = safeUnit(n*sqrt(max(0.025,1.0-dot(shift,shift)))+shift.x*t+shift.y*cross(t,n));
}
// @end
// @if canopy
fn plantTransfer(mode: i32, base: vec3f, mask: vec3f) -> vec3f {
    let dye = sqrt(max(base,vec3f(0)));
    if (mode & 512)==0 {return min(vec3f(1),mask+0.09*dye);}
    let petal = select(0.0,smoothstep(0.18,0.75,mask.g),(mode & 256)!=0);
    let spectrum = mix(vec3f(0.76,0.88,0.48),vec3f(1.0,0.79,0.56),petal);
    let power = mix(0.14,0.92,saturate(mask.b));
    return min(vec3f(1),dye*spectrum*power*(1.0+0.38*petal));
}
// @end
fn surfaceNormal(n: vec3f, tangent: vec4f, xy: vec2f, scale: f32) -> vec3f {
    var t = tangent.xyz-n*dot(n,tangent.xyz);
    if dot(t,t)<1.e-8 { t=cross(surfaceAxis(n),n); }
    t = safeUnit(t);
    let b = cross(n,t)*select(1.0,-1.0,tangent.w<0.0);
    return safeUnit(n*sqrt(max(0.001,1.0-dot(xy,xy)))+(t*xy.x+b*xy.y)*scale);
}
fn surfaceLighting(at: vec2f, layer: i32, local: bool, n: vec3f) -> vec4f {
    let atlas = textureSampleLevel(lightmaps,atlasSampler,at,layer,0.0);
    let baked = vec4f(atlas.rgb,0.006+0.49*atlas.a);
    if !local {return baked;}
    let lamp = textureSampleLevel(lightmaps,atlasSampler,at,layer+1,0.0).rgb;
    var bounced = (exp2(lamp*14.0)-1.0)/32.0;
    let sky = vec3f(0.49,0.70,0.96)*atlas.r;
    let fill = mix(vec3f(0.025,0.034,0.049),vec3f(0.08,0.084,0.085),n.y*0.5+0.5)*atlas.a;
    bounced += (sky+fill)*skyLight()+g.sunlight.rgb*g.sun.w*atlas.b*atlas.b/3.14159265;
    return vec4f(log2(1.0+32.0*bounced)/14.0,0.5+0.5*specularVisibility(baked));
}

// All samples use explicit gradients. The exact same material path accepts
// either raster derivatives or helper lanes on a visibility triangle.
fn importSurface(v: Varyings, ux: vec2f, uy: vec2f, dx: vec3f, dy: vec3f,
                 ax: vec2f, ay: vec2f, mirror: bool) -> Imported {
    var s: Imported;
    s.n = safeUnit(v.normal);
    s.ao = 1.0;
    if v.style<32.0 {return s;}
    let header = surfaceRow(0);
    let index = i32(v.style)-32;
    if index>=i32(header.x) {
        s.albedo = linearize(v.tintID.rgb);
        s.rough = v.surface.x;
        s.metal = v.surface.y;
        return s;
    }
    let offset = 1+3*index;
    let color = surfaceRow(offset);
    let props = surfaceRow(offset+1);
    let flags = surfaceRow(offset+2);
    let mode = i32(flags.x);
    let geometric = s.n;
    s.albedo = color.rgb;
    s.light = s.albedo*props.w;
    s.rough = props.y;
    s.metal = props.z;
// @if canopy
    let plant = (mode & 384)!=0 && g.canopy.x>0.0;
    var transfer = vec3f(0);
// @end
// @if landscapes
    if (mode & 32)!=0 {groundLayers(&s,v,ux,uy,ax,ay);}
    else
// @end
    if color.w>=0.0 {
        let layer = i32(color.w);
        let st = v.uv*flags.zw;
        let sx = ux*flags.zw;
        let sy = uy*flags.zw;
        let a = textureSampleGrad(pigments,surfaceSampler,st,layer,sx*SURFACE_BIAS,sy*SURFACE_BIAS);
        let b = textureSampleGrad(reliefs,surfaceSampler,st,layer,sx,sy);
        let c = textureSampleGrad(masks,surfaceSampler,st,layer,sx*SURFACE_BIAS,sy*SURFACE_BIAS);
        s.cover = Coverage(c.a,flags.y,mode);
        s.albedo *= a.rgb;
        s.ao = a.a;
        if (mode & 2)!=0 {s.albedo *= c.a;}
// @if canopy
        transfer = c.rgb;
// @end
        s.light = c.rgb*props.w;
// @if landscapes
        if land[1].x>0.0 {s.light=linearize(c.rgb)*props.w;}
// @end
        s.rough *= b.z;
        s.metal *= b.w;
        s.n = surfaceNormal(s.n,v.tangent,b.xy*2.0-1.0,props.x);
    }
// @if material_layers
    let extra = i32(surfaceRow(i32(header.y)).x);
    if extra>0 {
        let start = extra+3*index;
        s.optics = surfaceRow(start);
        let detail = surfaceRow(start+1);
        let blend = surfaceRow(start+2);
        s.water = blend.w;
        if detail.x>=0.0 {
            let tile = i32(detail.x);
            let at = v.uv*detail.yz;
            let tx = ux*detail.yz;
            let ty = uy*detail.yz;
            let relief = textureSampleGrad(reliefs,surfaceSampler,at,tile,tx,ty);
            // Reorient the detail slope about the already perturbed normal.
            if detail.w>0.0 {s.n = surfaceNormal(s.n,v.tangent,relief.xy*2.0-1.0,detail.w);}
            if blend.x>0.0 {
                let top = textureSampleGrad(pigments,surfaceSampler,at,tile,tx,ty);
                let height = textureSampleGrad(masks,surfaceSampler,at,tile,tx,ty).a;
                let w = blend.x*exp2(4.0*blend.y*(height-blend.z));
                let mask = w/(1.0-blend.x+w);
                s.albedo = mix(s.albedo,top.rgb,mask);
                s.ao = mix(s.ao,top.a,mask);
                let r = mix(pow(saturate(s.rough),4.0),pow(relief.z,4.0),mask);
                s.rough = sqrt(sqrt(r));
                s.metal = mix(s.metal,relief.w,mask);
                s.optics *= vec4f(1.0-mask,1,1.0-mask,1);
            }
        }
        s.albedo *= 1.0-0.29*s.water*(1.0-saturate(s.metal));
    }
// @end
    s.albedo *= v.tintID.rgb;
    var twoSided = (mode & 68)!=0;
// @if canopy
    twoSided = twoSided || plant;
// @end
    if twoSided {
        var eye = g.eye.xyz-v.world;
// @if water
        if mirror {eye.y=2.0*g.lake.x-g.eye.y-v.world.y;}
// @end
        if dot(geometric,eye)<0.0 {s.n = -s.n;}
// @if canopy
        if plant {
            let view = safeUnit(eye);
            s.n = safeUnit(s.n+view*max(0.028-dot(s.n,view),0.0));
        }
// @end
        if (mode & 4)!=0 {s.kind=1.0;}
    }
    if (mode & 8)!=0 {s.light *= max(0.0,sin(6.2831853*g.eye.w));}
    let id = i32(u32(v.tintID.a)&65535u);
    if id<=i32(header.z) {
        let row = i32(header.y)+2*id;
        let refs = surfaceRow(row+1);
        if refs.w>0.0 {
            if refs.y>0.0 {applyPaint(&s,i32(refs.x),i32(refs.y),v.world,dx,dy);}
            if refs.z>=0.0 {
                let rect = surfaceRow(row);
                s.baked = surfaceLighting(rect.xy+v.tint.xy*rect.zw,i32(refs.z),refs.w>1.0,s.n);
            }
        }
    }
    if (mode & 16)!=0 && header.w>0.0 {
        let q = v.world.xz;
        let warp = vec2f(valueNoise(q*0.71),valueNoise(q*0.47+19.0));
        let puddle = valueNoise(q*0.53+warp*0.85)*0.65+0.24*valueNoise(q*1.52)+0.11*valueNoise(q*6.51);
        let wet = saturate(header.w)*smoothstep(0.2,0.8,s.n.y);
        let still = smoothstep(0.45,0.56,puddle)*wet;
// @if material_layers
        s.water = max(s.water,still);
// @end
        s.rough = mix(s.rough,mix(0.32,0.08,still),wet);
        s.albedo *= 1.0-0.33*wet;
        s.n = safeUnit(mix(s.n,vec3f(0,1,0),0.91*still));
// @if weather
        let ripple = weatherRipples(q,distance(v.world,g.eye.xyz));
        s.n = safeUnit(s.n+vec3f(ripple.x,0,ripple.y)*(0.08+0.39*still));
// @end
    }
// @if canopy
    if plant && s.baked.a==0.0 {
        s.baked = vec4f(plantTransfer(mode,s.albedo,transfer),0);
        s.kind = 1.0;
    }
// @end
    return s;
}

fn normalSpread(nx: vec3f, ny: vec3f) -> f32 {
    return min(0.0081,(dot(nx,nx)+dot(ny,ny))/24.0);
}
fn surfaceBuffer(v: Varyings, s: Imported, variance: f32) -> GBuffer {
    let alpha = saturate(s.rough)*saturate(s.rough);
    let rough = sqrt(sqrt(min(1.0,alpha*alpha+variance)));
    let strength = max(max(s.light.r,s.light.g),s.light.b);
    var albedo = s.albedo;
    var baked = s.baked;
    var kind = s.kind;
// @if upscale
    let record = u32(v.tintID.a) >> 16u;
    if record>2u {kind=f32(record);}
// @end
    if strength>0.0001 {
        let chroma = s.light/strength;
        // Unbaked pixels can retain full chromaticity and motion IDs
        // together. Canopy transfer owns the unbaked RGB when enabled.
        var spare = baked.a==0.0 && s.kind==0.0;
// @if canopy
        spare = spare && g.canopy.x==0.0;
// @end
        if spare {
            baked = vec4f(chroma,0);
        } else if kind==0.0 {
            // Reserve 195..254 for emission chromaticity. The three outer
            // faces of a 5x6x4 RGB lattice have exactly 60 distinct colours.
            let q = floor(sqrt(saturate(chroma))*vec3f(4,5,3)+0.5);
            if q.g==5.0 { kind=195.0+4.0*q.r+q.b; }
            else if q.r==4.0 { kind=215.0+4.0*q.g+q.b; }
            else { kind=235.0+4.0*q.g+q.r; }
        } else {
            // Motion and foliage already need this byte.
            albedo = mix(albedo,chroma,min(1.0,strength*3.0));
        }
    }
    let c = max(vec3f(0),albedo);
    let base = select(12.92*c,1.055*pow(c,vec3f(1.0/2.4))-0.055,c>=vec3f(0.0031308));
    var ao = s.ao;
// @if instancing
    if v.tintID.a==60007.0 {ao *= v.surface.y;}
// @end
    let id = u32(v.tintID.a) & 65535u;
    let normal = select(s.n,vec3f(0,1,0),dot(s.n,s.n)<0.01);
// @if material_layers
    // Irradiance, canopy transfer and emissive chroma retain priority.
    if all(baked==vec4f(0)) && s.kind==0.0 {
        baked = encodeLayer(normal,v.tangent.xyz,s.optics,s.water,variance);
    }
// @end
    return GBuffer(vec4f(base,ao),vec4f(packNormal(normal),clamp(rough,0.045,1.0),s.metal),
        vec4f(f32(id & 255u)/255.0,f32(id >> 8u)/255.0,log2(1.0+max(0.0,strength))*0.125,kind/255.0),
        baked);
}
