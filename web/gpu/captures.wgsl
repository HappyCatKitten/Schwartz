// SCRE v1. The host writes file rows in atlas order, including two texels
// of cross-face gutters per side. These are data UVs, not framebuffer UVs.
@group(0) @binding(70) var captureAtlas: texture_2d<f32>;

fn captureCoord(d: vec3f, index: u32, level: u32) -> vec2f {
    let a = abs(d);
    var face: u32;
    var p: vec2f;
    if a.x>=max(a.y,a.z) {
        face = select(1u,0u,d.x>0.0);
        p = vec2f(select(-d.z,d.z,d.x>0.0),d.y)/max(1.e-6,a.x);
    } else if a.y>=a.z {
        face = select(3u,2u,d.y>0.0);
        p = vec2f(d.x,select(-d.z,d.z,d.y>0.0))/a.y;
    } else {
        face = select(5u,4u,d.z>0.0);
        p = vec2f(select(d.x,-d.x,d.z>0.0),d.y)/a.z;
    }
    let width = u32(g.captureInfo.y);
    let tile = width+4u;
    let side = width>>level;
    var origin = vec2u(0,2u*index*tile);
    if level>0u {origin.x += 3u*tile;}
    if level==2u || level==3u {origin.y += width+8u;}
    if level==3u {origin.y += width/2u+8u;}
    if level>=4u {origin.x += 3u*(width/2u+4u);}
    if level==5u {origin.y += width/8u+8u;}
    origin += vec2u(face%3u,face/3u)*(side+4u);
    let st = vec2f(origin)+2.0+(0.5+0.5*p)*f32(side);
    return st/vec2f(textureDimensions(captureAtlas));
}

fn captureLevel(r: f32) -> f32 {
    if r<=0.16 {return r/0.16;}
    if r<=0.29 {return 1.0+(r-0.16)/0.13;}
    if r<=0.43 {return 2.0+(r-0.29)/0.14;}
    if r<=0.59 {return 3.0+(r-0.43)/0.16;}
    return min(5.0,4.0+(r-0.59)/0.19);
}

fn captureSample(id: u32, point: vec3f, ray: vec3f, level: f32) -> vec3f {
    let delta = point-g.captureBox[id].xyz;
    let bounds = g.captureExtent[id].xyz;
    let local = clamp(delta,-bounds*0.996,bounds*0.996);
    let direction = select(vec3f(-1),vec3f(1),ray>=vec3f(0));
    let t = (bounds-local*direction)/max(vec3f(0.00001),abs(ray));
    var d = local+ray*min(t.x,min(t.y,t.z));
    if level<2.6 {
        // Refine sharp reflections using the radial hit stored in alpha.
        // Fade back to the proxy when a foreground cutout disagrees.
        let depth = 64.0*textureSampleLevel(captureAtlas,linearFilter,captureCoord(d,id,0u),0).a;
        let b = dot(local,ray);
        let h = depth*depth-dot(local,local)+b*b;
        let along = sqrt(max(h,0.0))-b;
        let sharp = smoothstep(0.15,1.0,along)*(1.0-smoothstep(1.4,2.6,level));
        let agreement = 1.0-smoothstep(0.06,0.48,abs(depth-length(d))/max(1.0,depth));
        d = mix(d,local+ray*along,0.8*sharp*agreement);
    }
    let mip = min(4u,u32(level));
    let c0 = textureSampleLevel(captureAtlas,linearFilter,captureCoord(d,id,mip),0).rgb;
    let c1 = textureSampleLevel(captureAtlas,linearFilter,captureCoord(d,id,mip+1u),0).rgb;
    return (mix(exp2(c0*11.0),exp2(c1*11.0),level-f32(mip))-1.0)*(g.captureInfo.z/32.0);
}

fn captureReflection(fallback: vec3f, point: vec3f, ray: vec3f, rough: f32) -> vec3f {
    if g.captureInfo.x<0.5 || rough>=0.83 {return fallback;}
    // Track three weights so that a changing pair of dominant probes blends
    // continuously. Only the two strongest probes require texture samples.
    var first = 0u;
    var second = 0u;
    var top = vec3f(0);
    var coverage = 0.0;
    for (var i=0u; i<u32(g.captureInfo.x); i++) {
        let box = g.captureBox[i];
        let shape = g.captureExtent[i];
        let delta = point-box.xyz;
        let dr = length(delta)/box.w;
        let edge = abs(delta)/shape.xyz;
        let db = max(edge.x,max(edge.y,edge.z));
        var w = 1.0-smoothstep(1.0-clamp(shape.w,0.01,0.99),1.0,dr);
        w *= 1.0-smoothstep(0.96,1.34,db);
        coverage = max(coverage,w);
        w /= max(0.1,dr*dr*box.w+0.025*dot(delta,delta));
        if w>top.x {
            top = vec3f(w,top.xy);
            second = first;
            first = i;
        } else if w>top.y {
            top = vec3f(top.x,w,top.y);
            second = i;
        } else {top.z = max(top.z,w);}
    }
    if coverage<0.001 {return fallback;}
    let level = captureLevel(rough);
    var rgb = captureSample(first,point,ray,level);
    let blend = (top.y-top.z)/max(0.000001,top.x+top.y-2.0*top.z);
    if blend>0.005 {rgb = mix(rgb,captureSample(second,point,ray,level),blend);}
    return mix(fallback,rgb,coverage*(1.0-smoothstep(0.63,0.83,rough)));
}
