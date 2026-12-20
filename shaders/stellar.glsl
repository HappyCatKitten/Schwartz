// A world-space stellar photosphere and optically thin magnetic streamers.
// All distances below are measured in photosphere radii. The closest
// opaque raster sample clips the ray integral, including through the lattice.
vec4 fieldHash(vec4 p) {
    p=fract(p*.1031);
    p*=p+33.33;
    return fract((p+p)*p);
}
float fieldNoise(vec3 p) {
    vec3 i=floor(p), f=fract(p);
    vec3 u=f*f*(3.-2.*f);
    vec4 corners=dot(i,vec3(1.,157.,79.))+vec4(0.,1.,157.,158.);
    vec4 h=mix(fieldHash(corners),fieldHash(corners+79.),u.z);
    vec2 k=mix(h.xz,h.yw,u.x);
    return mix(k.x,k.y,u.y);
}
const mat3 axisTurn=mat3(.00,.8,.60,-.80,.36,-.48,-.60,-.48,.64);
float fieldFractal(vec3 p) {
    float a=fieldNoise(p);
    p=axisTurn*p*2.08;
    a+=fieldNoise(p)*.52;
    p=axisTurn*p*2.17;
    a+=fieldNoise(p)*.281;
    p=axisTurn*p*2.01;
    a+=fieldNoise(p)*.151;
    return a*.51;
}
vec3 pinStars(vec2 point,float scale,float width,float chance) {
    vec2 tile=point*scale;
    vec2 key=floor(tile);
    float h=hash(key+12.);
    if(h>=chance)return vec3(0.);
    vec2 off=(fract(tile)-.5)-(vec2(hash(key+168.),hash(key-71.))-.5)*.64;
    float size=scale*width;
    float power=hash(key-527.);
    float sigma=sqrt(.00021+.00045*power+.093*size*size);
    float falloff=exp(-dot(off,off)/sq(sigma));
    float brightness=(.18+3.1*pow5(power))*min(1.2,.0055/sq(sigma));
    vec3 temperature=mix(vec3(.478,.695,1.),vec3(1.,.817,.563),hash(key+28.));
    return temperature*brightness*falloff;
}
vec3 deepSpace(vec3 ray,float width) {
    vec2 sphere=packNormal(axisTurn*ray)-.5;
    float w=max(.00001,width*.38);
    vec3 stars=pinStars(sphere,68.,w,.091)+pinStars(sphere,176.,w,.156)*.57;
    stars+=pinStars(sphere,394.,w,.162)*.116;
    // The galactic equator subtends a narrow strip at infinity. Dense
    // knotting in the lane cuts out distant stars as well as scattered light.
    float through=dot(ray,vec3(.237,.851,-.469));
    vec3 v=vec3(dot(ray,vec3(.966,-.261,.019)),through,ray.z);
    float warp=fieldFractal(4.4*v+3.);
    float dust=fieldFractal(12.*v+7.13+warp);
    float clouds=fieldFractal(37.*v+2.18*dust+warp);
    float veil=fieldFractal(115.*v+3.3*dust+clouds*2.);
    float axis=through+.034+.21*(warp-.5)+.095*(dust-.5);
    float band=exp(-4.3*abs(axis));
    float core=exp(-22.*abs(axis+.08*(clouds-.5)));
    float extinct=1.-.94*smoothstep(.454,.65,.6*clouds+.4*veil);
    vec3 gas=mix(vec3(.019,.051,.069),vec3(.096,.062,.041),smoothstep(.24,.79,.69*dust+.31*warp));
    float fog=fieldFractal(17.*v+vec3(3.2*clouds,.5*veil,1.3*dust));
    gas*=band*(.18+1.56*sq(veil))*(.48+2.32*core)*extinct*(.32+1.31*fog);
    gas+=vec3(.016,.043,.061)*sq(band)*smoothstep(.43,.75,veil)*smoothstep(.25,.68,clouds);
    float glitter=pow5(fieldNoise(v*540.)*veil)*1.32;
    vec3 clusters=pinStars(sphere,530.,w,.38)*.49*band*extinct;
    return (vec3(.0003,.00065,.0016)+(gas+band*core*glitter)*uStellarCycle.w+
            clusters+stars*(.48+2.22*band*extinct))*uPlasma.z;
}

// A broad convective flow twists the surface into ribbons. Use the same
// magnetic potential for the dark channels, hot edges and penumbral strands.
// The fine structure fades towards the horizon and in distant wide shots.
vec3 photosphere(vec3 n,float cosine,float clock,float footprint) {
    vec3 drift=vec3(.24,.57,-.19)*clock;
    float pixel=footprint/max(.24,cosine);
    vec3 flow=vec3(fieldFractal(n*2.7+drift),
                   fieldFractal(n*3.1-drift+3.),
                   fieldFractal(n*3.7+drift.yzx+51.))-.5;
    vec3 p=n+.29*flow;
    float braid=fieldFractal(6.7*p-drift*.62);
    float eddy=fieldFractal(14.*p+flow*1.6+drift);
    vec3 twisted=p+.032*vec3(eddy,braid,-eddy)+.026*cross(n,flow);
    float flux=fieldFractal(3.95*twisted+.52*eddy+drift*.48);
    float curl=fieldFractal(31.*twisted+flux*4.+eddy*1.8-drift);
    float grain=fieldFractal(130.*n+flow*3.2+drift+curl*2.7);
    float frost=fieldNoise(455.*n+grain*3.5+drift);
    float knots=(grain-.5)*(1.-smoothstep(.003,.016,pixel))+
                .55*(frost-.5)*(1.-smoothstep(.0012,.006,pixel));
    float r=flux+.21*(eddy-.5)+.12*(curl-.5);
    float umbra=smoothstep(.161,.4,r+.14*knots);
    float strand=exp(-30.*abs(r-.411+.21*(curl-.5)));
    float trench=exp(-44.*abs(r-.34+.082*(eddy-.5)));
    float heat=max(.08,.81+1.01*(braid-.5)+1.08*(flux-.5)+.78*(curl-.5)+.68*knots);
    float limb=.122+.965*sq(cosine);
    float radiant=heat*limb;
    vec3 fire=vec3(1.37,.074,.004)*limb+vec3(3.18,.392,.024)*radiant+
        vec3(1.7,1.83,.56)*sq(radiant)+vec3(2.4,2.3,1.15)*sq(sq(radiant));
    return (fire+vec3(5.3,1.3,.24)*strand)*(.108+.892*umbra)*(1.-.61*trench);
}

// Intersect the magnetic sheets explicitly. A sparse ray march misses
// the finest arcs, particularly when viewed against the dark sky. Each
// intersection still respects the depth of the photosphere and the array.
float prominence(vec3 eye,vec3 ray,float end,vec3 pole,vec3 axis,float span,float clock,float pixel) {
    vec3 normal=cross(pole,axis);
    float incidence=dot(normal,ray);
    if(abs(incidence)<.08)return 0.;
    float t=-dot(normal,eye)/incidence;
    if(t<0.||t>end)return 0.;
    vec3 p=eye+ray*t;
    float high=dot(p,pole);
    float u=dot(axis,p);
    float altitude=high-.953;
    float lateral=u+.41*altitude*sin(clock*1.1+pole.y*12.7);
    float r=length(vec2(altitude,lateral*.98));
    if(high<.85||r>span*1.6||r<span*.26)return 0.;
    float phase=lateral/span;
    vec3 uvw=vec3(phase-clock*.9,r*16.,clock);
    float curl=fieldFractal(uvw*1.65)-.5;
    float wind=fieldFractal(uvw*vec3(3.,4.1,2.)+2.3*curl)-.5;
    float stream=r/span+.067*sin(phase*4.+clock*2.6)+.23*curl+.056*wind+.111*phase;
    float outer=stream-1.;
    float inner=stream-.714+.25*sin(phase*3.7-clock*1.6);
    float drift=fieldFractal(vec3(phase*9.-clock*10.,stream*63.,clock*3.));
    float width=.009+.67*pixel/span;
    float knot=pow5(drift)*7.+.12;
    float line=exp(-abs(outer)/width)+.74*exp(-abs(inner)/width)+
        .36*exp(-abs(stream-1.11+.08*wind)/width);
    float dust=exp(-13.7*abs(outer))+.46*exp(-12.*abs(inner));
    float mask=smoothstep(.85,.94,high)*smoothstep(.08,.33,abs(incidence));
    mask*=smoothstep(.26,.55,r/span)*(1.-smoothstep(1.15,1.6,r/span));
    return mask*(line*knot*.024/width+dust*(.007+.92*sq(drift)));
}

vec3 magnetosphere(vec3 eye,vec3 ray,float end,float b,float clock,float pixel) {
    float arcs=.87*prominence(eye,ray,end,vec3(.6,.8,0.),vec3(-.8,.6,0.),.146,clock,pixel);
    arcs+=.53*prominence(eye,ray,end,vec3(.36,.933,0.),vec3(-.933,.36,0.),.132,-clock,pixel);
    float rise=.244+.017*smoothstep(.22,5.63,uPlasma.w);
    arcs+=prominence(eye,ray,end,vec3(-.96,.28,0.),vec3(.28,.96,0.),rise,-clock,pixel);
    arcs+=.42*prominence(eye,ray,end,vec3(-.996,.086,0.),vec3(.084,.972,.219),.192,clock,pixel);
    arcs+=prominence(eye,ray,end,vec3(.48,-.8,.36),vec3(.8,.6,0.),.159,clock,pixel);
    return vec3(1.8,.251,.029)*uPlasma.w*arcs*smoothstep(.74,.87,b);
}

vec3 coronaStream(vec3 n,float edge,float clock,float pixel) {
    vec3 latitude=n+edge*cross(n,vec3(.12,.08,.08))*fieldFractal(n*6.7+clock*.34);
    float fan=fieldFractal(latitude*7.+clock*.34);
    float first=fieldFractal(latitude*31.+fan*.72-clock*.3);
    float second=fieldNoise(latitude*143.+4.*first+edge*1.6-clock);
    float spire=fieldNoise(latitude*402.+2.*second+edge*16.-clock*3.);
    float filaments=mix(second,spire,.66*(1.-smoothstep(.001,.009,pixel)));
    float streamer=sq(.23+first)*(.16+2.6*sq(fan))*(.13+1.7*filaments);
    float halo=.089*exp(-edge*2.48)+.22*exp(-edge*3.31)*streamer;
    float jet=.35*exp(-edge*12.)*sq(streamer)+.88*exp(-edge*54.)*sq(filaments+.2);
    return vec3(1.,.208,.037)*halo+vec3(1.49,.167,.019)*jet;
}
bool stellarSky(vec3 eye,vec3 ray,float opaque,bool sky,out vec3 color) {
    vec3 origin=(eye-uStar.xyz)/uStar.w;
    float t=-dot(origin,ray);
    float end=opaque/uStar.w;
    vec3 closest=origin+t*ray;
    float b=length(closest);
    float width=length(fwidth(ray))*.65;
    float clock=(uStellarCycle.x<0.?uEye.w:uStellarCycle.x)*.08;
    color=vec3(0.);
    if(t<0.||end<t-2.5) {
        if(sky)color=deepSpace(ray,width);
        return sky;
    }
    float mu=sqrt(max(0.,1.-b*b));
    float cs=cos(uStellarCycle.z),sn=sin(uStellarCycle.z);
    mat2 rotation=mat2(cs,sn,-sn,cs);
    ray.xz=rotation*ray.xz;
    closest.xz=rotation*closest.xz;
    origin.xz=rotation*origin.xz;
    bool disk=b<=1. && end>t-mu;
    if(disk) {
        end=t-mu;
        vec3 n=unit(closest-mu*ray);
        color=photosphere(n,mu,clock,width*max(1.,t))*uPlasma.x;
    } else if(sky) {
        vec3 fixedRay=ray;
        fixedRay.xz=transpose(rotation)*ray.xz;
        color=deepSpace(fixedRay,width);
    }
    float edge=max(0.,b-1.);
    if(edge<4.2) {
        vec3 n=unit(closest);
        float pixel=width*max(1.,t);
        vec3 corona=coronaStream(n,edge,clock,pixel)*smoothstep(t-1.42,t-.18,end)*smoothstep(.89,1.,b);
        if(b>.74 && b<1.46)corona+=magnetosphere(origin,ray,end,b,clock,pixel);
        color+=uPlasma.y*uPlasma.x*corona;
    }
    return sky||disk;
}
