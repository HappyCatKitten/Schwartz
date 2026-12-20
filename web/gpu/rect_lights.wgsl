// Finite rectangular emitters. power.rgb is intensity on the panel axis.
// A persistent 4x4 atlas holds perspective depths from the emitter centres.
@group(0) @binding(72) var panelAtlas: texture_depth_2d;

struct PanelLobe {
    frame: mat3x3f,
    shape: vec4f,
}

// Approximate the directional GGX shape with a linearly transformed cosine.
// The height-correlated Smith energy remains the common GGXEnergy integral.
// Preserving the horizon lets diffuse and specular share a clipped polygon.
fn panelLobe(n: vec3f, view: vec3f, nv: f32, a: f32) -> PanelLobe {
    var x = view-n*dot(n,view);
    let sine = length(x);
    if sine<0.0001 {
        x = cross(select(vec3f(0,1,0),vec3f(0,0,1),abs(n.z)<0.95),n);
    }
    x = safeUnit(x);
    let s = sqrt(nv*nv*(1.0-a*a)+a*a);
    let t = 1.0-nv/s;
    let r = vec3f(1,a,a*a);
    let u = vec3f(1,t,t*t);
    let sx = dot(r,mat3x3f(
        1,0,0.46868+0.29781*a,
        8.01208,-6.47098,-4.79254+3.37429*a,
        -2.03173,-6.592,14.93771-6.96859*a)*u);
    var sy = dot(r,mat3x3f(
        1,0,0.72711-0.01175*a,
        -0.17096,1.29487,-0.85573,
        -0.11695,-0.54940,-0.08764)*u);
    let shear = dot(r,mat3x3f(
        1,0,-0.67749-0.00788*a,
        -2.68511,2.39180,1.11891,
        4.58572-2.77819*t,-7.60128+6.16478*t,2.068-3.27616*t)*u);
    sy = mix(sx*s*s,sy,smoothstep(0.0,0.12,sine));
    return PanelLobe(mat3x3f(x,cross(n,x),n),vec4f(sx*s*s,sy,shear*(1.0-a*a)*sx*s*sine,2.0*a));
}
fn panelTransform(v: vec3f, shape: vec4f) -> vec3f {
    return safeUnit(vec3f(shape.x*v.x+shape.z*v.z,shape.y*v.y,shape.w*v.z));
}

// Projected great-circle edge, normalized by 2*pi. The rational fit has a
// finite limit for distant, almost coincident corners.
fn panelEdge(a: vec3f, b: vec3f) -> f32 {
    let cosine = dot(a,b);
    let x = abs(cosine);
    var f = (0.2499996+x*(0.1431116+0.0040551*x))/(1.0+x*(1.209006+0.286462*x));
    let axis = cross(a,b);
    if cosine<0.0 {f = 0.5*inverseSqrt(max(dot(axis,axis),1.e-14))-f;}
    return f*axis.z;
}
fn panelHorizon(above: vec3f, below: vec3f) -> vec3f {
    return mix(above,below,above.z/(above.z-below.z));
}
fn panelIntegral(a: vec3f, b: vec3f, c: vec3f, d: vec3f, e: vec3f, pentagon: bool) -> f32 {
    let sum = panelEdge(a,b)+panelEdge(b,c)+panelEdge(d,a);
    if pentagon {return saturate(sum+panelEdge(c,e)+panelEdge(e,d));}
    return saturate(sum+panelEdge(c,d));
}
fn panelCoverage(center: vec3f, axisU: vec3f, axisV: vec3f, shape: vec4f) -> vec2f {
    // Start at the highest corner, retaining the winding. At grazing angles
    // a receiver facing past the centre may still see part of the panel.
    let flipU = axisU.z<0.0;
    let flipV = axisV.z<0.0;
    var u = select(axisU,-axisU,flipU);
    var v = select(axisV,-axisV,flipV);
    if flipU!=flipV {let old=u;u=v;v=old;}
    let a = center+u+v;
    var b = center-u+v;
    var c = center-u-v;
    var d = center+u-v;
    var e = vec3f(0);
    if a.z<=0.0 {return vec2f(0);}
    var pentagon = false;
    if c.z<0.0 {
        if b.z>0.0 {
            if d.z>0.0 {e=panelHorizon(d,c);pentagon=true;}
            else {d=panelHorizon(a,d);}
            c=panelHorizon(b,c);
        } else {
            b=panelHorizon(a,b);
            if d.z>0.0 {c=panelHorizon(d,c);}
            else {d=panelHorizon(a,d);c=d;}
        }
    }
    let diffuse = panelIntegral(safeUnit(a),safeUnit(b),safeUnit(c),safeUnit(d),safeUnit(e),pentagon);
    let glossy = panelIntegral(panelTransform(a,shape),panelTransform(b,shape),
        panelTransform(c,shape),panelTransform(d,shape),panelTransform(e,shape),pentagon);
    return vec2f(diffuse,glossy);
}

// Inverse depth is affine on a plane under perspective projection. Compare
// against the receiver at the actual sample centre instead of inflating the
// depth bias with the whole filter width.
struct PanelMap {
    tile: vec2i,
    size: f32,
    pixel: vec2f,
    slope: vec2f,
    invZ: f32,
    invFar: f32,
}
fn panelBlocker(data: PanelMap, offset: vec2f) -> f32 {
    let pixel = floor(clamp(data.pixel+offset,vec2f(0),vec2f(data.size-1.0)));
    let raw = textureLoad(panelAtlas,data.tile+vec2i(pixel),0);
    let blocker = mix(80.0,data.invFar,raw);
    let delta = dot(pixel+0.5-data.pixel,data.slope);
    let plane = data.invZ+clamp(delta,-0.4*data.invZ,0.4*data.invZ);
    return select(0.0,blocker,blocker>plane+data.invZ*0.0025);
}
fn panelGrain(p: vec2f) -> f32 {
    return fract(52.982*fract(dot(p,vec2f(0.06711056,0.00583715))));
}
// @if local_shadows
// Compare at the receiver plane before interpolating visibility.
fn panelPCF(data: PanelMap, offset: vec2f) -> f32 {
    let f=fract(data.pixel+offset-0.5);
    let a=offset-f;
    let up=mix(sign(panelBlocker(data,a)),sign(panelBlocker(data,a+vec2f(1,0))),f.x);
    let down=mix(sign(panelBlocker(data,a+vec2f(0,1))),sign(panelBlocker(data,a+vec2f(1))),f.x);
    return mix(up,down,f.y);
}
fn localVisibility(lamp: Light, l: vec3f, receiver: vec3f) -> f32 {
    var face=0u;
    var pageId=lamp.rectU.w;
    if lamp.cone.w==0.0 {
        let a=abs(l);
        let axis=select(select(2u,1u,a.y>=a.z),0u,a.x>=max(a.y,a.z));
        face=2u*axis+select(0u,1u,l[axis]>0.0);
        if face<3u {pageId=lamp.rectU[face];}
        else {pageId=lamp.rectV[face-3u];}
    }
    let basis=localBasis(lamp,face);
    let z=-dot(l,basis.forward);
    if pageId<0.5 || z<=0.0125 {return 1.0;}
    let uv=0.5-vec2f(dot(l,basis.right),dot(l,basis.up))*(0.5/(basis.slope*z));
    let slot=i32(pageId)-1;
    let side=i32(textureDimensions(panelAtlas).x)/4;
    let origin=vec2i(slot&3,slot>>2u)*side;
    let denom=-dot(l,receiver);
    var slope=vec2f(0);
    if abs(denom)>0.025*z {
        slope=vec2f(dot(basis.right,receiver),dot(basis.up,receiver))*(2.0*basis.slope/(denom*f32(side)));
    }
    let data=PanelMap(origin,f32(side),uv*f32(side),slope,1.0/z,1.0/lamp.posRadius.w);
    return 1.0-panelPCF(data,vec2f(0));
}
fn panelVisibility(data: PanelMap,extent: vec2f,edge: f32) -> f32 {
    const taps=array<vec2f,12>(vec2f(1,0),vec2f(-1,0),vec2f(0,1),vec2f(0,-1),
        vec2f(0.38,0),vec2f(-0.38,0),vec2f(0,0.38),vec2f(0,-0.38),
        vec2f(0.78,0.78),vec2f(-0.78,0.78),vec2f(0.78,-0.78),vec2f(-0.78,-0.78));
    let search=clamp(extent*(1.55*data.invZ),vec2f(1.5),vec2f(data.size*0.18));
    var sum=0.0;
    var count=0.0;
    for(var k=0;k<=12;k++){
        var offset=vec2f(0);
        if k<12 {offset=taps[k]*search;}
        let hit=panelBlocker(data,offset);
        if hit>0.0 {sum+=1.0/hit;count+=1.0;}
    }
    if count==0.0 {return 1.0;}
    // The projected panel shrinks to zero at contact. Keep one bilinear
    // comparison there, then stratify sixteen samples as separation grows.
    let radius=clamp(extent*(count/sum-data.invZ),vec2f(0),vec2f(0.20*data.size));
    var blocked=0.0;
    if max(radius.x,radius.y)<0.35 {
        blocked=panelPCF(data,vec2f(0));
    } else {
        for(var k=0;k<16;k++){
            let q=(vec2f(f32(k),f32((5*k+2)%16))-7.5)/8.0;
            blocked+=panelPCF(data,q*radius)/16.0;
        }
    }
    return 1.0-blocked*(1.0-smoothstep(0.44,0.5,edge));
}
// @end

fn panelShadow(lamp: Light, l: vec3f, halfSize: vec2f, receiver: vec3f, z: f32, pixel: vec2f) -> f32 {
    if lamp.rectU.w<0.5 || z<=0.0125 {return 1.0;}
    let right = lamp.rectU.xyz/halfSize.x;
    let up = lamp.rectV.xyz/halfSize.y;
    let uv = 0.5-vec2f(dot(l,right),dot(l,up))*(0.125/z);
    let edge = max(abs(uv.x-0.5),abs(uv.y-0.5));
    if edge>=0.5 {return 1.0;}
    let slot = i32(lamp.rectU.w)-1;
    let side = i32(textureDimensions(panelAtlas).x)/4;
    let origin = vec2i(slot&3,slot>>2u)*side;
    let invZ = 1.0/z;
    let denom = -dot(l,receiver);
    var slope = vec2f(0);
    if abs(denom)>0.025*z {
        slope = vec2f(dot(right,receiver),dot(up,receiver))*(8.0/(denom*f32(side)));
    }
    let data = PanelMap(origin,f32(side),uv*f32(side),slope,invZ,1.0/lamp.posRadius.w);
    let extent = halfSize*(f32(side)*0.125);
// @if local_shadows
    return panelVisibility(data,extent,edge);
// @else

    // Search near the projected footprint of a blocker halfway to the
    // surface. Limit all taps to the emitter's own tile.
    const taps = array<vec2f,8>(
        vec2f(0.23,0.07),vec2f(-0.23,-0.07),vec2f(-0.12,0.39),vec2f(0.12,-0.39),
        vec2f(0.81,0.48),vec2f(-0.81,-0.48),vec2f(-0.63,0.88),vec2f(0.63,-0.88));
    let search = clamp(extent*invZ,vec2f(1.5),vec2f(0.095*f32(side)));
    var sum = panelBlocker(data,vec2f(0));
    var count = sign(sum);
    for (var k=0; k<8; k++) {
        let blocker = panelBlocker(data,taps[k]*search);
        sum += blocker;
        count += sign(blocker);
    }
    if count==0.0 {return 1.0;}

    let radius = clamp(extent*(sum/count-invZ),vec2f(0.75),vec2f(0.13*f32(side)));
    const kernels = array<vec2f,12>(
        vec2f(-0.92,-0.42),vec2f(-0.75,0.78),vec2f(-0.58,0.08),vec2f(-0.42,-0.75),
        vec2f(-0.25,0.42),vec2f(-0.08,-0.12),vec2f(0.08,0.12),vec2f(0.25,-0.42),
        vec2f(0.42,0.75),vec2f(0.58,-0.08),vec2f(0.75,-0.78),vec2f(0.92,0.42));
    let jitter = vec2f(panelGrain(pixel),panelGrain(pixel.yx+4.0))-0.5;
    var blocked = 0.0;
    for (var k=0; k<12; k++) {
        blocked += sign(panelBlocker(data,(kernels[k]+0.3*jitter)*radius));
    }
    return 1.0-(blocked/12.0)*(1.0-smoothstep(0.44,0.5,edge));
// @end
}

fn panelLight(lamp: Light, l: vec3f, receiver: vec3f, lobe: PanelLobe,
              diffuse: vec3f, specular: vec3f, cutoff: f32, pixel: vec2f) -> vec3f {
    let z = -dot(lamp.cone.xyz,l);
    if z<=0.0 {return vec3f(0);}
    let u = lamp.rectU.xyz;
    let v = lamp.rectV.xyz;
    let center = l*lobe.frame;
    let localU = u*lobe.frame;
    let localV = v*lobe.frame;
    if center.z+abs(localU.z)+abs(localV.z)<=0.0 {return vec3f(0);}
    let halfSize = vec2f(length(u),length(v));
    let visibility = panelShadow(lamp,l,halfSize,receiver,z,pixel);
    if visibility<=0.0 {return vec3f(0);}
    let coverage = panelCoverage(center,localU,localV,lobe.shape);
    let area = 4.0*halfSize.x*halfSize.y;
    return lamp.power.rgb*(diffuse*coverage.x+specular*coverage.y)*(visibility*cutoff/max(area,1.e-6));
}
