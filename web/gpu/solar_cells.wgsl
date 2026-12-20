// Material filtering is shared by the direct and visibility-buffer paths.
// In the latter the derivatives come from the hit triangle, even at its edges.
fn conductor(phase: f32, span: f32, thickness: f32) -> f32 {
    let x = abs(fract(phase+0.5)-0.5);
    let h = max(0.00001,0.5*span);
    let amount = max(0.0,min(x+h,thickness)-max(x-h,-thickness))/(2.0*h);
    return mix(amount,2.0*thickness,smoothstep(0.35,1.0,span));
}
// Integrate unresolved curvature into GGX slope variance. Apply twice
// the box pixel variance (1/12 per axis) to the reflected lobe. Bound
// the contribution of helper lanes extrapolated beyond a thin silhouette.
fn stellarBend(nx: vec3f, ny: vec3f) -> f32 {
    return min(0.19,(dot(nx,nx)+dot(ny,ny))*(1.0/6.0));
}
// Preserve the sharp highlight on resolved blades. As the UV patch
// shrinks, use its curvature or, for subpixel metal, the unresolved
// edge footprint. Both describe the same patch so take the larger one.
fn stellarRoughness(rough: f32, metal: f32, footprint: vec2f, bend: f32) -> f32 {
    let span = max(footprint.x,footprint.y);
    let curve = smoothstep(0.055,0.175,span)*bend;
    let edge = 0.24*smoothstep(0.72,2.5,span)*smoothstep(0.14,0.42,metal);
    let alpha = rough*rough;
    return sqrt(sqrt(alpha*alpha+max(curve,edge)));
}
fn solarFinish(kind: f32, point: vec3f, width: vec3f, st: vec2f, footprint: vec2f, nv: f32,
               stx: vec2f, sty: vec2f, dx: vec3f, dy: vec3f, normal: ptr<function,vec3f>,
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
    if(kind<8.0 || kind>=10.0) {
        // Two projections in part space keep the heat tint and the scratches
        // attached to the casting as the bearings turn beneath the lights.
        let plane = vec2f(dot(point,vec3f(0.376,0.881,-0.276)),dot(point,vec3f(0.91,-0.251,0.33)));
        let stock = vec2f(dot(point,vec3f(-0.585,0.372,0.717)),dot(point,vec3f(0.652,0.727,-0.275)));
        let size = length(width);
        let dust = (valueNoise(plane*4.8)-0.5)*(1.0-smoothstep(0.35,1.25,4.8*size));
        let grit = (valueNoise(plane*47.0)-0.5)*(1.0-smoothstep(0.35,1.15,47.0*size));
        let fine = 1.0-smoothstep(0.008,0.048,size);
        *base *= 1.0+0.208*grit+0.178*dust;
        *rough += 0.083*grit+0.074*dust;
        *ao *= 0.97+0.052*dust;

        if(fine>0.0 && kind!=5.0) {
            // Recover the physical span of the UV patch from its Jacobian.
            // These derivatives also work for the visibility-buffer path.
            let det = stx.x*sty.y-stx.y*sty.x;
            let tu = (dx*sty.y-dy*stx.y)*sign(det);
            let tv = (dy*stx.x-dx*sty.x)*sign(det);
            var slope = vec2f(0.0);
            let brushed = (valueNoise(stock*vec2f(8.0,110.0)+42.0)-0.5)*(1.0-smoothstep(0.29,1.1,110.0*size));
            let scuff = valueNoise(stock*vec2f(89.0,5.0)+0.41*dust)-0.5;
            let scratch = smoothstep(0.254,0.452,scuff+0.24*grit)*(1.0-smoothstep(0.29,1.0,89.0*size));
            if(kind==1.0 || kind==13.0) {
                // Inset service covers on broad painted and ceramic faces.
                // Keep lettering, narrow trim, and unparameterized caps intact.
                let span = vec2f(length(tu),length(tv))/max(abs(det),1.e-12);
                let shortSide = min(span.x,span.y);
                let scale = clamp(shortSide,0.1,0.66);
                let clearance = min(st,1.0-st)*span/scale;
                let px = max(footprint.x*span.x,footprint.y*span.y)/scale;
                let coverage = smoothstep(0.12,0.27,shortSide)*(1.0-smoothstep(0.016,0.064,px));
                let line = min(clearance.x,clearance.y);
                // End caps are projected in local XY or ZY. Their UV origin
                // can cross a stencil and does not identify a panel edge.
                let mapped = smoothstep(0.002,0.012,min(length(st-point.xy),length(st-point.zy)));
                let plate = coverage*mapped*fine;
                if(plate>0.0 && line>0.0 && line<0.24) {
                    // A chamfer across the corner leaves room for a flush
                    // quarter-turn fastener. The channel sits just inside it.
                    let bevel = (clearance.x+clearance.y-0.098)*0.7071;
                    let edge = min(line,bevel);
                    let gasket = (1.0-smoothstep(0.007,0.018+0.45*px,abs(edge-0.058)))*plate;
                    let shoulder = (1.0-smoothstep(0.013,0.052,abs(edge-0.058)))*plate;
                    let lip = (1.0-smoothstep(0.005,0.025+0.36*px,abs(edge-0.088)))*plate;
                    let offset = clearance-0.153;
                    let radius = length(offset);
                    let countersink = (1.0-smoothstep(0.029,0.042+0.28*px,radius))*plate;
                    let head = (1.0-smoothstep(0.016,0.026+0.21*px,radius))*plate;
                    let notch = head*(1.0-smoothstep(0.003,0.008+0.4*px,abs(dot(offset,vec2f(0.8,0.6)))));
                    let cut = smoothstep(0.092,0.275,grit+0.49*dust);
                    let raw = clamp(lip*(0.29+0.71*cut)+head,0.0,1.0);
                    *base = mix(*base,vec3f(0.62,0.645,0.653),raw);
                    *base *= 1.0-0.65*gasket-0.21*shoulder-0.75*(countersink-head+notch);
                    *metal = mix(*metal,0.84,raw);
                    *rough += 0.15*(gasket+countersink-head)-0.116*raw;
                    *ao *= 1.0-0.46*max(gasket,countersink-head);
                    var side = vec2f(1.0,0.0);
                    if(clearance.y<clearance.x) { side = vec2f(0.0,1.0); }
                    if(bevel<line) { side = vec2f(0.7071); }
                    let roll = shoulder*clamp((0.058-edge)*9.0,-0.23,0.23)-0.11*lip;
                    slope += sign(0.5-st)*(side*roll+offset*(head*8.0-3.1*countersink));
                }
                // The small enamel markings and the flat ID plates have a
                // clear coat, unlike the unprotected panels around them.
                let exposed = 0.18+0.82*mapped*smoothstep(0.08,0.22,shortSide);
                let ash = (valueNoise(stock*vec2f(8.0,19.5)+0.39*dust)-0.5)*(1.0-smoothstep(0.32,1.15,19.5*size))*fine;
                let scrub = smoothstep(0.271,0.549,grit+0.63*ash+0.19*brushed)*fine*exposed;
                *base *= 1.0+0.19*ash*exposed;
                *rough += 0.101*ash*exposed;
                *base = mix(*base,vec3f(0.236,0.188,0.127),scrub*0.78);
                *rough += scrub*0.126;
                slope += vec2f(grit,brushed)*(0.042*exposed);
            } else {
                // Brush along the tool pass. Fade along its narrow axis
                // before the mark falls below a pixel.
                let cycles = 103.0*footprint.x+3.0*footprint.y;
                let tooling = (valueNoise(st*vec2f(103.0,3.0)+0.52*dust)-0.5)*(1.0-smoothstep(0.24,0.94,cycles))*fine;
                var satin = 1.0;
                if(kind==11.0) { satin = 0.32; }
                if(kind==10.0) {
                    let oxide = smoothstep(0.135,0.616,dust+0.48*grit)*fine;
                    *base = mix(*base,vec3f(0.166,0.111,0.081),0.49*oxide);
                    *rough += 0.143*oxide;
                    *metal -= 0.19*oxide;
                }
                *base *= 1.0+satin*(0.15*tooling+0.09*brushed);
                *rough += satin*(0.068*tooling+0.067*brushed);
                slope += vec2f(0.038*tooling+0.007*grit,0.019*brushed)*satin;
            }
            *base += vec3f(0.128,0.128,0.132)*scratch;
            *rough += 0.088*scratch;
            let bump = safeUnit(tu)*slope.x+safeUnit(tv)*slope.y;
            *normal = safeUnit(*normal+(bump-*normal*dot(*normal,bump))*fine);
        }
        let finish = max(0.095,*rough);
        *rough = sqrt(finish*finish+variance);
    }
}
