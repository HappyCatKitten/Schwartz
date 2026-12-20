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
    let hemi=mix(vec3f(0.035,0.030,0.029),vec3f(0.095,0.163,0.26),0.5+0.5*n.y);
    return hemi+vec3f(0.16,0.34,0.57)*square(saturate(dot(n,vec3f(-0.801,0.281,0.526))));
}
// A pair of distant service strips reflected in a metal surface. Broaden
// their solid angles with the specular cone, preserving integrated power.
// The gaps between luminaires disappear before the full strip does.
fn bankReflection(side:f32, along:f32, width:f32, blur:f32) -> f32 {
    let cone=width+blur;
    let gap=1.0-smoothstep(0.025,0.18,blur);
    let lamp=0.76+gap*0.24*cos(43.0*along);
    let beam=1.0/(1.0+square(side/cone));
    return lamp*beam*(width/cone);
}
fn stellarSpecular(p:vec3f, ray:vec3f, rough:f32, vis:f32) -> vec3f {
    let d=g.star.xyz-p;
    let radius=clamp(g.star.w*inverseSqrt(max(dot(d,d),1.e-6)),0.0001,1.0);
    let separation=length(ray-safeUnit(d));
    let spread=0.004+1.6*rough*rough;
    let disk=1.0-smoothstep(radius-spread,radius+spread,separation);
    let center=saturate(1.0-square(separation/(radius+spread)));
    let power=(13.0+16.0*center)*disk*square(radius/(radius+spread*0.55));
    let limb=1.72*exp(-abs(separation-radius)/(spread+0.082))*(radius/(radius+spread));
    let hot=(vec3f(1,0.63,0.32)*power+vec3f(1,0.26,0.056)*limb)*g.plasma.x*vis;
    let blur=0.022+0.66*rough*rough;
    let band=dot(ray,vec3f(0.345,0.901,-0.264))+0.22;
    let dock=dot(ray,vec3f(-0.712,0.321,0.624))-0.46;
    let bank=bankReflection(band,ray.x,0.041,blur)*(0.49+0.46*ray.z);
    let rail=bankReflection(dock,ray.y,0.029,blur)*(0.65-0.58*ray.x);
    let light=square(saturate(dot(ray,vec3f(-0.62,0.52,0.587))));
    let cool=stellarFill(ray)*(0.46+0.46*rough)+vec3f(1.15,2.85,4.81)*bank+
        vec3f(3.47,1.39,0.45)*rail+vec3f(0.56,1.37,2.05)*square(square(light));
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
    let power=vec3f(1,0.475,0.179)*g.plasma.x*(6.55*min(3.0,square(3.0*radius)));
    let limb=0.15+0.85*saturate(-nl+0.18);
    var cool=m;
    cool.alpha2=max(m.alpha2,0.0049);
    cool.foliage=false;
    let rim=directLight(cool,safeUnit(vec3f(-0.62,0.52,0.587)))*vec3f(0.38,0.82,1.39)*limb*g.plasma.z;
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
    let grazing=pow(1.0-m.nv,4.0)*smoothstep(-0.19,0.30,nl)*vis*(1.0-0.94*max(0.0,nl));
    let edge=grazing*vec3f(1,0.414,0.11)*g.plasma.x*min(3.4,radius*8.0);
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
fn pinStars(direction:vec3f,point:vec2f, scale:f32, width:f32, chance:f32) -> vec3f {
    let tile=point*scale;
    let key=floor(tile);
    if hash2D(key+12.0)>=chance {return vec3f(0);}
    let offset=fract(tile)-0.5-(vec2f(hash2D(key+168.0),hash2D(key-71.0))-0.5)*0.64;
    let power=hash2D(key-527.0);
    let size=scale*width;
    // Convolve with a Gaussian pixel filter. Expand unresolved cores
    // while keeping the energy in each star proportional to its area.
    // Use angular distance to remove octahedral atlas distortion.
    let delta=(direction-unpackNormal(point+0.5-offset/scale))*(0.29*scale);
    let variance=0.000083+0.00015*power+0.52*square(size);
    let distance2=dot(delta,delta)/variance;
    let falloff=exp(-distance2)+0.028*exp(-0.155*distance2);
    let brightness=(0.18+3.1*fifthPower(power))*min(1.2,0.0031/variance);
    return mix(vec3f(0.478,0.695,1),vec3f(1,0.817,0.563),hash2D(key+28.0))*brightness*falloff;
}

fn deepSpace(ray: vec3f, width:f32) -> vec3f {
    let direction=spinBasis*ray;
    let sphere=packNormal(direction)-0.5;
    let w=max(0.00001,width*0.29);
    let stars=pinStars(direction,sphere,68, w,0.091)+pinStars(direction,sphere,176,w,0.156)*0.57+
        pinStars(direction,sphere,394,w,0.162)*0.116;
    // Keep the disk of distant stars in the celestial frame. A nearer
    // sheet of cold foreground dust splits the light into two ridges.
    let through=dot(ray,vec3f(0.237,0.851,-0.469));
    let v=vec3f(dot(ray,vec3f(0.966,-0.261,0.019)),through,ray.z);
    let warp=fieldFractal(4.4*v+3.0);
    let dust=fieldFractal(12.0*v+7.13+warp);
    let clouds=fieldFractal(vec3f(20.0,46.0,26.0)*v+1.62*dust+warp);
    // Attenuate the highest frequencies as the veil becomes subpixel.
    let fibers=fieldFractal(vec3f(93.0,136.0,89.0)*v+3.3*dust+clouds*1.41);
    let veil=mix(fibers,0.5,smoothstep(0.0012,0.004,width));
    let axis=through+0.034+0.21*(warp-0.5)+0.095*(dust-0.5);
    let band=exp(-7.2*abs(axis));
    let layer=axis+0.073*(clouds-0.5)+0.019*(veil-0.5);
    let ridge=exp(-14.0*abs(layer));
    // Stretch a turbulent sheet along the galactic plane. The cold
    // shadow cuts a dark lane through the glowing gas.
    let sheet=vec3f(v.x*12.0,through*41.0,v.z*18.0)+vec3f(3.2*clouds,4.0*dust,1.3*warp);
    let fog=fieldFractal(sheet);
    let density=0.43*clouds+0.35*fog+0.22*veil;
    let filigree=fieldNoise(322.0*v+7.0*fog+3.0*clouds);
    let path=layer-0.016+0.111*(dust-0.48)+0.085*(density-0.44);
    let rift=exp(-square(path*23.0))*(0.76+0.24*smoothstep(0.32,0.68,density));
    let extinct=(1.0-0.94*smoothstep(0.468,0.648,density))*(1.0-rift);
    let hotEdge=exp(-abs(path-0.038)*69.0);
    let coldEdge=exp(-abs(path+0.05+0.031*(clouds-0.5))*61.0);
    let knots=smoothstep(0.42,0.75,veil)*smoothstep(0.26,0.64,fog);
    let lace=mix(filigree,0.5,smoothstep(0.0008,0.0027,width));
    let glow=band*(0.13+2.01*ridge)*(0.25+1.6*square(veil))*(0.28+1.51*fog);
    let hue=mix(vec3f(0.022,0.099,0.149),vec3f(0.184,0.081,0.035),smoothstep(0.31,0.67,dust-0.92*layer+0.41*(warp-0.5)));
    let cloud=hue*glow*extinct;
    let rim=vec3f(0.353,0.159,0.079)*band*hotEdge*(0.31+lace)*(0.19+0.84*knots);
    let jets=vec3f(0.015,0.064,0.106)*band*square(lace+0.42)*(knots+0.48*coldEdge);
    // Concentrate the faintest stars in the lit pockets behind the dust.
    let clusterDensity=band*extinct*(0.31+1.54*ridge+5.9*knots);
    let clusters=pinStars(direction,sphere,530.0,w,0.59)*clusterDensity;
    return (vec3f(0.00016,0.00031,0.0008)+(cloud+rim+jets)*g.stellarCycle.w+
            clusters+stars*(0.61+2.74*band*extinct))*g.plasma.z;
}

// Sample the surface in a 3D cellular field without a pole or seam.
// A cool boundary forms where adjacent upwellings converge. Integrate
// the narrowest walls over the projected width of a pixel.
fn granulation(local:vec3f,pixel:f32) -> f32 {
    let fade=1.0-smoothstep(0.085,0.46,pixel);
    if fade<=0.0 {return 0.0;}
    let cell=floor(local);
    let f=fract(local);
    var first=9.0;
    var second=9.0;
    for(var z=-1;z<=1;z++){for(var y=-1;y<=1;y++){for(var x=-1;x<=1;x++){
        let delta=vec3f(f32(x),f32(y),f32(z));
        let seed=dot(cell+delta,vec3f(1,157,79));
        let centre=0.18+0.64*fieldHash(vec4f(seed)+vec4f(0,36,113,3)).xyz;
        let d=delta+centre-f;
        let d2=dot(d,d);
        second=min(second,max(d2,first));
        first=min(first,d2);
    }}}
    let walls=exp(-(sqrt(second)-sqrt(first))/(0.070+pixel));
    return fade*((0.37-first)*0.94+(0.26-walls)*(0.09/(0.07+pixel)));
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
    // Foreshortening at the limb pushes the narrowest filaments below
    // a pixel. Integrate their contrast out before heating the surface.
    let cells=1.0-smoothstep(0.0018,0.0085,pixel);
    let fibrils=1.0-smoothstep(0.004,0.021,pixel);
    let grain=fieldFractal(103.0*n+flow*3.2+drift+curl*2.0);
    let frost=fieldNoise(340.0*n+grain*2.7+drift);
    let knots=(grain-0.5)*cells+0.5*(frost-0.5)*(1.0-smoothstep(0.0009,0.0038,pixel));
    let billow=(curl-0.5)*(0.36+0.64*fibrils);
    let r=flux+0.21*(eddy-0.5)+0.12*billow;
    let umbra=smoothstep(0.17,0.421,r+0.12*knots);
    // Hot magnetic banks flank cool lanes. Keep both bands finite at
    // long range so the surface does not break up into specks.
    let bank=0.019+min(0.072,pixel*2.0);
    let strand=exp(-abs(r-0.411+0.21*billow)/bank)*(0.019/bank);
    let trench=exp(-abs(r-0.34+0.082*(eddy-0.5))/bank)*(0.019/bank);
    let lane=exp(-abs(braid+0.13*(eddy-0.5)+0.18*billow-0.47)/bank)*(0.019/bank);
    // Granules in the same flow as the magnetic lanes. Fade narrow
    // folds with their projected width to avoid twinkling at the limb.
    let cellsAt=twisted*68.0+1.26*curl+flow*3.1-drift*2.0;
    let granules=fieldNoise(cellsAt+vec3f(eddy,grain,braid));
    let convect=(smoothstep(0.21,0.72,granules)-0.55)*fibrils;
    let fold=abs(eddy-0.45+0.19*billow+0.071*convect);
    let filament=exp(-fold/bank)*(0.019/bank);
    let convection=granulation(246.0*n+9.4*flow+vec3f(eddy,grain,curl)*1.59+drift,pixel*246.0);
    let heat=max(0.08,0.69+0.27*convection+1.31*(braid-0.5)+1.35*(flux-0.5)+1.15*billow+
        0.76*knots+0.48*convect);
    let limb=0.16+0.96*square(cosine);
    let radiant=heat*limb;
    let core=square(radiant);
    let fire=vec3f(1.32,0.046,0.001)*limb+vec3f(2.96,0.28,0.009)*radiant+
        vec3f(1.45,1.67,0.42)*core+vec3f(2.54,2.38,1.03)*square(core)/(1.0+0.39*core);
    let bankLight=vec3f(7.6,2.4,0.51)*strand+vec3f(3.83,1.34,0.23)*filament*(0.4+heat);
    return (fire+bankLight)*(0.075+0.925*umbra)*(1.0-0.81*trench)*(1.0-0.76*lane);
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
    // As the magnetic sheet turns edge-on, a single pixel covers a
    // wider interval of the stream. Blend unresolved knots into a veil.
    let stepSize=pixel/(span*max(0.31,abs(incidence)));
    let resolved=1.0-smoothstep(0.006,0.041,stepSize);
    let drift=fieldFractal(vec3f(phase*9.0-clock*10.0,stream*54.0,clock*3.0));
    let width=0.008+0.82*stepSize;
    let knot=mix(0.51,fifthPower(drift)*6.5+0.13,resolved);
    let twist=0.056*sin(phase*8.0+clock*2.9)+0.039*wind;
    var line=exp(-abs(outer)/width)+0.68*exp(-abs(inner)/width)+
        0.52*exp(-abs(outer-0.093+twist)/width)+0.31*exp(-abs(outer+0.115-twist)/width);
    let strands=stream-0.876+0.129*sin(phase*6.4-clock*1.7)+0.095*wind;
    line+=0.57*exp(-abs(strands)/width)+0.36*exp(-abs(strands-0.049+twist)/width);
    let dust=exp(-12.2*abs(outer))+0.44*exp(-12.0*abs(inner));
    var mask=smoothstep(0.85,0.94,high)*smoothstep(0.08,0.33,abs(incidence));
    mask*=smoothstep(0.26,0.55,r/span)*(1.0-smoothstep(1.15,1.6,r/span));
    return mask*(line*knot*0.024/width+dust*(0.012+0.87*mix(0.27,square(drift),resolved)));
}

fn magnetosphere(eye:vec3f,ray:vec3f,end:f32,b:f32,clock:f32,pixel:f32) -> vec3f {
    var arcs=0.87*prominence(eye,ray,end,vec3f(0.6,0.8,0.0),vec3f(-0.8,0.6,0.0),0.146,clock,pixel);
    arcs+=0.53*prominence(eye,ray,end,vec3f(0.36,0.933,0.0),vec3f(-0.933,0.36,0.0),0.132,-clock,pixel);
    arcs+=0.52*prominence(eye,ray,end,vec3f(-0.84,0.5426,0.0),vec3f(0.5426,0.84,0.0),0.13,clock,pixel);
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
    let wisps=mix(0.5,second,1.0-smoothstep(0.0025,0.013,pixel));
    let filaments=mix(wisps,spire,0.64*(1.0-smoothstep(0.0008,0.004,pixel)));
    let streamer=square(0.23+first)*(0.16+2.6*square(fan))*(0.13+1.7*filaments);
    let halo=0.064*exp(-edge*2.48)+0.22*exp(-edge*3.31)*streamer;
    // Separate a hot basal sheet from the cooler, expanding solar wind.
    let basal=exp(-edge*52.0)*square(filaments+0.2);
    let jet=0.42*exp(-edge*10.6)*square(streamer)+0.74*basal;
    let fanLight=exp(-edge*4.8)*square(first)*square(filaments)*(0.4+2.0*fan);
    return vec3f(1.0,0.181,0.032)*halo+vec3f(1.56,0.155,0.018)*jet+vec3f(0.69,0.105,0.017)*fanLight;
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
        // A narrow, hot chromosphere sits above the cooler photosphere.
        // Adjust its width and energy together at small screen sizes.
        let limbWidth=0.0037+0.72*span;
        let shell=exp(-abs(b-1.0)/limbWidth)*(0.0037/limbWidth)*smoothstep(t-1.0,t-0.15,end);
        color+=g.plasma.y*g.plasma.x*(corona+vec3f(2.15,0.496,0.065)*shell);
    }
    return AtmosphereSample(color,sky||disk);
}
