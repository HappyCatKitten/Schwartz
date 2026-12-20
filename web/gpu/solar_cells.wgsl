// Material filtering is shared by the direct and visibility-buffer paths.
// In the latter the derivatives come from the hit triangle, even at its edges.
fn conductor(phase: f32, span: f32, thickness: f32) -> f32 {
    let x = abs(fract(phase+0.5)-0.5);
    let h = max(0.00001,0.5*span);
    let amount = max(0.0,min(x+h,thickness)-max(x-h,-thickness))/(2.0*h);
    return mix(amount,2.0*thickness,smoothstep(0.35,1.0,span));
}
fn solarFinish(kind: f32, point: vec3f, width: vec3f, st: vec2f, footprint: vec2f, nv: f32,
               base: ptr<function,vec3f>, rough: ptr<function,f32>, metal: ptr<function,f32>,
               glow: ptr<function,f32>, ao: ptr<function,f32>) {
    // Panel UVs span the face. Broaden narrow highlights as the pixel
    // starts to cover a whole fitting or a large arc of a cylindrical rim.
    let spread = clamp((max(footprint.x,footprint.y)-0.12)*0.88,0.0,0.55);
    let variance = spread*spread;
    // Timed bus. U is the arrival time in seconds, V spans the strip.
    if kind==16.0 {
        let age=select(g.stellarCycle.x,g.eye.w,g.stellarCycle.x<0.0)-st.x;
        let on=smoothstep(-0.093,0.044,age);
        let signal=exp2(-34.0*age*age);
        let coverage=inverseSqrt(max(1.0,footprint.y));
        *base=mix(*base,vec3f(1,0.96,0.81),0.56*signal)*(0.14+0.86*on)*coverage;
        *glow=(2.65*on+11.0*signal)*coverage;
        *rough=0.46;
        *metal=0.18;
        return;
    }
    if kind==3.0 || kind==4.0 || kind==14.0 {
        *rough = sqrt(0.04+variance);
        *metal = 0.12;
        *glow = select(5.0,16.0*g.stellarCycle.y,kind==14.0);
        if kind==14.0 {
            *base = mix(*base,vec3f(1,0.876,0.63),smoothstep(1.0,6.0,g.stellarCycle.y)*0.71);
        }
        // A hit on a subpixel strip should not inject a full pixel of
        // radiance into bloom. Share the coverage rolloff between the
        // luminous core and the light reflected from the housing.
        let coverage = inverseSqrt(max(1.0,footprint.x)*max(1.0,footprint.y));
        *base *= coverage;
        *glow *= coverage;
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
        let bevel = max(0.045,0.5*(w.x+w.y));
        let corner = 1.0-smoothstep(0.905-bevel,0.905+bevel,at.x+at.y);
        let wafer = (hash2D(floor(xy))-0.5)*fine;
        let seam = max(conductor(xy.x,w.x,0.011),conductor(xy.y,w.y,0.011));
        let contact = max(conductor(xy.x*3.0+0.5,w.x*3.0,0.012),conductor(xy.y*28.0,w.y*28.0,0.038)*0.19);
        let oxide = mix(vec3f(0.029,0.049,0.063),vec3f(0.089,0.12,0.15),0.5+0.5*cos(nv*9.0));
        *base = 0.11*(*base)+0.85*oxide+wafer*vec3f(0.022,0.035,0.047)+fresnel*vec3f(0.094,0.112,0.13);
        *base *= mix(1.0,corner*0.79+0.21,fine);
        *base = mix(*base,vec3f(0.011,0.028,0.055),seam*0.85);
        *base = mix(*base,vec3f(0.609,0.672,0.705),contact*0.25);
        let coat = 0.188+0.055*wafer+0.105*seam;
        *rough = sqrt(coat*coat+variance);
        *metal = 0.55+0.345*contact;
        return;
    }
    if kind==15.0 {
        *base = (*base)*(0.55+0.45*s)+vec3f(0.05,0.13,0.2)*(1.0-s);
        *base += (0.3+0.7*fresnel)*(0.5+0.5*cos(vec3f(9,13,17)*s+vec3f(3,1,0)))*vec3f(0.24,0.34,0.44);
        *rough = sqrt(0.094*0.094+variance);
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
        // Filter each octave in noise cells per pixel. The long grooves
        // remain visible at macro distance without random pinprick glints.
        let wear = (valueNoise(plane*41.0)-0.5)*(1.0-smoothstep(0.35,1.25,41.0*size));
        let stain = (valueNoise(plane*4.8)-0.5)*(1.0-smoothstep(0.35,1.25,4.8*size));
        var grain = 0.0;
        var etch = 0.0;
        if size<0.012 {
            grain = (valueNoise(plane*vec2f(24,320))-0.5)*(1.0-smoothstep(0.35,1.25,320.0*size));
            let marks = valueNoise(plane*vec2f(8,104)+42.0);
            etch = smoothstep(0.78,0.94,marks)*(1.0-smoothstep(0.25,1.0,104.0*size));
        }
        *base *= 1.0+0.31*wear+0.33*grain+0.25*stain;
        *base += vec3f(0.058,0.059,0.063)*etch;
        *rough += 0.143*wear+0.19*grain+0.098*stain+0.24*etch;
        *ao *= 0.97+0.052*stain;
        *rough = sqrt((*rough)*(*rough)+variance);
    }
}
