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
vec3 pinStars(vec3 direction,vec2 point,float scale,float width,float chance) {
    vec2 tile=point*scale;
    vec2 key=floor(tile);
    float h=hash(key+12.);
    if(h>=chance)return vec3(0.);
    vec2 off=(fract(tile)-.5)-(vec2(hash(key+168.),hash(key-71.))-.5)*.64;
    float size=scale*width;
    float power=hash(key-527.);
    // Convolve with a Gaussian pixel filter. Expand unresolved cores
    // while keeping the energy in each star proportional to its area.
    // Compute the core in angular space. Octahedral atlas distortion
    // otherwise turns point sources into tilted ovals at the frame edges.
    vec3 delta=(direction-unpackNormal(point+.5-off/scale))*(.29*scale);
    float variance=.000083+.00015*power+.52*sq(size);
    float distance2=dot(delta,delta)/variance;
    float falloff=exp(-distance2)+.028*exp(-.155*distance2);
    float brightness=(.18+3.1*pow5(power))*min(1.2,.0031/variance);
    vec3 temperature=mix(vec3(.478,.695,1.),vec3(1.,.817,.563),hash(key+28.));
    return temperature*brightness*falloff;
}
vec3 deepSpace(vec3 ray,float width) {
    vec3 direction=axisTurn*ray;
    vec2 sphere=packNormal(direction)-.5;
    float w=max(.00001,width*.29);
    vec3 stars=pinStars(direction,sphere,68.,w,.091)+pinStars(direction,sphere,176.,w,.156)*.57;
    stars+=pinStars(direction,sphere,394.,w,.162)*.116;
    // Keep the disk of distant stars in the celestial frame. A nearer
    // sheet of cold foreground dust splits the light into two ridges.
    float through=dot(ray,vec3(.237,.851,-.469));
    vec3 v=vec3(dot(ray,vec3(.966,-.261,.019)),through,ray.z);
    float warp=fieldFractal(4.4*v+3.);
    float dust=fieldFractal(12.*v+7.13+warp);
    float clouds=fieldFractal(vec3(20.,46.,26.)*v+1.62*dust+warp);
    // Attenuate the highest frequencies as the veil becomes subpixel.
    float fibers=fieldFractal(vec3(93.,136.,89.)*v+3.3*dust+clouds*1.41);
    float veil=mix(fibers,.5,smoothstep(.0012,.004,width));
    float axis=through+.034+.21*(warp-.5)+.095*(dust-.5);
    float band=exp(-7.2*abs(axis));
    float layer=axis+.073*(clouds-.5)+.019*(veil-.5);
    float ridge=exp(-14.*abs(layer));
    // Stretch a turbulent sheet along the galactic plane. The cold
    // shadow cuts a dark lane through the glowing gas.
    vec3 sheet=vec3(v.x*12.,through*41.,v.z*18.)+vec3(3.2*clouds,4.*dust,1.3*warp);
    float fog=fieldFractal(sheet);
    float density=.43*clouds+.35*fog+.22*veil;
    float filigree=fieldNoise(322.*v+7.*fog+3.*clouds);
    float path=layer-.016+.111*(dust-.48)+.085*(density-.44);
    float rift=exp(-sq(path*23.))*(.76+.24*smoothstep(.32,.68,density));
    float extinct=(1.-.94*smoothstep(.468,.648,density))*(1.-rift);
    float hotEdge=exp(-abs(path-.038)*69.);
    float coldEdge=exp(-abs(path+.05+.031*(clouds-.5))*61.);
    float knots=smoothstep(.42,.75,veil)*smoothstep(.26,.64,fog);
    float lace=mix(filigree,.5,smoothstep(.0008,.0027,width));
    float glow=band*(.13+2.01*ridge)*(.25+1.6*sq(veil))*(.28+1.51*fog);
    vec3 hue=mix(vec3(.022,.099,.149),vec3(.184,.081,.035),smoothstep(.31,.67,dust-.92*layer+.41*(warp-.5)));
    vec3 cloud=hue*glow*extinct;
    vec3 rim=vec3(.353,.159,.079)*band*hotEdge*(.31+lace)*(.19+.84*knots);
    vec3 jets=vec3(.015,.064,.106)*band*sq(lace+.42)*(knots+.48*coldEdge);
    // Concentrate the faintest stars in the lit pockets behind the dust.
    float clusterDensity=band*extinct*(.31+1.54*ridge+5.9*knots);
    vec3 clusters=pinStars(direction,sphere,530.,w,.59)*clusterDensity;
    return (vec3(.00016,.00031,.0008)+(cloud+rim+jets)*uStellarCycle.w+
            clusters+stars*(.61+2.74*band*extinct))*uPlasma.z;
}

// A 3D cellular field has no longitude seam. Neighbouring upwellings
// meet at cooler, narrow boundaries. Widen these with projected area
// and replace the network by its average on distant or grazing rays.
float granulation(vec3 local,float pixel) {
    float fade=1.-smoothstep(.085,.46,pixel);
    if(fade<=0.)return 0.;
    vec3 cell=floor(local),f=fract(local);
    float first=9.,second=9.;
    for(int z=-1;z<=1;z++)for(int y=-1;y<=1;y++)for(int x=-1;x<=1;x++){
        vec3 delta=vec3(float(x),float(y),float(z));
        float seed=dot(cell+delta,vec3(1.,157.,79.));
        vec3 centre=.18+.64*fieldHash(vec4(seed)+vec4(0.,36.,113.,3.)).xyz;
        vec3 d=delta+centre-f;
        float d2=dot(d,d);
        second=min(second,max(d2,first));
        first=min(first,d2);
    }
    float walls=exp(-(sqrt(second)-sqrt(first))/(.070+pixel));
    return fade*((.37-first)*.94+(.26-walls)*(.09/(.07+pixel)));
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
    // Foreshortening at the limb pushes the narrowest filaments below
    // a pixel. Integrate their contrast out before heating the surface.
    float cells=1.-smoothstep(.0018,.0085,pixel);
    float fibrils=1.-smoothstep(.004,.021,pixel);
    float grain=fieldFractal(103.*n+flow*3.2+drift+curl*2.);
    float frost=fieldNoise(340.*n+grain*2.7+drift);
    float knots=(grain-.5)*cells+.5*(frost-.5)*(1.-smoothstep(.0009,.0038,pixel));
    float billow=(curl-.5)*(.36+.64*fibrils);
    float r=flux+.21*(eddy-.5)+.12*billow;
    float umbra=smoothstep(.17,.421,r+.12*knots);
    // Hot magnetic banks flank cool lanes. Keep both bands finite at
    // long range so the surface does not break up into specks.
    float bank=.019+min(.072,pixel*2.);
    float strand=exp(-abs(r-.411+.21*billow)/bank)*(.019/bank);
    float trench=exp(-abs(r-.34+.082*(eddy-.5))/bank)*(.019/bank);
    float lane=exp(-abs(braid+.13*(eddy-.5)+.18*billow-.47)/bank)*(.019/bank);
    // Granules break up the surface between dark magnetic lanes. Distort
    // both layers with the same flow, then remove subpixel contrast.
    vec3 cellsAt=twisted*68.+1.26*curl+flow*3.1-drift*2.;
    float granules=fieldNoise(cellsAt+vec3(eddy,grain,braid));
    float convect=(smoothstep(.21,.72,granules)-.55)*fibrils;
    float fold=abs(eddy-.45+.19*billow+.071*convect);
    float filament=exp(-fold/bank)*(.019/bank);
    float convection=granulation(246.*n+9.4*flow+vec3(eddy,grain,curl)*1.59+drift,pixel*246.);
    float heat=max(.08,.69+.27*convection+1.31*(braid-.5)+1.35*(flux-.5)+1.15*billow+
        .76*knots+.48*convect);
    float limb=.16+.96*sq(cosine);
    float radiant=heat*limb;
    float core=sq(radiant);
    vec3 fire=vec3(1.32,.046,.001)*limb+vec3(2.96,.28,.009)*radiant+
        vec3(1.45,1.67,.42)*core+vec3(2.54,2.38,1.03)*sq(core)/(1.+.39*core);
    vec3 bankLight=vec3(7.6,2.4,.51)*strand+vec3(3.83,1.34,.23)*filament*(.4+heat);
    return (fire+bankLight)*(.075+.925*umbra)*(1.-.81*trench)*(1.-.76*lane);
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
    // As the magnetic sheet turns edge-on, a single pixel covers a
    // wider interval of the stream. Blend unresolved knots into a veil.
    float stepSize=pixel/(span*max(.31,abs(incidence)));
    float resolved=1.-smoothstep(.006,.041,stepSize);
    float drift=fieldFractal(vec3(phase*9.-clock*10.,stream*54.,clock*3.));
    float width=.008+.82*stepSize;
    float knot=mix(.51,pow5(drift)*6.5+.13,resolved);
    float twist=.056*sin(phase*8.+clock*2.9)+.039*wind;
    float line=exp(-abs(outer)/width)+.68*exp(-abs(inner)/width)+
        .52*exp(-abs(outer-.093+twist)/width)+.31*exp(-abs(outer+.115-twist)/width);
    float strands=stream-.876+.129*sin(phase*6.4-clock*1.7)+.095*wind;
    line+=.57*exp(-abs(strands)/width)+.36*exp(-abs(strands-.049+twist)/width);
    float dust=exp(-12.2*abs(outer))+.44*exp(-12.*abs(inner));
    float mask=smoothstep(.85,.94,high)*smoothstep(.08,.33,abs(incidence));
    mask*=smoothstep(.26,.55,r/span)*(1.-smoothstep(1.15,1.6,r/span));
    return mask*(line*knot*.024/width+dust*(.012+.87*mix(.27,sq(drift),resolved)));
}

vec3 magnetosphere(vec3 eye,vec3 ray,float end,float b,float clock,float pixel) {
    float arcs=.87*prominence(eye,ray,end,vec3(.6,.8,0.),vec3(-.8,.6,0.),.146,clock,pixel);
    arcs+=.53*prominence(eye,ray,end,vec3(.36,.933,0.),vec3(-.933,.36,0.),.132,-clock,pixel);
    arcs+=.52*prominence(eye,ray,end,vec3(-.84,.5426,0.),vec3(.5426,.84,0.),.13,clock,pixel);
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
    float wisps=mix(.5,second,1.-smoothstep(.0025,.013,pixel));
    float filaments=mix(wisps,spire,.64*(1.-smoothstep(.0008,.004,pixel)));
    float streamer=sq(.23+first)*(.16+2.6*sq(fan))*(.13+1.7*filaments);
    float halo=.064*exp(-edge*2.48)+.22*exp(-edge*3.31)*streamer;
    // Separate a hot basal sheet from the cooler, expanding solar wind.
    float basal=exp(-edge*52.)*sq(filaments+.2);
    float jet=.42*exp(-edge*10.6)*sq(streamer)+.74*basal;
    float fanLight=exp(-edge*4.8)*sq(first)*sq(filaments)*(.4+2.*fan);
    return vec3(1.,.181,.032)*halo+vec3(1.56,.155,.018)*jet+vec3(.69,.105,.017)*fanLight;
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
        // A narrow, hot chromosphere sits above the cooler photosphere.
        // Adjust its width and energy together at small screen sizes.
        float limbWidth=.0037+.72*pixel;
        float shell=exp(-abs(b-1.)/limbWidth)*(.0037/limbWidth)*smoothstep(t-1.,t-.15,end);
        color+=uPlasma.y*uPlasma.x*(corona+vec3(2.15,.496,.065)*shell);
    }
    return sky||disk;
}
