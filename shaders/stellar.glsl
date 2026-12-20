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
    // A tilted dust lane, in direction space so it stays at infinity.
    float through=dot(ray,vec3(.422,.842,-.334));
    vec3 v=vec3(dot(ray,vec3(.893,-.449,.04)),through,ray.z);
    vec3 twist=vec3(fieldFractal(v*3.1+3.),fieldFractal(v*6.8+9.),fieldNoise(v*7.))-.5;
    float dust=fieldFractal(10.*v+7.13+.84*twist);
    float clouds=fieldFractal(29.*v+1.18*dust+1.92*twist);
    float fibers=fieldFractal(114.*v+twist*5.+clouds*3.);
    float axis=through+.026+.25*twist.y+.175*(dust-.5);
    float band=exp(-5.4*abs(axis));
    float core=exp(-22.*abs(axis+.14*(clouds-.5)));
    float gasCloud=smoothstep(.29,.773,.45*clouds+.48*dust+.24*fibers-.025);
    float shade=1.-.94*smoothstep(.484,.708,.77*clouds+.23*fibers);
    vec3 gas=mix(vec3(.012,.040,.092),vec3(.114,.071,.044),smoothstep(.31,.67,dust+twist.x));
    gas+=vec3(.052,.13,.27)*pow5(fibers)*5.;
    gas*=band*(.12+1.38*gasCloud)*(.40+1.45*core)*shade;
    float starDust=pow5(fieldNoise(v*489.)*fibers)*.63;
    return (vec3(.0006,.0012,.003)+(gas+band*core*starDust)*uStellarCycle.w+
            stars*(.52+1.48*band))*uPlasma.z;
}
vec3 photosphere(vec3 n,float cosine,float clock,float footprint) {
    vec3 advect=vec3(.24,.57,-.19)*clock;
    vec3 flow=vec3(fieldFractal(n*3.1+advect),
                   fieldFractal(n*4.4-advect+3.),
                   fieldFractal(n*4.7+advect.yzx+51.))-.5;
    vec3 p=n+.142*flow;
    float column=fieldFractal(8.7*p-advect*.62);
    float vortex=fieldFractal(21.*p+flow*1.6+advect);
    float ropes=1.-abs(2.*fieldFractal(49.*p+flow*4.+column*1.87-advect)-1.);
    float heat=fieldFractal(89.*n+flow*2.6+column*4.4+vortex);
    float grain=fieldNoise(452.*n+5.*p+heat*3.5+advect);
    grain=mix(grain,.5,smoothstep(.0012,.008,footprint));
    float granules=(1.87*heat+.91*grain+1.65*vortex+3.46*column-3.85);
    float lines=pow5(ropes)*smoothstep(.45,.7,heat)*.37;
    float spots=smoothstep(.18,.371,column+.31*(heat-.45)+.13*(grain-.5));
    float strength=.39+.94*sqrt(max(cosine,0.));
    float temperature=clamp(granules*.61+lines+.45,0.,1.4);
    vec3 fire=mix(vec3(.54,.032,.003),vec3(1.89,.291,.033),temperature);
    fire+=vec3(2.22,1.22,.302)*sq(temperature);
    fire*=.17+.83*spots;
    fire+=vec3(2.56,.413,.023)*lines;
    return fire*strength;
}
// Footpoints share two radial arches at different scales. Streamers drift
// along the field and fall back onto the far side of the magnetic loop.
float prominence(vec3 p,vec3 pole,vec3 axis,float span,float clock) {
    float a=dot(p,pole);
    vec3 center=p-pole*.984;
    float u=dot(axis,center);
    float z=dot(center,cross(pole,axis));
    float d=length(vec2(a-.984,u*.71));
    float outer=abs(d-span);
    if(outer>.087||abs(z)>.17||a<.87)return 0.;
    vec3 warp=p*28.+vec3(clock,0.,-clock)*1.8;
    float curl=fieldNoise(warp)-.5;
    float wire=abs(d-span+.061*curl+.028*sin(u*13.+clock*2.6));
    float arc=exp(-60.*wire-26.*abs(z+.15*curl));
    float strands=fieldNoise(p*88.+3.*curl+clock*5.);
    return arc*(.51+2.5*strands*strands);
}
vec3 magnetosphere(vec3 eye,vec3 ray,float along,float b,float end,float clock) {
    float r2=b*b;
    float path=sqrt(max(0.,1.69-r2));
    float start=max(0.,along-path);
    float extent=min(end,along+path)-start;
    if(extent<=0.||b>1.3)return vec3(0.);
    float phase=hash(gl_FragCoord.xy+uOptions.w);
    float weight=0.;
    float arcs=0.;
    const int steps=12;
    float dx=extent/float(steps);
    for(int i=0;i<steps;i++){
        vec3 p=eye+ray*(start+(float(i)+phase)*dx);
        float h=length(p)-1.;
        vec3 n=unit(p);
        float field=fieldNoise(n*13.+clock);
        float line=fieldNoise(n*80.+vec3(1.,-2.,.5)*field*8.+h*22.-clock*4.);
        float filaments=sq(field+.45*line)*.27+sq(field*line)*3.3;
        weight+=filaments*(exp(-75.*abs(h))+.12*exp(-h*17.));
        arcs+=prominence(p,vec3(.8,.6,0.),vec3(-.6,.8,0.),.175,clock);
        arcs+=prominence(p,vec3(-.96,.28,0.),vec3(.28,.96,0.),.226,-clock);
        arcs+=prominence(p,vec3(.48,-.8,.36),vec3(.8,.6,0.),.138,clock);
    }
    return dx*(weight*vec3(4.,.70,.097)+arcs*vec3(10.,1.92,.166)*uPlasma.w);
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
        float rayFan=.35+.95*fieldFractal(n*14.+clock*.34);
        float glow=exp(-.05-edge*1.9)*.181+exp(-.78-edge*7.1)*rayFan;
        float gate=smoothstep(t-1.42,t-.18,end);
        vec3 corona=vec3(.89,.185,.029)*glow*gate;
        if(b>.74 && b<1.3)corona+=magnetosphere(origin,ray,t,b,end,clock);
        color+=uPlasma.y*uPlasma.x*corona;
    }
    return sky||disk;
}
