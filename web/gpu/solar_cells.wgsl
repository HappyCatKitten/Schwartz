// Material filtering is shared by the direct and visibility-buffer paths.
// In the latter the derivatives come from the hit triangle, even at its edges.
fn solarNoise(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let t = f*f*(3.0-2.0*f);
    return mix(mix(solarHash(i),solarHash(i+vec2f(1,0)),t.x),
               mix(solarHash(i+vec2f(0,1)),solarHash(i+vec2f(1)),t.x),t.y);
}
fn conductor(phase: f32, span: f32, thickness: f32) -> f32 {
    let x = abs(fract(phase+0.5)-0.5);
    let h = max(0.00001,0.5*span);
    let amount = max(0.0,min(x+h,thickness)-max(x-h,-thickness))/(2.0*h);
    return mix(amount,2.0*thickness,smoothstep(0.35,1.0,span));
}
fn solarFinish(kind: f32, point: vec3f, width: vec3f, st: vec2f, footprint: vec2f, nv: f32,
               base: ptr<function,vec3f>, rough: ptr<function,f32>, metal: ptr<function,f32>,
               glow: ptr<function,f32>, ao: ptr<function,f32>) {
    if kind==3.0 || kind==4.0 || kind==14.0 {
        *rough = 0.2;
        *metal = 0.12;
        *glow = select(5.0,16.0*g.stellarCycle.y,kind==14.0);
        if kind==14.0 {
            *base = mix(*base,vec3f(1,0.876,0.63),smoothstep(1.0,6.0,g.stellarCycle.y)*0.71);
        }
        return;
    }
    let s = clamp(nv,0.0,1.0);
    let v = 1.0-s;
    let fresnel = v*v*v*v*v;
    if kind==12.0 {
        // Coated wafers, chamfers, two levels of metal interconnects.
        let pitch = vec2f(12,16);
        let xy = st*pitch;
        let w = footprint*pitch;
        let at = abs(fract(xy)-0.5);
        let fine = 1.0-smoothstep(0.15,0.83,max(w.x,w.y));
        let corner = 1.0-smoothstep(0.86,0.95,at.x+at.y);
        let wafer = (solarHash(floor(xy))-0.5)*fine;
        let seam = max(conductor(xy.x,w.x,0.011),conductor(xy.y,w.y,0.011));
        let contact = max(conductor(xy.x*3.0+0.5,w.x*3.0,0.012),conductor(xy.y*28.0,w.y*28.0,0.038)*0.19);
        let oxide = mix(vec3f(0.12,0.219,0.329),vec3f(0.159,0.276,0.482),0.5+0.5*cos(nv*9.0));
        *base = 0.36*(*base)+0.86*oxide+wafer*vec3f(0.06,0.095,0.127)+fresnel*vec3f(0.071,0.177,0.228);
        *base *= mix(1.0,corner*0.79+0.21,fine);
        *base = mix(*base,vec3f(0.011,0.028,0.055),seam*0.85);
        *base = mix(*base,vec3f(0.609,0.672,0.705),contact*0.59);
        *rough = 0.188+0.055*wafer+0.105*seam;
        *metal = 0.55+0.345*contact;
        return;
    }
    if kind==15.0 {
        *base = (*base)*(0.55+0.45*s)+vec3f(0.05,0.13,0.2)*(1.0-s);
        *base += (0.3+0.7*fresnel)*(0.5+0.5*cos(vec3f(9,13,17)*s+vec3f(3,1,0)))*vec3f(0.24,0.34,0.44);
        *rough = 0.094;
        *metal = 0.71;
        *glow = 0.083;
        return;
    }
    switch i32(kind) {
        case 1: { *metal = 0.12; *rough = 0.369; }
        case 2: { *metal = 0.86; *rough = 0.322; }
        case 5: { *metal = 0.031; *rough = 0.674; }
        case 10: { *metal = 0.89; *rough = 0.277; }
        case 11: { *metal = 0.967; *rough = 0.15; }
        case 13: { *metal = 0.4; *rough = 0.333; }
        default: {}
    }
    if kind<8.0 || kind>=10.0 {
        let plane = vec2f(dot(point,vec3f(0.376,0.881,-0.276)),dot(point,vec3f(0.91,-0.251,0.33)));
        let size = length(width);
        let wear = (solarNoise(plane*41.0)-0.5)*(1.0-smoothstep(0.009,0.051,size));
        let grain = (solarNoise(plane*vec2f(46,1704))-0.5)*(1.0-smoothstep(0.0012,0.0048,size));
        let stain = (solarNoise(plane*4.8)-0.5)*(1.0-smoothstep(0.043,0.39,size));
        var etch = 0.0;
        if size<0.012 {
            let marks = solarNoise(plane*vec2f(13,364)+42.0);
            etch = smoothstep(0.78,0.94,marks)*(1.0-smoothstep(0.003,0.012,size));
        }
        *base *= 1.0+0.093*wear+0.17*grain+0.12*stain;
        *base += vec3f(0.058,0.059,0.063)*etch;
        *rough += 0.091*wear+0.165*grain+0.079*stain+0.12*etch;
        *ao *= 0.97+0.052*stain;
    }
}
