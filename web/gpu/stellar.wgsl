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
    let hemi=mix(vec3f(0.098,0.091,0.087),vec3f(0.212,0.317,0.412),0.5+0.5*n.y);
    return hemi+vec3f(0.23,0.369,0.461)*square(saturate(dot(n,vec3f(-0.801,0.281,0.526))));
}
fn stellarSpecular(p:vec3f, ray:vec3f, rough:f32, vis:f32) -> vec3f {
    let d=g.star.xyz-p;
    let radius=clamp(g.star.w*inverseSqrt(max(dot(d,d),1.e-6)),0.0001,1.0);
    let separation=length(ray-safeUnit(d));
    let spread=0.004+1.6*rough*rough;
    let disk=1.0-smoothstep(radius-spread,radius+spread,separation);
    let power=20.0*disk*square(radius/(radius+spread*0.55))
        +0.68*exp(-abs(separation-radius)/(spread+0.072));
    let hot=vec3f(1,0.605,0.296)*power*g.plasma.x*vis;
    let band=abs(dot(ray,vec3f(0.345,0.901,-0.264))+0.22);
    let bank=exp(-band/(0.025+rough*0.25))/(1.0+5.0*rough);
    let light=square(saturate(dot(ray,vec3f(-0.62,0.52,0.587))));
    let cool=stellarFill(ray)*(0.51+0.57*rough)+vec3f(1,1.38,1.77)*bank+
        vec3f(0.85,1.14,1.52)*light*light;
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
    let power=vec3f(1,0.59,0.31)*g.plasma.x*(5.2*min(3.0,square(3.0*radius)));
    let limb=0.15+0.85*saturate(-nl+0.18);
    var cool=m;
    cool.alpha2=max(m.alpha2,0.0049);
    cool.foliage=false;
    let rim=directLight(cool,safeUnit(vec3f(-0.62,0.52,0.587)))*vec3f(0.57,0.861,1.21)*limb*g.plasma.z;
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
    // Radiator fins and metal edges catch the extended source even at
    // grazing incidence. The unlit face stays dark behind the rim.
    let grazing=pow(1.0-m.nv,5.0)*smoothstep(-0.15,0.32,nl)*vis*(1.0-0.94*max(0.0,nl));
    let edge=grazing*vec3f(1,0.48,0.17)*g.plasma.x*min(2.5,radius*6.0);
    return envelope+edge+power*m.diffuse*(cosine*vis/PI)+rim+ambient+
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
    // The galactic equator subtends a narrow strip at infinity. Dense
    // knotting in the lane cuts out distant stars as well as scattered light.
    let through=dot(ray,vec3f(0.237,0.851,-0.469));
    let v=vec3f(dot(ray,vec3f(0.966,-0.261,0.019)),through,ray.z);
    let warp=fieldFractal(4.4*v+3.0);
    let dust=fieldFractal(12.0*v+7.13+warp);
    let clouds=fieldFractal(37.0*v+2.18*dust+warp);
    let veil=fieldFractal(115.0*v+3.3*dust+clouds*2.0);
    let axis=through+0.034+0.21*(warp-0.5)+0.095*(dust-0.5);
    let band=exp(-4.3*abs(axis));
    let core=exp(-22.0*abs(axis+0.08*(clouds-0.5)));
    let extinct=1.0-0.94*smoothstep(0.454,0.65,0.6*clouds+0.4*veil);
    var gas=mix(vec3f(0.019,0.051,0.069),vec3f(0.096,0.062,0.041),smoothstep(0.24,0.79,0.69*dust+0.31*warp));
    let fog=fieldFractal(17.0*v+vec3f(3.2*clouds,0.5*veil,1.3*dust));
    gas*=band*(0.18+1.56*square(veil))*(0.48+2.32*core)*extinct*(0.32+1.31*fog);
    gas+=vec3f(0.016,0.043,0.061)*square(band)*smoothstep(0.43,0.75,veil)*smoothstep(0.25,0.68,clouds);
    let glitter=fifthPower(fieldNoise(v*540.0)*veil)*1.32;
    let clusters=pinStars(sphere,530.0,w,0.38)*0.49*band*extinct;
    return (vec3f(0.0003,0.00065,0.0016)+(gas+band*core*glitter)*g.stellarCycle.w+
            clusters+stars*(0.48+2.22*band*extinct))*g.plasma.z;
}

// A broad convective flow twists the surface into ribbons. Use the same
// magnetic potential for the dark channels, hot edges and penumbral strands.
// The fine structure fades towards the horizon and in distant wide shots.
fn photosphere(n:vec3f,cosine:f32,clock:f32,footprint:f32) -> vec3f {
    let drift=vec3f(0.24,0.57,-0.19)*clock;
    let pixel=footprint/max(0.24,cosine);
    let flow=vec3f(fieldFractal(n*2.7+drift),
                   fieldFractal(n*3.1-drift+3.0),
                   fieldFractal(n*3.7+drift.yzx+51.0))-0.5;
    let p=n+0.29*flow;
    let braid=fieldFractal(6.7*p-drift*0.62);
    let eddy=fieldFractal(14.0*p+flow*1.6+drift);
    let twisted=p+0.032*vec3f(eddy,braid,-eddy)+0.026*cross(n,flow);
    let flux=fieldFractal(3.95*twisted+0.52*eddy+drift*0.48);
    let curl=fieldFractal(31.0*twisted+flux*4.0+eddy*1.8-drift);
    let grain=fieldFractal(130.0*n+flow*3.2+drift+curl*2.7);
    let frost=fieldNoise(455.0*n+grain*3.5+drift);
    let knots=(grain-0.5)*(1.0-smoothstep(0.003,0.016,pixel))+
                0.55*(frost-0.5)*(1.0-smoothstep(0.0012,0.006,pixel));
    let r=flux+0.21*(eddy-0.5)+0.12*(curl-0.5);
    let umbra=smoothstep(0.161,0.4,r+0.14*knots);
    let strand=exp(-30.0*abs(r-0.411+0.21*(curl-0.5)));
    let trench=exp(-44.0*abs(r-0.34+0.082*(eddy-0.5)));
    let heat=max(0.08,0.81+1.01*(braid-0.5)+1.08*(flux-0.5)+0.78*(curl-0.5)+0.68*knots);
    let limb=0.122+0.965*square(cosine);
    let radiant=heat*limb;
    let fire=vec3f(1.37,0.074,0.004)*limb+vec3f(3.18,0.392,0.024)*radiant+
        vec3f(1.7,1.83,0.56)*square(radiant)+vec3f(2.4,2.3,1.15)*square(square(radiant));
    return (fire+vec3f(5.3,1.3,0.24)*strand)*(0.108+0.892*umbra)*(1.0-0.61*trench);
}

// Intersect the magnetic sheets explicitly. A sparse ray march misses
// the finest arcs, particularly when viewed against the dark sky. Each
// intersection still respects the depth of the photosphere and the array.
fn prominence(eye:vec3f,ray:vec3f,end:f32,pole:vec3f,axis:vec3f,span:f32,clock:f32,pixel:f32) -> f32 {
    let normal=cross(pole,axis);
    let incidence=dot(normal,ray);
    if abs(incidence)<0.08 {return 0.0;}
    let t=-dot(normal,eye)/incidence;
    if t<0.0||t>end {return 0.0;}
    let p=eye+ray*t;
    let high=dot(p,pole);
    let u=dot(axis,p);
    let altitude=high-0.953;
    let lateral=u+0.41*altitude*sin(clock*1.1+pole.y*12.7);
    let r=length(vec2f(altitude,lateral*0.98));
    if high<0.85||r>span*1.6||r<span*0.26 {return 0.0;}
    let phase=lateral/span;
    let uvw=vec3f(phase-clock*0.9,r*16.0,clock);
    let curl=fieldFractal(uvw*1.65)-0.5;
    let wind=fieldFractal(uvw*vec3f(3.0,4.1,2.0)+2.3*curl)-0.5;
    let stream=r/span+0.067*sin(phase*4.0+clock*2.6)+0.23*curl+0.056*wind+0.111*phase;
    let outer=stream-1.0;
    let inner=stream-0.714+0.25*sin(phase*3.7-clock*1.6);
    let drift=fieldFractal(vec3f(phase*9.0-clock*10.0,stream*63.0,clock*3.0));
    let width=0.009+0.67*pixel/span;
    let knot=fifthPower(drift)*7.0+0.12;
    let line=exp(-abs(outer)/width)+0.74*exp(-abs(inner)/width)+
        0.36*exp(-abs(stream-1.11+0.08*wind)/width);
    let dust=exp(-13.7*abs(outer))+0.46*exp(-12.0*abs(inner));
    var mask=smoothstep(0.85,0.94,high)*smoothstep(0.08,0.33,abs(incidence));
    mask*=smoothstep(0.26,0.55,r/span)*(1.0-smoothstep(1.15,1.6,r/span));
    return mask*(line*knot*0.024/width+dust*(0.007+0.92*square(drift)));
}

fn magnetosphere(eye:vec3f,ray:vec3f,end:f32,b:f32,clock:f32,pixel:f32) -> vec3f {
    var arcs=0.87*prominence(eye,ray,end,vec3f(0.6,0.8,0.0),vec3f(-0.8,0.6,0.0),0.146,clock,pixel);
    arcs+=0.53*prominence(eye,ray,end,vec3f(0.36,0.933,0.0),vec3f(-0.933,0.36,0.0),0.132,-clock,pixel);
    let rise=0.244+0.017*smoothstep(0.22,5.63,g.plasma.w);
    arcs+=prominence(eye,ray,end,vec3f(-0.96,0.28,0.0),vec3f(0.28,0.96,0.0),rise,-clock,pixel);
    arcs+=0.42*prominence(eye,ray,end,vec3f(-0.996,0.086,0.0),vec3f(0.084,0.972,0.219),0.192,clock,pixel);
    arcs+=prominence(eye,ray,end,vec3f(0.48,-0.8,0.36),vec3f(0.8,0.6,0.0),0.159,clock,pixel);
    return vec3f(1.8,0.251,0.029)*g.plasma.w*arcs*smoothstep(0.74,0.87,b);
}

fn coronaStream(n:vec3f,edge:f32,clock:f32,pixel:f32) -> vec3f {
    let latitude=n+edge*cross(n,vec3f(0.12,0.08,0.08))*fieldFractal(n*6.7+clock*0.34);
    let fan=fieldFractal(latitude*7.0+clock*0.34);
    let first=fieldFractal(latitude*31.0+fan*0.72-clock*0.3);
    let second=fieldNoise(latitude*143.0+4.0*first+edge*1.6-clock);
    let spire=fieldNoise(latitude*402.0+2.0*second+edge*16.0-clock*3.0);
    let filaments=mix(second,spire,0.66*(1.0-smoothstep(0.001,0.009,pixel)));
    let streamer=square(0.23+first)*(0.16+2.6*square(fan))*(0.13+1.7*filaments);
    let halo=0.089*exp(-edge*2.48)+0.22*exp(-edge*3.31)*streamer;
    let jet=0.35*exp(-edge*12.0)*square(streamer)+0.88*exp(-edge*54.0)*square(filaments+0.2);
    return vec3f(1.0,0.208,0.037)*halo+vec3f(1.49,0.167,0.019)*jet;
}

struct AtmosphereSample {
    light: vec3f,
    covered: bool,
}
fn stellarSky(_pixel:vec2f,eye:vec3f,direction:vec3f,opaque:f32,sky:bool,width:f32) -> AtmosphereSample {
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
        let span=width*max(1.0,t);
        var corona=coronaStream(n,edge,clock,span)*smoothstep(t-1.42,t-0.18,end)*smoothstep(0.89,1.0,b);
        if b>0.74 && b<1.46 {corona+=magnetosphere(origin,ray,end,b,clock,span);}
        color+=g.plasma.y*g.plasma.x*corona;
    }
    return AtmosphereSample(color,sky||disk);
}
