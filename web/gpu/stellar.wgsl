// The volume is evaluated in units of photosphere radius. A finite end
// distance lets the opaque frame occlude rays through the outer atmosphere.
const spinBasis = mat3x3f(vec3f(0,0.8,0.6),vec3f(-0.8,0.36,-0.48),vec3f(-0.6,-0.48,0.64));

fn starEntry(eye: vec3f, ray: vec3f) -> f32 {
    let toward=g.star.xyz-eye;
    let axis=dot(toward,ray);
    let offset=toward-ray*axis;
    let d=square(g.star.w)-dot(offset,offset);
    return select(-1.0,axis-sqrt(max(0.0,d)),d>=0.0);
}
fn stellarFill(n:vec3f) -> vec3f {
    let hemi=mix(vec3f(0.143,0.121,0.112),vec3f(0.233,0.362,0.617),0.5+0.5*n.y);
    return hemi+vec3f(0.25,0.55,1)*square(saturate(dot(n,vec3f(-0.801,0.281,0.526))));
}
fn stellarSpecular(p:vec3f, ray:vec3f, rough:f32, vis:f32) -> vec3f {
    let d=g.star.xyz-p;
    let radius=clamp(g.star.w*inverseSqrt(max(dot(d,d),1.e-6)),0.0001,1.0);
    let separation=length(ray-safeUnit(d));
    let spread=0.004+1.6*rough*rough;
    let disk=1.0-smoothstep(radius-spread,radius+spread,separation);
    let power=9.0*disk*square(radius/(radius+spread*0.55))
        +0.34*exp(-abs(separation-radius)/(spread+0.072));
    let hot=vec3f(1,0.47,0.15)*power*g.plasma.x*vis;
    let band=abs(dot(ray,vec3f(0.345,0.901,-0.264))+0.22);
    let bank=exp(-band/(0.025+rough*0.25))/(1.0+5.0*rough);
    let light=square(saturate(dot(ray,vec3f(-0.62,0.52,0.587))));
    let cool=stellarFill(ray)*(0.51+0.57*rough)+vec3f(0.67,1.05,1.73)*bank+
        vec3f(0.63,0.98,1.37)*light*light;
// @if surfaces
    return hot+cool*skyLight();
// @else
    return hot+cool*g.sunlight.w;
// @end
}

// A projected disk integrates a non-zero cosine across the terminator.
// Avoid double-counting its specular lobe in the directional key.
fn collectorLighting(m: Surface, p:vec3f, rough:f32, ao:f32, envelope:vec3f, shadow:f32) -> vec3f {
    let d=g.star.xyz-p;
    let light=safeUnit(d);
    let radius=min(1.0,g.star.w*inverseSqrt(max(dot(d,d),1.e-6)));
    let nl=dot(m.normal,light);
    let cosine=select(max(0.0,nl),square(max(0.0,nl+radius))/max(0.0001,4.0*radius),abs(nl)<=radius);
    let vis=mix(1.0,shadow,smoothstep(0.90,0.99,dot(light,g.sun.xyz)));
    let power=vec3f(1,0.51,0.19)*g.plasma.x*(3.92*min(3.0,square(3.0*radius)));
    let limb=0.15+0.85*saturate(-nl+0.18);
    var cool=m;
    cool.alpha2=max(m.alpha2,0.0049);
    cool.foliage=false;
    let rim=directLight(cool,safeUnit(vec3f(-0.62,0.52,0.587)))*vec3f(0.61,1.12,2.1)*limb*g.plasma.z;
    let ray=reflect(-m.view,m.normal);
    var reflected=stellarSpecular(p,ray,rough,vis);
// @if probes
    if g.probe.w>0.0 && rough<0.54 {reflected=localReflection(reflected,p,ray,rough);}
// @end
// @if reflection_maps
    reflected=captureReflection(reflected,p,ray,rough);
// @end
    let ambient=m.diffuse*stellarFill(m.normal)*ao
// @if surfaces
        *skyLight();
// @else
        *g.sunlight.w;
// @end
    return envelope+power*m.diffuse*(cosine*vis/PI)+rim+ambient+
        m.energy.spec*reflected*glossyOcclusion(ao,m.nv,rough);
}

fn fieldHash(inputValue: vec4f) -> vec4f {
    let f=fract(inputValue*0.1031);
    let p=f*(f+33.33);
    return fract((p+p)*p);
}
fn fieldNoise(p: vec3f) -> f32 {
    let f=fract(p);
    let u=f*f*(3.0-2.0*f);
    let index=dot(floor(p),vec3f(1,157,79))+vec4f(0,1,157,158);
    let h=mix(fieldHash(index),fieldHash(index+79.0),u.z);
    let k=mix(h.xz,h.yw,u.x);
    return mix(k.x,k.y,u.y);
}
fn fieldFractal(p: vec3f) -> f32 {
    let a=spinBasis*p*2.08;
    let b=spinBasis*a*2.17;
    let c=spinBasis*b*2.01;
    return (fieldNoise(p)+0.52*fieldNoise(a)+0.281*fieldNoise(b)+0.151*fieldNoise(c))*0.51;
}
fn pinStars(point:vec2f, scale:f32, width:f32, chance:f32) -> vec3f {
    let tile=point*scale;
    let key=floor(tile);
    if hash2D(key+12.0)>=chance {return vec3f(0);}
    let offset=fract(tile)-0.5-(vec2f(hash2D(key+168.0),hash2D(key-71.0))-0.5)*0.64;
    let power=hash2D(key-527.0);
    let variance=0.00021+0.00045*power+0.093*square(scale*width);
    let falloff=exp(-dot(offset,offset)/variance);
    let brightness=(0.18+3.1*fifthPower(power))*min(1.2,0.0055/variance);
    return mix(vec3f(0.478,0.695,1),vec3f(1,0.817,0.563),hash2D(key+28.0))*brightness*falloff;
}

fn deepSpace(ray: vec3f, width:f32) -> vec3f {
    let sphere=packNormal(spinBasis*ray)-0.5;
    let w=max(0.00001,width*0.38);
    let stars=pinStars(sphere,68, w,0.091)+pinStars(sphere,176,w,0.156)*0.57+
        pinStars(sphere,394,w,0.162)*0.116;
    let through=dot(ray,vec3f(0.422,0.842,-0.334));
    let v=vec3f(dot(ray,vec3f(0.893,-0.449,0.04)),through,ray.z);
    let twist=vec3f(fieldFractal(v*3.1+3.0),fieldFractal(v*6.8+9.0),fieldNoise(v*7.0))-0.5;
    let dust=fieldFractal(10.0*v+7.13+0.84*twist);
    let clouds=fieldFractal(29.0*v+1.18*dust+1.92*twist);
    let filaments=fieldFractal(114.0*v+twist*5.0+clouds*3.0);
    let axis=through+0.026+0.25*twist.y+0.175*(dust-0.5);
    let band=exp(-5.4*abs(axis));
    let core=exp(-22.0*abs(axis+0.14*(clouds-0.5)));
    let cloud=smoothstep(0.29,0.773,0.45*clouds+0.48*dust+0.24*filaments-0.025);
    let shade=1.0-0.94*smoothstep(0.484,0.708,0.77*clouds+0.23*filaments);
    var gas=mix(vec3f(0.012,0.040,0.092),vec3f(0.114,0.071,0.044),smoothstep(0.31,0.67,dust+twist.x));
    gas+=vec3f(0.052,0.13,0.27)*fifthPower(filaments)*5.0;
    gas*=band*(0.12+1.38*cloud)*(0.40+1.45*core)*shade;
    let glitter=fifthPower(fieldNoise(v*489.0)*filaments)*0.63;
    return (vec3f(0.0006,0.0012,0.003)+(gas+band*core*glitter)*g.stellarCycle.w+
        stars*(0.52+1.48*band))*g.plasma.z;
}
fn photosphere(n:vec3f, cosine:f32, clock:f32, footprint:f32) -> vec3f {
    let advect=vec3f(0.24,0.57,-0.19)*clock;
    let flow=vec3f(fieldFractal(n*3.1+advect), fieldFractal(n*4.4-advect+3.0),
        fieldFractal(n*4.7+advect.yzx+51.0))-0.5;
    let p=n+0.142*flow;
    let column=fieldFractal(8.7*p-advect*0.62);
    let vortex=fieldFractal(21.0*p+flow*1.6+advect);
    let ropes=1.0-abs(2.0*fieldFractal(49.0*p+flow*4.0+column*1.87-advect)-1.0);
    let heat=fieldFractal(89.0*n+flow*2.6+column*4.4+vortex);
    let grain=mix(fieldNoise(452.0*n+5.0*p+heat*3.5+advect),0.5,smoothstep(0.0012,0.008,footprint));
    let granules=1.87*heat+0.91*grain+1.65*vortex+3.46*column-3.85;
    let lines=fifthPower(ropes)*smoothstep(0.45,0.7,heat)*0.37;
    let spots=smoothstep(0.18,0.371,column+0.31*(heat-0.45)+0.13*(grain-0.5));
    let temperature=clamp(granules*0.61+lines+0.45,0.0,1.4);
    let fire=mix(vec3f(0.54,0.032,0.003),vec3f(1.89,0.291,0.033),temperature)+
        vec3f(2.22,1.22,0.302)*square(temperature);
    return (fire*(0.17+0.83*spots)+vec3f(2.56,0.413,0.023)*lines)*(0.39+0.94*sqrt(max(cosine,0.0)));
}

fn prominence(p:vec3f,pole:vec3f,axis:vec3f,span:f32,clock:f32) -> f32 {
    let a=dot(p,pole);
    let center=p-pole*0.984;
    let u=dot(axis,center);
    let z=dot(center,cross(pole,axis));
    let d=length(vec2f(a-0.984,u*0.71));
    if abs(d-span)>0.087 || abs(z)>0.17 || a<0.87 {return 0.0;}
    let warp=p*28.0+vec3f(clock,0,-clock)*1.8;
    let curl=fieldNoise(warp)-0.5;
    let wire=abs(d-span+0.061*curl+0.028*sin(u*13.0+clock*2.6));
    let arc=exp(-60.0*wire-26.0*abs(z+0.15*curl));
    let strands=fieldNoise(p*88.0+3.0*curl+clock*5.0);
    return arc*(0.51+2.5*strands*strands);
}
fn magnetosphere(eye:vec3f,ray:vec3f,along:f32,b:f32,end:f32,clock:f32,phase:f32) -> vec3f {
    let path=sqrt(max(0.0,1.69-b*b));
    let start=max(0.0,along-path);
    let extent=min(end,along+path)-start;
    if extent<=0.0 || b>1.3 {return vec3f(0);}
    let dx=extent/12.0;
    var weight=0.0;
    var arcs=0.0;
    for(var i=0u;i<12u;i++){
        let p=eye+ray*(start+(f32(i)+phase)*dx);
        let h=length(p)-1.0;
        let n=safeUnit(p);
        let field=fieldNoise(n*13.0+clock);
        let line=fieldNoise(n*80.0+vec3f(1,-2,0.5)*field*8.0+h*22.0-clock*4.0);
        let filaments=square(field+0.45*line)*0.27+square(field*line)*3.3;
        weight+=filaments*(exp(-75.0*abs(h))+0.12*exp(-h*17.0));
        arcs+=prominence(p,vec3f(0.8,0.6,0),vec3f(-0.6,0.8,0),0.175,clock);
        arcs+=prominence(p,vec3f(-0.96,0.28,0),vec3f(0.28,0.96,0),0.226,-clock);
        arcs+=prominence(p,vec3f(0.48,-0.8,0.36),vec3f(0.8,0.6,0),0.138,clock);
    }
    return dx*(weight*vec3f(4,0.70,0.097)+arcs*vec3f(10,1.92,0.166)*g.plasma.w);
}

struct AtmosphereSample {
    light: vec3f,
    covered: bool,
}
fn stellarSky(pixel:vec2f,eye:vec3f,direction:vec3f,opaque:f32,sky:bool,width:f32) -> AtmosphereSample {
    var origin=(eye-g.star.xyz)/g.star.w;
    let t=-dot(origin,direction);
    var end=opaque/g.star.w;
    var closest=origin+t*direction;
    let b=length(closest);
    let clock=select(g.stellarCycle.x,g.eye.w,g.stellarCycle.x<0.0)*0.08;
    var color=vec3f(0);
    if t<0.0 || end<t-2.5 {
        if sky {color=deepSpace(direction,width);}
        return AtmosphereSample(color,sky);
    }
    let mu=sqrt(max(0.0,1.0-b*b));
    let cs=cos(g.stellarCycle.z);
    let sn=sin(g.stellarCycle.z);
    let turn=mat2x2f(vec2f(cs,sn),vec2f(-sn,cs));
    let ray=vec3f(turn*direction.xz,direction.y).xzy;
    closest=vec3f(turn*closest.xz,closest.y).xzy;
    origin=vec3f(turn*origin.xz,origin.y).xzy;
    let disk=b<=1.0 && end>t-mu;
    if disk {
        end=t-mu;
        let n=safeUnit(closest-mu*ray);
        color=photosphere(n,mu,clock,width*max(1.0,t))*g.plasma.x;
    }else if sky {color=deepSpace(direction,width);}
    let edge=max(0.0,b-1.0);
    if edge<4.2 {
        let n=safeUnit(closest);
        let fan=0.35+0.95*fieldFractal(n*14.0+clock*0.34);
        let glow=exp(-0.05-edge*1.9)*0.181+exp(-0.78-edge*7.1)*fan;
        var corona=vec3f(0.89,0.185,0.029)*glow*smoothstep(t-1.42,t-0.18,end);
        if b>0.74 && b<1.3 {
            corona+=magnetosphere(origin,ray,t,b,end,clock,hash2D(pixel+g.options.w));
        }
        color+=g.plasma.y*g.plasma.x*corona;
    }
    return AtmosphereSample(color,sky||disk);
}
