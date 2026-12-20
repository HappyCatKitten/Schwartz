// The cloud deck and its shadow sample the same advected periodic field.
// Use floor modulus in world space so negative positions wrap continuously.
fn weatherNoise(p: vec2f, span: f32) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let a = i-floor(i/span)*span;
    let b = i+1.0-floor((i+1.0)/span)*span;
    let u = f*f*(3.0-2.0*f);
    return mix(mix(hash2D(a),hash2D(vec2f(b.x,a.y)),u.x),
               mix(hash2D(vec2f(a.x,b.y)),hash2D(b),u.x),u.y);
}
// @if storm_sky
// The cloud and shadow functions live in storm_sky.
// @else
fn weatherCloud(world: vec2f, detail: f32) -> f32 {
    var p = fract((world-g.weatherFlow.xy)/4096.0)*32.0;
    let octave = mat2x2f(2,1,-1,2);
    var mass = 0.62*weatherNoise(p,32.0)+0.38*weatherNoise(octave*p+7.3,32.0);
    if detail>0.0 {
        p = octave*(octave*p)+vec2f(11.9,6.8);
        var erosion = 0.23*(weatherNoise(p,32.0)-0.5)+0.12*(weatherNoise(octave*p,32.0)-0.5);
        if g.options.x>=2.0 && detail>0.65 {
            p = octave*(octave*p);
            let fine = 0.073*(weatherNoise(p,32.0)-0.5)+0.041*(weatherNoise(octave*p,32.0)-0.5);
            erosion += smoothstep(0.65,0.92,detail)*fine;
        }
        mass += detail*erosion;
    }
    let threshold = 0.87-0.79*g.weather.z;
    return smoothstep(threshold-0.09,threshold+0.21,mass)*smoothstep(0.0,0.16,g.weather.z);
}
fn weatherShadow(p: vec3f) -> f32 {
    if g.weather.z<=0.0 || g.sun.w<=0.0 || g.sun.y<=0.01 || p.y>=240.0 {return 1.0;}
    let st = p.xz+(240.0-p.y)*g.sun.xz/max(0.055,g.sun.y);
    let cover = weatherCloud(st,0.0);
    return 1.0-0.72*cover*smoothstep(0.01,0.17,g.sun.y)*(1.0-smoothstep(198.0,240.0,p.y));
}
fn weatherSky(sky: vec3f, ray: vec3f, lod: f32) -> vec3f {
    if g.weather.z<=0.0 || ray.y<=0.0 || g.eye.y>=240.0 {return sky;}
    let st = g.eye.xz+(240.0-g.eye.y)*ray.xz/max(0.025,ray.y);
    let detail = (1.0-smoothstep(0.2,2.1,lod))*smoothstep(0.03,0.16,ray.y);
    let cover = weatherCloud(st,select(0.0,detail,g.options.x>=1.0));
    if cover<=0.0 {return sky;}
    let day = smoothstep(-0.17,0.13,g.sun.y);
    let base = mix(vec3f(0.016,0.029,0.064),vec3f(0.6,0.69,0.8),day);
    var cloud = base*(1.0-0.42*cover)*(1.0-0.24*g.weather.x);
    if g.sun.w>0.0 {
        let sun = saturate(dot(ray,g.sun.xyz));
        var scatter = 1.0-cover;
        if lod<1.0 && g.options.x>=1.0 {
            let ahead = weatherCloud(st+g.sun.xz*17.0,0.46*detail);
            scatter = scatter*0.68+0.53*saturate(0.28+cover-ahead);
        }
        cloud += sunlight()*scatter*(0.14+0.43*pow(sun,8.0));
    }
    let fade = smoothstep(0.015,0.22,ray.y)*(1.0-smoothstep(198.0,240.0,g.eye.y));
    return mix(sky,cloud*g.sky.w,(1.0-exp(-3.7*cover))*fade);
}

// The CPU bins emitters using a bottom-left origin. Rain strips supply
// bottom-left NDC and the mist pass converts its top-left render-target UV.
// @end
fn weatherTile(uv: vec2f) -> u32 {
    let tile = vec2u(clamp(uv*vec2f(16,8),vec2f(0),vec2f(15,7)));
    return tile.x+16u*tile.y;
}
// @if spotlights
fn weatherCone(cone: vec4f, fromSource: vec3f) -> f32 {
    if cone.w==0.0 {return 1.0;}
    let cosine = dot(cone.xyz,safeUnit(fromSource));
// @if rect_lights
    if cone.w<0.0 {return saturate(cosine);}
// @end
    return smoothstep(cone.w,mix(cone.w,1.0,0.72),cosine);
}
// @end

// Shallow water connects low spots first. Blur the reflected image along
// the surface normal, with a tighter lobe in the connected film.
fn weatherFilm(uv: vec2f, st: vec2f, dist: f32, ray: vec3f) -> vec3f {
    let detail = 1.0-smoothstep(6.0,36.0,dist);
    let pool = 0.58*valueNoise(st*0.73)+0.28*valueNoise(st*2.7)+0.14*valueNoise(st*9.0);
    let local = 0.81*pool+0.19*valueNoise(st*vec2f(0.34,2.51));
    let film = smoothstep(0.55-0.30*g.weather.y,0.83-0.20*g.weather.y,local);
    let micro = waterSlope(st*24.0)*0.37+waterSlope(st*8.0)*0.22+waterSlope(st*1.1)*0.19;
    let spatter = weatherRipples(st,dist);
    let warp = (micro*(1.0-film*0.68)+spatter)*g.lake.y;
    let q = uv+warp*vec2f(0.004,-0.027)*detail;
    let stretch = (0.0015+0.0072*(1.0-film))*vec2f(0.45*warp.x,-1);
    var reflected = vec3f(0);
    if g.lake.w>0.5 {
        reflected = mirrorSample(q)*0.34;
        reflected += (mirrorSample(q+stretch)+mirrorSample(q-stretch))*0.24;
        reflected += (mirrorSample(q+stretch*2.0)+mirrorSample(q-stretch*2.0))*0.09;
    }
    let bed = tap(uv);
    let f = (0.05+0.95*fifthPower(1.0-saturate(-ray.y)))*(0.17+0.71*film);
    let grain = 1.0+0.38*detail*warp.y;
    var wet = mix(bed*(1.0-0.26*film),reflected*grain,f*mirrorBorder(q,0.018)*g.lake.w);
    wet += dot(spatter,spatter)*film*(0.058+min(reflected,vec3f(0.74))*0.42);
    return mix(bed,wet,g.weather.y);
}

// Integrate the low mist layer along a depth-clipped segment. The exact
// chord through each lamp's ellipsoid gives a local scattering contribution
// without per-pixel volumetric marches.
fn weatherAir(color: vec3f, uv: vec2f, ray: vec3f, dist: f32) -> vec3f {
    if max(g.weather.w,g.weather.x)<=0.0 {return color;}
    let reach = min(dist,96.0);
    let base = g.lake.x;
    let a = max(0.0,g.eye.y-base)*1.37;
    let b = max(0.0,g.eye.y+ray.y*reach-base)*1.37;
    var column = exp(-a);
    if abs(a-b)>=0.001 {column = (column-exp(-b))/(b-a);}
    let density = reach*(0.00165*g.weather.x+0.024*column*g.weather.w);
    let st = (g.eye.xz+ray.xz*min(9.0,reach*0.48)-g.weatherWind.zw)*0.125;
    let drift = 0.57+0.78*weatherNoise(st,8.0);
    let opacity = 1.0-exp(-density*drift);
    let day = smoothstep(-0.18,0.16,g.sun.y);
// @if storm_sky
    let tint = mix(vec3f(0.018,0.034,0.071),vec3f(0.47,0.55,0.64),day)*g.air.z*
        (1.0-0.81*smoothstep(0.5,0.97,g.weather.z));
// @else
    let tint = mix(vec3f(0.018,0.034,0.071),vec3f(0.47,0.55,0.64),day)*g.air.z;
// @end
    let haze = mix(color,tint,opacity);
    if g.options.x<1.0 || g.weather.w<=0.0 {return haze;}
    let cell = weatherTile(vec2f(uv.x,1.0-uv.y));
    var bits = g.mistLights[cell/4u][cell%4u];
    var glow = vec3f(0);
    while bits!=0u {
        let lamp = g.lights[countTrailingZeros(bits)];
        bits &= bits-1u;
        let light = lamp.posRadius.xyz;
        let range = lamp.posRadius.w;
        let high = smoothstep(1.25,5.6,light.y-base);
        let radius = min(4.2,range*0.29);
        var delta = light-g.eye.xyz;
        delta.y -= high*min(1.8,range*0.14);
        let ys = mix(2.42,0.51,high);
        let axis = ray*vec3f(1,ys,1);
        delta.y *= ys;
        let inv = 1.0/dot(axis,axis);
        let along = dot(delta,axis)*inv;
        let radial = delta-axis*along;
        let r2 = dot(radial,radial);
        if r2>=radius*radius {continue;}
        let halfChord = sqrt((radius*radius-r2)*inv);
        let entry = max(0.0,along-halfChord);
        let path = min(reach,along+halfChord)-entry;
        if path<=0.0 {continue;}
        var falloff = square(1.0-r2/(radius*radius))/(1.0+1.2*r2);
// @if spotlights
        if lamp.cone.w!=0.0 {
            let mid = g.eye.xyz-light+ray*(entry+path*0.5);
            let spread = ray*path*0.38;
            falloff *= (weatherCone(lamp.cone,mid-spread)+2.0*weatherCone(lamp.cone,mid)+
                        weatherCone(lamp.cone,mid+spread))*0.25;
        }
// @end
        glow += lamp.power.rgb*(path*falloff);
    }
    glow *= 0.00043*drift*g.weather.w;
    let peak = max(glow.r,max(glow.g,glow.b));
    return haze+glow/(1.0+3.0*luminance(glow)+2.5*peak);
}
