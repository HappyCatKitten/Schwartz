// Footprint-aware printed conductors. Integrating across the footprint keeps
// the silver lines from flickering as the cell banks recede into the distance.
float conductor(float phase, float span, float thickness) {
    float x=abs(fract(phase+.5)-.5);
    float h=max(.00001,.5*span);
    float amount=max(0.,min(x+h,thickness)-max(x-h,-thickness))/(2.*h);
    return mix(amount,2.*thickness,smoothstep(.35,1.,span));
}
void solarFinish(float kind, vec3 point, vec3 width, vec2 st, vec2 footprint, float nv,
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
    if(kind<8.||kind>=10.) {
        // Local space keeps machining marks attached to the rotating hub.
        vec2 plane=vec2(dot(point,vec3(.376,.881,-.276)),dot(point,vec3(.91,-.251,.33)));
        float size=length(width);
        // Filter each octave in noise cells per pixel. The long grooves
        // remain visible at macro distance without random pinprick glints.
        float wear=(noise(plane*41.)-.5)*(1.-smoothstep(.35,1.25,41.*size));
        float stain=(noise(plane*4.8)-.5)*(1.-smoothstep(.35,1.25,4.8*size));
        float grain=0.,etch=0.;
        if(size<.012) {
            grain=(noise(plane*vec2(24.,320.))-.5)*(1.-smoothstep(.35,1.25,320.*size));
            float marks=noise(plane*vec2(8.,104.)+42.);
            etch=smoothstep(.78,.94,marks)*(1.-smoothstep(.25,1.,104.*size));
        }
        base*=1.+.31*wear+.33*grain+.25*stain;
        base+=vec3(.058,.059,.063)*etch;
        rough+=.143*wear+.19*grain+.098*stain+.24*etch;
        ao*=.97+.052*stain;
        rough=sqrt(rough*rough+variance);
    }
}
