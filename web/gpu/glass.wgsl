// A transmission layer samples a snapshot of the previous HDR image.
// Opaque depth remains read-only. Each layer writes a separate depth
// attachment so the nearest side of a closed mesh wins exactly once.
@group(0) @binding(74) var previousGlass: texture_2d<f32>;

struct Pane {
    @builtin(position) pos: vec4f,
    @location(0) world: vec3f,
    @location(1) normal: vec3f,
    @location(2) @interpolate(flat) tint: vec3f,
    @location(3) @interpolate(flat) material: vec4f,
}

@vertex fn glassVertex(@location(0) position: vec3f, @location(1) normal: vec3f,
                        @location(4) a: vec4f, @location(5) b: vec4f, @location(6) c: vec4f,
                        @location(7) tintID: vec4f, @location(8) material: vec4f) -> Pane {
    let point = vec4f(position,1)*mat3x4f(a,b,c);
    let cofactors = mat3x3f(cross(b.xyz,c.xyz),cross(c.xyz,a.xyz),cross(a.xyz,b.xyz));
    let n = safeUnit(normal*cofactors);
    let clip = g.clip*vec4f(point,1);
    return Pane(vec4f(clip.xy,(clip.z+clip.w)*0.5,clip.w),point,n,tintID.rgb,material);
}

struct Slab {
    shift: vec3f,
    through: vec3f,
    reflectance: vec3f,
}
fn glassSlab(ray: vec3f, n: vec3f, tint: vec3f, opacity: f32, ior: f32, thickness: f32) -> Slab {
    let inside = refract(ray,n,1.0/ior);
    let ci = saturate(-dot(ray,n));
    let ct = max(0.00001,-dot(inside,n));
    let path = thickness/ct;
    let rs = (ci-ior*ct)/max(0.00001,ci+ior*ct);
    let rp = (ior*ci-ct)/max(0.00001,ior*ci+ct);
    let f = select(0.0,0.5*(rs*rs+rp*rp),ior>1.0);
    // Tint specifies transmittance through 5 mm of material. Beer-Lambert
    // attenuation acts along the longer path at oblique incidence. Sum the
    // incoherent returns between parallel faces as a geometric series.
    let reference = mix(vec3f(1),tint,opacity);
    let a = pow(max(reference,vec3f(0.00001)),vec3f(path/0.005));
    let t = a*square(1.0-f)/max(vec3f(0.00001),1.0-f*f*a*a);
    return Slab(inside*path,t,vec3f(f)+a*f*t);
}

// Reject foreground texels before interpolation, including opaque objects
// at a pane's edge and nearer shells already present in the snapshot.
fn glassTap(pos: vec3f, pixel: vec2f, slope: vec2f, dist: f32, weight: f32) -> vec4f {
    if any(pixel<vec2f(0)) || any(pixel>=g.size.xy) {return vec4f(0);}
    let at = vec2i(pixel);
    let plane = pos.z+dot(pixel+0.5-pos.xy,slope);
    if textureLoad(depthTex,at,0)<plane {return vec4f(0);}
    let c = textureLoad(previousGlass,at,0);
    if exp2(13.0*c.a)-1.0<dist*0.996 {return vec4f(0);}
    return vec4f(c.rgb,1)*weight;
}

fn glassBackground(pos: vec3f, slab: Slab, ray: vec3f, center: vec4f, slope: vec2f,
                   dist: f32, rough: f32, ior: f32) -> vec3f {
    // At the second interface the ray returns to its incident direction.
    // Project the offset at the background depth. WebGPU pixels grow down.
    let behind = max(dist,exp2(13.0*center.a)-1.0);
    let direction = g.clip*vec4f(ray,0);
    let shift = g.clip*vec4f(slab.shift,0);
    let w = max(0.0001,direction.w);
    let delta = vec2f(0.5,-0.5)*(shift.xy-direction.xy*(shift.w/w))/(behind*w);
    let pixel = pos.xy+delta*g.size.xy;
    let corner = floor(pixel-0.5);
    let f = fract(pixel-0.5);
    let gap = 1.0-dist/behind;
    let radius = min(14.0,0.35*square(rough)*(1.0-1.0/ior)*gap*g.size.y/max(0.45,length(g.world[1].xyz)));
    let blur = 0.86*smoothstep(0.35,1.75,radius);
    var sum = vec4f(0);
    for(var i=0u;i<4u;i++){
        let step = vec2f(f32(i&1u),f32(i>>1u));
        let weight = mix(1.0-f,f,step);
        sum += glassTap(pos,corner+step,slope,dist,weight.x*weight.y*(1.0-blur));
    }
    if blur>0.0 {
        let disk = array<vec2f,4>(vec2f(0.31,-0.1),vec2f(-0.18,-0.54),vec2f(-0.63,-0.37),vec2f(0.69,-0.61));
        for(var i=0;i<4;i++){
            let offset = disk[i]*radius;
            sum += glassTap(pos,floor(pixel+offset),slope,dist,blur*0.125);
            sum += glassTap(pos,floor(pixel-offset),slope,dist,blur*0.125);
        }
    }
    return mix(center.rgb,sum.rgb/max(sum.a,0.0001),smoothstep(0.05,0.4,sum.a));
}

fn glassHighlight(n: vec3f, view: vec3f, l: vec3f, f0: f32, a2: f32) -> f32 {
    let nl = saturate(dot(n,l));
    let nv = max(0.023,dot(n,view));
    let h = safeUnit(view+l);
    let nh = saturate(dot(n,h));
    let vh = saturate(dot(view,h));
    let d = a2/(PI*square((1.0-nh*nh)+a2*nh*nh));
    let smith = 0.5/max(1.e-6,nl*sqrt(nv*nv*(1.0-a2)+a2)+nv*sqrt(nl*nl*(1.0-a2)+a2));
    return d*smith*mix(f0,1.0,fifthPower(1.0-vh))*nl;
}

fn glassLighting(pos: vec2f, point: vec3f, n: vec3f, view: vec3f, ior: f32, rough: f32) -> vec3f {
    if ior<=1.0 {return vec3f(0);}
    let f0 = square((ior-1.0)/(ior+1.0));
    let a2 = square(square(max(rough,0.08)));
// @if weather
    let visibility = shadowVisibility(point,n)*weatherShadow(point);
// @else
    let visibility = shadowVisibility(point,n);
// @end
    var lit = sunlight()*(glassHighlight(n,view,g.sun.xyz,f0,a2)*visibility);
    let coord = vec2f(pos.x,g.size.y-pos.y)*g.size.zw*vec2f(16,8);
    let tile = vec2u(clamp(coord,vec2f(0),vec2f(15,7)));
    let cell = tile.x+16u*tile.y;
// @if tiled_lights
    var cursor = tiledBegin(cell);
    loop {
        let index = tiledNext(&cursor);
        if index == 0xffffffffu { break; }
        let lamp = tiledRead(index);
// @else
    var bits = g.tileLights[cell/4u][cell%4u];
    while bits!=0u {
        let lamp = g.lights[countTrailingZeros(bits)];
        bits &= bits-1u;
// @end
        let delta = lamp.posRadius.xyz-point;
        let radius2 = square(lamp.posRadius.w);
        let d2 = dot(delta,delta);
        if d2>=radius2 {continue;}
        let direction = safeUnit(delta);
// @if tiled_lights
        var gain = tiledCutoff(index,delta,saturate(1.0-square(d2/radius2)))/(0.18+d2);
// @else
        var gain = square(saturate(1.0-square(d2/radius2)))/(0.18+d2);
// @end
        var spread = a2;
// @if spotlights
        let cone = lamp.cone;
        let cosine = dot(cone.xyz,-direction);
// @if rect_lights
        if cone.w<0.0 {
            gain *= saturate(cosine);
            let u = lamp.rectU.xyz;
            let v = lamp.rectV.xyz;
            spread = min(1.0,a2+0.125*(dot(u,u)+dot(v,v))/max(d2,0.001));
        } else
// @end
        if cone.w!=0.0 {
            gain *= smoothstep(cone.w,mix(cone.w,1.0,0.72),cosine);
        }
// @end
        lit += lamp.power.rgb*(gain*glassHighlight(n,view,direction,f0,spread));
    }
    return lit;
}

@fragment fn glass(v: Pane) -> @location(0) vec4f {
    let slope = vec2f(dpdx(v.pos.z),dpdy(v.pos.z));
    let pixel = vec2i(v.pos.xy);
    if v.pos.z>=textureLoad(depthTex,pixel,0) {discard;}
    let dist = distance(v.world,g.eye.xyz);
    let background = textureLoad(previousGlass,pixel,0);
    if exp2(13.0*background.a)-1.0<dist*0.996 {discard;}
    let incident = safeUnit(v.world-g.eye.xyz);
    let n = safeUnit(select(v.normal,-v.normal,dot(v.normal,incident)>0.0));
    let rough = saturate(v.material.x);
    let ior = max(1.0,v.material.z);
    let slab = glassSlab(incident,n,linearize(v.tint),saturate(v.material.y),ior,max(0.0,v.material.w));
    let through = glassBackground(v.pos.xyz,slab,incident,background,slope,dist,rough,ior);
    let ray = reflect(incident,n);
    let horizon = smoothstep(-0.14-rough*0.68,0.04+rough*0.44,ray.y);
    let day = smoothstep(-0.2,0.18,g.sun.y);
    var reflected = mix(vec3f(0.09,0.097,0.1)*day,skyColor(ray,rough*8.2),horizon)*skyLight();
// @if probes
    if g.probe.w>0.0 && rough<0.54 {reflected=localReflection(reflected,v.world,ray,rough);}
// @end
// @if reflection_maps
    reflected = captureReflection(reflected,v.world,ray,rough);
// @end
    var front = slab.reflectance*reflected+glassLighting(v.pos.xy,v.world,n,-incident,ior,rough);
// @if contact_shadows
    if g.contacts[0].y<0.5 && g.contacts[0].x>0.0 && dist<50.0 {front *= contactVisibility(v.world);}
// @end
    // The background already contains the atmospheric segment to the pane.
    let clear = transmission(v.world.y,dist,g.eye.y);
    let color = slab.through*through+clear*front+(1.0-slab.through)*(1.0-clear)*fogColor(incident);
    return vec4f(clamp(color,vec3f(0),vec3f(120)),log2(1.0+dist)/13.0);
}
