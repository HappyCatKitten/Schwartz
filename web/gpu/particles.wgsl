// Rust chooses a particle count and emits only splash records. Six vertices
// per procedural sprite avoid per-particle allocation and CPU transfers.
struct Particle {
    @builtin(position) pos: vec4f,
    @location(0) offset: vec2f,
    @location(1) @interpolate(flat) energy: vec4f,
// @if weather
    @location(2) distance: f32,
// @else
    @location(2) @interpolate(flat) distance: f32,
// @end
}
fn particleWrap(p: vec3f, span: vec3f) -> vec3f {
    return p-floor(p/span)*span;
}
// @if weather
fn weatherDropLight(offset: vec3f, ndc: vec2f) -> vec3f {
    let ray = safeUnit(offset);
    let mu = saturate(dot(ray,g.sun.xyz));
    var light = vec3f(0.13,0.21,0.33)*g.sunlight.w;
    light += sunlight()*(0.14+0.92*pow(mu,8.0))*(1.0-0.45*g.weather.z);
    let cell = weatherTile(ndc*0.5+0.5);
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
        let delta = (lamp.posRadius.xyz-g.eye.xyz)-offset;
        let radius2 = square(lamp.posRadius.w);
        let r2 = dot(delta,delta);
        if r2>=radius2 {continue;}
        let facing = saturate(dot(ray,safeUnit(delta)));
// @if tiled_lights
        var weight = tiledCutoff(index,delta,saturate(1.0-r2/radius2))/(0.81+r2);
// @else
        var weight = square(saturate(1.0-r2/radius2))/(0.81+r2);
// @end
// @if spotlights
        weight *= weatherCone(lamp.cone,-delta);
// @end
        light += lamp.power.rgb*weight*(0.062+0.39*square(facing));
    }
    return light/(1.0+0.26*luminance(light));
}

// A short shutter interval spans the current drop position and the tail
// in the previous camera orientation. Stop across cuts and near-plane hits.
fn weatherRain(id: u32, corner: vec2f, rnd: vec3f) -> Particle {
    let hidden = Particle(vec4f(3,3,1,1),corner,vec4f(0,0,0,-1),0.0);
    let band = id & 3u;
    let scale = select(select(4.0,2.0,band==2u),1.0,band<2u);
    let factor = select(select(1.5,1.0,band==2u),0.75,band<2u);
    let span = vec3f(16,8,16)*scale;
    let cycles = floor((6.3+4.4*hash2D(vec2f(f32(id),11)))*128.0/span.y+0.5);
    let fall = cycles*span.y/128.0;
    let drift = vec3f(g.weatherWind.z*factor,-fall*g.weatherFlow.z,g.weatherWind.w*factor);
    var offset = particleWrap(rnd*span+drift-particleWrap(g.eye.xyz,span)+span*0.5,span)-span*0.5;
    let height = g.eye.y+offset.y-g.lake.x;
    let edge = max(length(offset.xz),abs(offset.y)*2.0)/span.x;
    if height<=0.0 || edge>=0.5 {return hidden;}
    let boundary = exp(-height*0.64);
    let wind = vec3f(g.weatherWind.x,0,g.weatherWind.y);
    offset -= wind*(0.074*boundary);
    let velocity = vec3f(0,-fall,0)+wind*(factor-0.04736*fall*boundary);
    let head = g.clip*vec4f(offset,0);
    if head.w<0.22 || any(abs(head.xy)>vec2f(head.w*1.25)) {return hidden;}
    let dist = length(offset);
    let fade = (1.0-smoothstep(0.34,0.50,edge))*smoothstep(0.43,1.8,dist)*smoothstep(0.0,0.18,height);
    if fade<0.003 {return hidden;}

    let weight = hash2D(vec2f(f32(id),53));
    let motion = smoothstep(3.0,24.0,length(g.weatherMotion.xyz));
    let exposure = (0.008+0.008*weight)*(1.0-0.4*motion);
    let tailOffset = offset-(velocity-g.weatherMotion.xyz)*exposure;
    let tail = g.clip*vec4f(tailOffset,0);
    if tail.w<0.16 {return hidden;}
    let a = head.xy/head.w;
    var b = tail.xy/tail.w;
    if g.weatherMotion.w>0.0 {
        let old = g.previous*vec4f(tailOffset,0);
        if old.w>0.16 {
            var rotation = old.xy/old.w-b;
// @if taa
            rotation -= 2.0*g.outputGrid.zw;
// @end
            let stable = 1.0-smoothstep(0.045,0.18,length(rotation));
            b += rotation*stable*min(1.7,exposure/g.weatherMotion.w);
        }
    }
    let delta = (a-b)*g.size.xy;
    let pixels = length(delta);
    if pixels<0.3 {return hidden;}
    let normal = vec2f(-delta.y,delta.x)/pixels;
    b = mix(a,b,min(1.0,0.19*g.size.y/pixels));
    let pixelScale = clamp(sqrt(g.size.y/900.0),0.86,1.4);
    let halfWidth = clamp(0.78+0.46*weight+1.32/head.w,0.83,2.3)*pixelScale;
    let endpoint = select(b,a,corner.y>0.0)+normal*corner.x*halfWidth*2.0*g.size.zw;
// @if storm_sky
    var gain = (0.21+1.59*square(square(weight)))*fade*sqrt(g.weather.x)*
        vec4f(1.85,1.28,1.0,0.81)[u32(g.options.x)];
// @else
    var gain = (0.21+1.59*square(square(weight)))*fade*sqrt(g.weather.x)*g.weatherFlow.w;
// @end
    gain *= inverseSqrt(scale*(1.0+0.0026*pixels))*(1.0-0.36*motion);
    let depth = select(length(tailOffset),dist,corner.y>0.0);
    return Particle(vec4f(endpoint,0.5,1),corner,vec4f(weatherDropLight(offset,a)*gain,-1),depth);
}
// @end

// The draw has one instance. firstInstance carries Rust's ambient particle
// count so the remaining vertices can index the active splash records.
@vertex fn particleVertex(@builtin(vertex_index) vertex: u32, @builtin(instance_index) motes: u32) -> Particle {
    let id = vertex/6u;
    let k = vertex%6u;
    let corner = vec2f(select(1.0,-1.0,k==0u || k==3u || k==5u),
                       select(1.0,-1.0,k==0u || k==1u || k==3u));
    let seed = f32(id)+0.33;
    let rnd = vec3f(hash2D(vec2f(seed,1)),hash2D(vec2f(seed,4)),hash2D(vec2f(seed,9)));
// @if weather
    if g.weather.x>0.0 && id<motes {return weatherRain(id,corner,rnd);}
// @end
    var radius = 0.0;
    var p = vec3f(0);
    var energy = vec4f(0);
    if id<motes {
        let span = vec3f(19,11,19);
        let time = g.eye.w*0.52;
        let drift = vec3f(0.63*time+0.38*sin(seed+time),0.51*sin(seed*1.7+time),0.32*cos(seed+1.23*time));
        let diff = particleWrap(rnd*span+drift*g.sky.z-g.eye.xyz+span*0.5,span)-span*0.5;
        p = diff+g.eye.xyz;
        let fade = 1.0-smoothstep(0.28,0.50,length(diff/span));
        let glint = pow(saturate(dot(safeUnit(diff),g.sun.xyz)),4.0);
        var visible = fade*smoothstep(0.7,1.6,length(diff))*smoothstep(0.03,0.24,saturate(g.sun.y));
        if g.lake.z>0.5 && p.y<g.lake.x {visible=0.0;}
        let lum = (0.16+1.2*glint)*visible*(0.29+0.69*rnd.z)*g.water.w;
        energy = vec4f((0.82*g.sunlight.rgb+vec3f(0.24,0.15,0.04))*lum,0);
        radius = 0.005+0.006*rnd.x;
    } else {
        let hit = g.splashes[(id-motes)/28u];
        let age = hit.z;
        let angle = rnd.x*(2.0*PI);
        let speed = sqrt(hit.w);
        let travel = age*(0.32+1.72*rnd.y)*speed;
        let h = age*((1.5+3.4*rnd.z)*speed-6.5*age);
        p = vec3f(hit.x+cos(angle)*travel,g.lake.x+0.029+h,hit.y+sin(angle)*travel);
        radius = (0.019+0.025*rnd.z)*speed;
        energy = vec4f(vec3f(0.59,0.84,1)*smoothstep(-0.02,0.065,h)*(1.12+0.62*rnd.x),1);
    }
    let clip = g.clip*vec4f(p,1);
    var pos = vec4f(3,3,1,1);
    if clip.w>0.01 && dot(energy.rgb,vec3f(1))>=0.005 {
        var halfSize = clamp(vec2f(radius*g.size.y/max(0.6,clip.w)),vec2f(0.9),vec2f(6.5,7.5));
        if energy.w>0.5 {halfSize.y *= 1.45;}
        pos = vec4f(clip.xy+corner*halfSize*2.0*g.size.zw*clip.w,(clip.z+clip.w)*0.5,clip.w);
    }
    return Particle(pos,corner,energy,length(p-g.eye.xyz));
}

@fragment fn particles(v: Particle) -> @location(0) vec4f {
    let r2 = dot(v.offset,v.offset);
    var energy = (1.0-r2)*mix(1.0-r2,0.7,v.energy.w);
// @if weather
    if v.energy.w<0.0 {
        let q = v.offset;
        let across = square(saturate(1.0-1.1*q.x*q.x));
        energy = across*(0.69+0.31*q.y)*smoothstep(0.0,0.33,1.0-abs(q.y));
    } else
// @end
    if r2>=1.0 {discard;}
    let depth = textureLoad(depthTex,vec2i(v.pos.xy),0);
    let p = reconstruct(v.pos.xy*g.size.zw,depth);
    let fade = smoothstep(0.0,0.19,distance(p,g.eye.xyz)-v.distance);
    return vec4f(v.energy.rgb*energy*fade,0);
}
