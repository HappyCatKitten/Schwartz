// Short radial wave packets. The support at maximum radius stays inside
// one cell. A second offset grid crosses those boundaries at high quality.
fn weatherRing(p: vec2f, clock: f32) -> vec2f {
    let cell = floor(p);
    let seed = hash2D(cell);
    let cycles = 112.0+floor(86.0*seed);
    let tick = clock*cycles/128.0+seed;
    let age = fract(tick);
    let key = cell+(floor(tick)%cycles)*vec2f(19,7);
    let strength = smoothstep(0.0,0.22,g.weather.x-hash2D(key+41.0));
    if strength<=0.0 {return vec2f(0);}
    let centre = 0.27+0.46*vec2f(hash2D(key+4.7),hash2D(key-3.1));
    let d = fract(p)-centre;
    let r = length(d);
    let offset = r-(0.013+0.18*age);
    if abs(offset)>0.062 {return vec2f(0);}
    let x = offset/(0.016+0.011*age);
    let crest = x*exp(-x*x);
    let wake = (x+1.75)*exp(-(x+1.75)*(x+1.75));
    let fade = smoothstep(0.0,0.045,age)*(1.0-age)*(1.0-smoothstep(0.041,0.062,abs(offset)));
    return d/max(0.001,r)*(crest+0.47*wake)*fade*strength;
}
fn weatherRipples(st: vec2f, dist: f32) -> vec2f {
    if g.weather.x<=0.0 || dist>=20.0 {return vec2f(0);}
    let fade = 1.0-smoothstep(4.0,20.0,dist);
    var waves = weatherRing(st*1.89,g.weatherFlow.z);
    if g.options.x>=2.0 {waves += weatherRing(st*2.7+12.65,g.weatherFlow.z);}
    return waves*fade*0.83;
}
