// Footprint-aware printed conductors. Integrating across the footprint keeps
// the silver lines from flickering as the cell banks recede into the distance.
float conductor(float phase, float span, float thickness) {
    float x=abs(fract(phase+.5)-.5);
    float h=max(.00001,.5*span);
    float amount=max(0.,min(x+h,thickness)-max(x-h,-thickness))/(2.*h);
    return mix(amount,2.*thickness,smoothstep(.35,1.,span));
}
// Integrate unresolved curvature into GGX slope variance. Apply twice
// the box pixel variance (1/12 per axis) to the reflected lobe. Bound
// the contribution of helper lanes extrapolated beyond a thin silhouette.
float stellarBend(vec3 nx,vec3 ny) {
    return min(0.19,(dot(nx,nx)+dot(ny,ny))*(1.0/6.0));
}
// Preserve the sharp highlight on resolved blades. As the UV patch
// shrinks, use its curvature or, for subpixel metal, the unresolved
// edge footprint. Both describe the same patch so take the larger one.
float stellarRoughness(float rough,float metal,vec2 footprint,float bend) {
    float span=max(footprint.x,footprint.y);
    float curve=smoothstep(.055,.175,span)*bend;
    float edge=.24*smoothstep(.72,2.5,span)*smoothstep(.14,.42,metal);
    float alpha=rough*rough;
    return sqrt(sqrt(alpha*alpha+max(curve,edge)));
}
void solarFinish(float kind, vec3 point, vec3 width, vec2 st, vec2 footprint, float nv,
                 vec2 stx, vec2 sty, vec3 dx, vec3 dy, inout vec3 normal,
                 inout vec3 base, inout float rough, inout float metal, inout float glow, inout float ao) {
    // Panel UVs span the face. Broaden narrow highlights as the pixel
    // starts to cover a whole fitting or a large arc of a cylindrical rim.
    float spread=clamp((max(footprint.x,footprint.y)-.12)*.88,0.,.55);
    float variance=spread*spread;
    // Timed bus. U is the arrival time in seconds, V spans the strip.
    if(kind==16.) {
        float age=(uStellarCycle.x<0.?uEye.w:uStellarCycle.x)-st.x;
        float on=smoothstep(-.093,.044,age);
        float signal=exp2(-34.*age*age);
        float coverage=inversesqrt(max(1.,footprint.y));
        base=mix(base,vec3(1.,.96,.81),.56*signal)*(.14+.86*on)*coverage;
        glow=(2.65*on+11.*signal)*coverage;
        rough=.46;metal=.18;
        return;
    }
    if(kind==3.||kind==4.||kind==14.) {
        rough=sqrt(.04+variance); metal=.12;
        glow=kind==14.?16.*uStellarCycle.y:5.;
        if(kind==14.){
            base=mix(base,vec3(1.,.876,.63),smoothstep(1.,6.,uStellarCycle.y)*.71);
        }
        // A hit on a subpixel strip should not inject a full pixel of
        // radiance into bloom. Share the coverage rolloff between the
        // luminous core and the light reflected from the housing.
        float coverage=inversesqrt(max(1.,footprint.x)*max(1.,footprint.y));
        base*=coverage;
        glow*=coverage;
        return;
    }
    float fresnel=pow5(1.-sat(nv));
    if(kind==12.) {
        // Individual coated wafers, chamfered cell corners, interconnects,
        // bus bars and combs of very fine current-collecting fingers.
        vec2 pitch=vec2(12.,16.);
        vec2 xy=st*pitch,w=footprint*pitch;
        vec2 at=abs(fract(xy)-.5);
        float fine=1.-smoothstep(.15,.83,max(w.x,w.y));
        float bevel=max(.045,.5*(w.x+w.y));
        float corner=1.-smoothstep(.905-bevel,.905+bevel,at.x+at.y);
        float wafer=(hash(floor(xy))-.5)*fine;
        float seam=max(conductor(xy.x,w.x,.011),conductor(xy.y,w.y,.011));
        float contact=max(conductor(xy.x*3.+.5,w.x*3.,.012),conductor(xy.y*28.,w.y*28.,.038)*.19);
        vec3 oxide=mix(vec3(.029,.049,.063),vec3(.089,.12,.15),.5+.5*cos(nv*9.));
        base=.11*base+.85*oxide+wafer*vec3(.022,.035,.047)+fresnel*vec3(.094,.112,.13);
        base*=mix(1.,corner*.79+.21,fine);
        base=mix(base,vec3(.011,.028,.055),seam*.85);
        base=mix(base,vec3(.609,.672,.705),contact*.25);
        float coat=.188+.055*wafer+.105*seam;
        rough=sqrt(coat*coat+variance);
        metal=.55+.345*contact;
        return;
    }
    if(kind==15.) {
        float s=sat(nv);
        base=base*(.55+.45*s)+vec3(.05,.13,.2)*(1.-s);
        base+=(.3+.7*fresnel)*(.5+.5*cos(vec3(9.,13.,17.)*s+vec3(3.,1.,0.)))*vec3(.24,.34,.44);
        rough=sqrt(.094*.094+variance); metal=.71; glow=.083;
        return;
    }
    if(kind==1.) { metal=.12; rough=.369; }
    if(kind==2.) { metal=.86; rough=.322; }
    if(kind==5.) { metal=.031; rough=.674; }
    if(kind==10.) { metal=.89; rough=.277; }
    if(kind==11.) { metal=.967; rough=.15; }
    if(kind==13.) { metal=.40; rough=.333; }
    if(kind<8.0 || kind>=10.0) {
        // Two projections in part space keep the heat tint and the scratches
        // attached to the casting as the bearings turn beneath the lights.
        vec2 plane = vec2(dot(point,vec3(0.376,0.881,-0.276)),dot(point,vec3(0.91,-0.251,0.33)));
        vec2 stock = vec2(dot(point,vec3(-0.585,0.372,0.717)),dot(point,vec3(0.652,0.727,-0.275)));
        float size = length(width);
        float dust = (noise(plane*4.8)-0.5)*(1.0-smoothstep(0.35,1.25,4.8*size));
        float grit = (noise(plane*47.0)-0.5)*(1.0-smoothstep(0.35,1.15,47.0*size));
        float fine = 1.0-smoothstep(0.008,0.048,size);
        base *= 1.0+0.208*grit+0.178*dust;
        rough += 0.083*grit+0.074*dust;
        ao *= 0.97+0.052*dust;

        if(fine>0.0 && kind!=5.0) {
            // Recover the physical span of the UV patch from its Jacobian.
            // These derivatives also work for the visibility-buffer path.
            float det = stx.x*sty.y-stx.y*sty.x;
            vec3 tu = (dx*sty.y-dy*stx.y)*sign(det);
            vec3 tv = (dy*stx.x-dx*sty.x)*sign(det);
            vec2 slope = vec2(0.0);
            float brushed = (noise(stock*vec2(8.0,110.0)+42.0)-0.5)*(1.0-smoothstep(0.29,1.1,110.0*size));
            float scuff = noise(stock*vec2(89.0,5.0)+0.41*dust)-0.5;
            float scratch = smoothstep(0.254,0.452,scuff+0.24*grit)*(1.0-smoothstep(0.29,1.0,89.0*size));
            if(kind==1.0 || kind==13.0) {
                // Inset service covers on broad painted and ceramic faces.
                // Keep lettering, narrow trim, and unparameterized caps intact.
                vec2 span = vec2(length(tu),length(tv))/max(abs(det),1.e-12);
                float shortSide = min(span.x,span.y);
                float scale = clamp(shortSide,0.1,0.66);
                vec2 clearance = min(st,1.0-st)*span/scale;
                float px = max(footprint.x*span.x,footprint.y*span.y)/scale;
                float coverage = smoothstep(0.12,0.27,shortSide)*(1.0-smoothstep(0.016,0.064,px));
                float line = min(clearance.x,clearance.y);
                // End caps are projected in local XY or ZY. Their UV origin
                // can cross a stencil and does not identify a panel edge.
                float mapped = smoothstep(0.002,0.012,min(length(st-point.xy),length(st-point.zy)));
                float plate = coverage*mapped*fine;
                if(plate>0.0 && line>0.0 && line<0.24) {
                    // A chamfer across the corner leaves room for a flush
                    // quarter-turn fastener. The channel sits just inside it.
                    float bevel = (clearance.x+clearance.y-0.098)*0.7071;
                    float edge = min(line,bevel);
                    float gasket = (1.0-smoothstep(0.007,0.018+0.45*px,abs(edge-0.058)))*plate;
                    float shoulder = (1.0-smoothstep(0.013,0.052,abs(edge-0.058)))*plate;
                    float lip = (1.0-smoothstep(0.005,0.025+0.36*px,abs(edge-0.088)))*plate;
                    vec2 offset = clearance-0.153;
                    float radius = length(offset);
                    float countersink = (1.0-smoothstep(0.029,0.042+0.28*px,radius))*plate;
                    float head = (1.0-smoothstep(0.016,0.026+0.21*px,radius))*plate;
                    float notch = head*(1.0-smoothstep(0.003,0.008+0.4*px,abs(dot(offset,vec2(0.8,0.6)))));
                    float cut = smoothstep(0.092,0.275,grit+0.49*dust);
                    float raw = clamp(lip*(0.29+0.71*cut)+head,0.0,1.0);
                    base = mix(base,vec3(0.62,0.645,0.653),raw);
                    base *= 1.0-0.65*gasket-0.21*shoulder-0.75*(countersink-head+notch);
                    metal = mix(metal,0.84,raw);
                    rough += 0.15*(gasket+countersink-head)-0.116*raw;
                    ao *= 1.0-0.46*max(gasket,countersink-head);
                    vec2 side = vec2(1.0,0.0);
                    if(clearance.y<clearance.x) { side = vec2(0.0,1.0); }
                    if(bevel<line) { side = vec2(0.7071); }
                    float roll = shoulder*clamp((0.058-edge)*9.0,-0.23,0.23)-0.11*lip;
                    slope += sign(0.5-st)*(side*roll+offset*(head*8.0-3.1*countersink));
                }
                // The small enamel markings and the flat ID plates have a
                // clear coat, unlike the unprotected panels around them.
                float exposed = 0.18+0.82*mapped*smoothstep(0.08,0.22,shortSide);
                float ash = (noise(stock*vec2(8.0,19.5)+0.39*dust)-0.5)*(1.0-smoothstep(0.32,1.15,19.5*size))*fine;
                float scrub = smoothstep(0.271,0.549,grit+0.63*ash+0.19*brushed)*fine*exposed;
                base *= 1.0+0.19*ash*exposed;
                rough += 0.101*ash*exposed;
                base = mix(base,vec3(0.236,0.188,0.127),scrub*0.78);
                rough += scrub*0.126;
                slope += vec2(grit,brushed)*(0.042*exposed);
            } else {
                // Brush along the tool pass. Fade along its narrow axis
                // before the mark falls below a pixel.
                float cycles = 103.0*footprint.x+3.0*footprint.y;
                float tooling = (noise(st*vec2(103.0,3.0)+0.52*dust)-0.5)*(1.0-smoothstep(0.24,0.94,cycles))*fine;
                float satin = 1.0;
                if(kind==11.0) { satin = 0.32; }
                if(kind==10.0) {
                    float oxide = smoothstep(0.135,0.616,dust+0.48*grit)*fine;
                    base = mix(base,vec3(0.166,0.111,0.081),0.49*oxide);
                    rough += 0.143*oxide;
                    metal -= 0.19*oxide;
                }
                base *= 1.0+satin*(0.15*tooling+0.09*brushed);
                rough += satin*(0.068*tooling+0.067*brushed);
                slope += vec2(0.038*tooling+0.007*grit,0.019*brushed)*satin;
            }
            base += vec3(0.128,0.128,0.132)*scratch;
            rough += 0.088*scratch;
            vec3 bump = unit(tu)*slope.x+unit(tv)*slope.y;
            normal = unit(normal+(bump-normal*dot(normal,bump))*fine);
        }
        float finish = max(0.095,rough);
        rough = sqrt(finish*finish+variance);
    }
}
