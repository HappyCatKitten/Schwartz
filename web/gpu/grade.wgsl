@group(0) @binding(8) var meterState: texture_2d<f32>;
fn displayEV() -> f32 {
    // When the scene has disabled metering, the host binds its tile grid
    // here instead of a 1x1 exposure state. Never consume a stale EV.
    if g.meter.w>0.0 && textureDimensions(meterState).x==1u {
        return g.grade.x+decodeExposure(textureLoad(meterState,vec2i(0),0).rg);
    }
    return g.grade.x;
}
fn density(x: f32) -> f32 {
    let y=x*(x+0.029*exp2(g.film.w))/(x*(x+0.316)+0.089);
    return pow(y,max(0.01,g.grade.y));
}
fn filmGrade(scene: vec3f) -> vec3f {
    let gain=exp2(vec3f(0.26,-0.026,-0.36)*g.film.y+vec3f(0.16,-0.10,0.19)*g.film.z);
    var rgb=max(scene,vec3f(0))*(gain/luminance(gain));
    let stop=log2(max(luminance(rgb),1.e-7)/0.18);
    let low=1.0-smoothstep(-3.0,0.1,stop);
    let high=smoothstep(0.15,2.7,stop);
    rgb*=exp2(g.shadows.rgb*low+g.midtones.rgb*(1.0-low-high)+g.highlights.rgb*high);
    let l=luminance(rgb);
    let least=min(rgb.r,min(rgb.g,rgb.b));
    let saturation=min(max(0.0,g.grade.z),l/max(1.e-7,l-least));
    rgb=mix(vec3f(l),rgb,saturation);
    let peak=max(rgb.r,max(rgb.g,rgb.b));
    let anchor=mix(l,peak,0.25);
    let limit=density(peak);
    let scale=min(density(anchor)/max(1.e-7,anchor),limit/max(1.e-7,peak));
    let white=l*l/(l*l+24.0);
    let mapped=mix(rgb*scale,vec3f(limit),white);
    let floorLevel=0.00085*(1.0+g.film.w)*(1.0+g.film.w);
    return vec3f(floorLevel)+mapped*(1.0-floorLevel);
}
