// The volume is sampled on a quarter-width, quarter-height grid. For the
// two-layer model, store directional visibility (RG), relative aerosol
// mass (B) and column length (A). Integrate extinction at full resolution.
@group(0) @binding(16) var scatterTex: texture_2d<f32>;

fn airSun(p: vec3f) -> f32 {
// @if shadows
    let a = shadowCoord(g.shadow0,p,0.0);
    if edgeFade(a)<0.05 {
        let v = textureSampleCompareLevel(nearShadow,compareSampler,a.xy,a.z);
        if g.lens.w>0.5 {
            return min(v,textureSampleCompareLevel(movingShadow,compareSampler,a.xy,a.z));
        }
        return v;
    }
    let b = shadowCoord(g.shadow1,p,0.0);
    if edgeFade(b)<1.0 {
        return textureSampleCompareLevel(farShadow,compareSampler,b.xy,b.z);
    }
// @end
    return 1.0;
}
fn phaseHG(mu: f32, anisotropy: f32) -> f32 {
    let c = 1.0+square(anisotropy)-2.0*anisotropy*mu;
    let d = max(0.001,c);
    return (1.0-square(anisotropy))/(4.0*PI*d*sqrt(d));
}
// @if aerial
fn airColumn(altitude: f32, rise: f32, height: f32) -> f32 {
    let x = rise/height;
    let a = exp(-altitude/height);
    // Avoid cancellation near horizontal camera rays.
    if abs(x)<0.03 { return a*(1.0-0.5*x+x*x/6.0); }
    return (a-exp(-(altitude+rise)/height))/x;
}
fn aerialPath(dist: f32, sky: bool) -> f32 {
    return select(min(2400.0,dist),clamp(7.0*g.aerial.w,100.0,1400.0),sky);
}
fn airHeight(y: f32) -> f32 {
    return max(0.0,y-select(0.0,g.lake.x,g.lake.z>0.5));
}

fn marchAir(eye: vec3f, ray: vec3f, path: f32, seed: f32) -> vec4f {
    let steps = select(12,24,g.options.x>=2.0);
    var accum = vec2f(0);
    var light = vec2f(0);
    var smoothDust = 0.0;
    var dustMass = 0.0;
    var through = 1.0;
    let phase = fract(seed+g.options.w*0.618034);
    let stride = path/f32(steps);
    let shift = g.aerialWind.xy*g.eye.w;
    let density = g.air.x*g.aerial.x;
    for(var i=0;i<steps;i++){
        // Increase sample density near the camera and its shadow cascade.
        let s = (f32(i)+phase)/f32(steps);
        let t = path*s*(0.42+0.58*s);
        let width = stride*(0.42+1.16*s);
        let p = eye+t*ray;
        let altitude = airHeight(p.y);
        var layer = exp((-altitude/g.aerial.w)*vec2f(0.16,1));
        let q = (p.xz-shift+vec2f(0.39,-0.65)*altitude)/max(4.0,g.aerial.w*0.44);
        let eddy = valueNoise(q)+0.48*valueNoise(q*2.9+0.05*shift)+0.23*valueNoise(q*6.4);
        let dust = max(0.07,1.0+(eddy-0.855)*g.aerialWind.z*1.75);
        let mist = g.air.w*exp(-altitude*0.43)*smoothstep(0.80,1.32,eddy);
        smoothDust += layer.y*width;
        layer.y *= dust+mist*3.4;
        dustMass += layer.y*width;
        let loss = exp(-density*width*(0.247*layer.x+0.55*layer.y*g.aerial.y));
        let amount = layer*(width*through*sqrt(loss));
        accum += amount;
        light += amount*airSun(p);
        through *= loss;
    }
    let lit = light/max(accum,vec2f(0.0001));
    let turbulence = dustMass/max(0.0001,smoothDust);
    return vec4f(clamp(lit,vec2f(0),vec2f(1)),saturate(0.5*turbulence),log2(1.0+path)/13.0);
}

// Bias interpolation toward columns ending at the same surface. This
// stops the bright sky behind fine leaves from washing out the branch.
fn columnLight(uv: vec2f, path: f32) -> vec3f {
    let size = vec2i(textureDimensions(scatterTex));
    let at = uv*vec2f(size)-0.5;
    let f = fract(at);
    let z = log2(1.0+path)/13.0;
    var sum = vec3f(0);
    var weight = 0.0;
    for(var j=0;j<4;j++){
        let delta = vec2i(j&1,j>>1u);
        let p = clamp(vec2i(floor(at))+delta,vec2i(0),size-1);
        let sample = textureLoad(scatterTex,p,0);
        let k = mix(1.0-f,f,vec2f(delta));
        let v = k.x*k.y/(1.0+square(96.0*(sample.a-z)));
        sum += v*sample.rgb;
        weight += v;
    }
    return sum/max(1e-6,weight);
}

fn aerialPerspective(uv: vec2f, color: vec3f, ray: vec3f, dist: f32, sky: bool) -> vec3f {
    let path = aerialPath(dist,sky);
    let h = airHeight(g.eye.y);
    let rise = airHeight(g.eye.y+ray.y*path)-h;
    let column = columnLight(uv,path);
    let lit = 1.0-clamp((1.0-column.xy)*g.aerialWind.w,vec2f(0),vec2f(1));
    let density = g.air.x*g.aerial.x*path;
    let molecular = airColumn(h,rise,6.25*g.aerial.w);
    let aerosol = airColumn(h,rise,g.aerial.w)*2.0*column.z;
    let r = density*vec3f(0.106,0.247,0.594)*molecular;
    let m = density*vec3f(0.56,0.55,0.53)*g.aerial.y*aerosol;
    let extinction = r+m;
    let trans = exp(-extinction);
    let mu = clamp(dot(ray,g.sun.xyz),-1.0,1.0);
    let rayleigh = 3.0*(1.0+mu*mu)/(16.0*PI);
    let mie = mix(phaseHG(mu,-0.21),phaseHG(mu,g.aerial.z),0.83);
    let scatterLight = r*rayleigh*lit.x+0.88*m*mie*lit.y;
    let directSun = sunlight()*(0.32+g.effects.z)*scatterLight/max(extinction,vec3f(0.00001));
    let diffuse = fogColor(ray)*(0.36+0.24*(1.0-trans));
    return color*trans+(1.0-trans)*(directSun+diffuse);
}
// @end

@fragment fn scatter(s: Screen) -> @location(0) vec4f {
    let eye = g.eye.xyz;
    let ray = safeUnit(reconstruct(s.uv,0.98)-eye);
    let depth = textureLoad(depthTex,screenPixel(s.uv),0);
    var total = distance(reconstruct(s.uv,depth),eye);
    let lake = g.lake.z>0.5 && ray.y< -0.0001 && eye.y>g.lake.x;
    if lake { total=min(total,(g.lake.x-eye.y)/ray.y); }
    let seed = screenGrain(s.pos.xy,floor(g.size.y*0.25));
// @if aerial
    if g.aerial.x>0.0 {
        var sky = depth>=0.9999999;
// @if water
        if lake && total<4100.0 { sky=false; }
// @end
        return marchAir(eye,ray,aerialPath(total,sky),seed);
    }
// @end
    let jitter = fract(seed+g.options.w*0.75488);
    let steps = select(10,18,g.options.x>=2.0);
    let stride = min(145.0,total)/f32(steps);
    var illum = 0.0;
    var mist = 0.0;
    var attenuation = 1.0;
    for(var i=0;i<steps;i++){
        let p = eye+ray*(stride*(f32(i)+jitter));
        let h = max(0.0,p.y-g.lake.x);
        var localFog = 0.0;
        if g.air.w>0.0 && h<14.0 {
            let q = p.xz*0.066+vec2f(-0.013,0.003)*g.eye.w*g.sky.z;
            let cloud = valueNoise(q)+0.44*valueNoise(q*3.8)+0.24*valueNoise(q*9.1);
            localFog = exp(-0.39*h)*smoothstep(0.74,1.33,cloud)*g.air.w;
        }
        let density = g.air.x*exp(-h/22.0)+localFog*0.061;
        let amount = 1.0-exp(-density*stride);
        illum += airSun(p)*amount*attenuation;
        mist += localFog*0.067*stride*attenuation;
        attenuation *= 1.0-amount;
    }
    let phase = phaseHG(dot(ray,g.sun.xyz),0.69);
    return vec4f(sunlight()*(phase+0.026)*illum*g.effects.z,saturate(mist));
}
