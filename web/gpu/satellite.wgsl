// Distance along the ray, impact parameter and entry. Compute in
// satellite radii to preserve the illuminated edge at grazing angles.
fn moonHit(eye:vec3f,ray:vec3f) -> vec3f {
    let d=(g.satellite.xyz-eye)/max(.01,g.satellite.w);
    let z=dot(d,ray);
    let b=length(z*ray-d);
    let entry=(z-sqrt(max(0.,1.-b*b)))*g.satellite.w;
    return vec3f(z,b,select(-1.,entry,b<=1.));
}
// Estimate the ground swept by the shutter. Transform a projected motion
// vector back onto the local tangent. Ignore the subpixel jitter cycle.
fn moonTravel(n:vec3f,ray:vec3f,cosine:f32) -> vec3f {
// @if taa
    let point=vec4f(g.satellite.xyz+g.satellite.w*n,1.0);
    let clip=g.clip*point;
    let prev=g.previous*point;
    if(min(clip.w,prev.w)<0.01||g.lens.z<=0.0){return vec3f(0.0);}
    let delta=prev.xy/prev.w-clip.xy/clip.w-2.0*g.outputGrid.zw;
    let speed=length(0.5*delta*g.size.xy);
    let travel=(g.world*vec4f(delta*clip.w,0.0,0.0)).xyz/g.satellite.w;
    let tangent=travel+ray*(dot(travel,n)/max(0.15,cosine));
    return tangent*(smoothstep(0.85,2.0,speed)*0.8/max(1.0,length(tangent)*10.0));
// @else
    return vec3f(0.0);
// @end
}

// A pair of road networks connects the towns along the continental
// shelf. Average a narrow Gaussian line over its projected footprint.
fn portLights(n:vec3f,warp:vec3f,basin:f32,path:f32) -> vec3f {
    let p=spinBasis*n;
    let curve=fieldNoise(18.0*n+warp*2.7);
    let route=fieldNoise(29.0*p+warp*1.6);
    let line=sqrt(0.00028+square(path*13.0));
    let trunk=exp(-square((curve-0.51)/line))*(0.0167/line);
    let lane=exp(-square((route-0.53)/line))*(0.0167/line);
    let pavement=fieldNoise(166.0*p+warp*4.7+1.9*route);
    let lamps=fieldNoise(314.0*n+3.1*warp+curve);
    let blocks=mix(0.48,pavement,1.0-smoothstep(0.0024,0.008,path))+
        1.14*(lamps-0.5)*(1.0-smoothstep(0.0012,0.0047,path));
    let urban=smoothstep(0.51,0.87,blocks);
    let hubs=trunk*lane+0.59*square(urban)*basin;
    let roads=(trunk+0.65*lane)*(0.27+0.67*urban);
    let lights=0.057+3.27*roads+1.7*square(urban);
    let emitted=vec3f(1.3,0.577,0.112)*lights+vec3f(0.81,1.11,1.3)*hubs;
    return emitted/(1.0+lights*0.8);
}

fn moonCities(n:vec3f,ray:vec3f,warp:vec3f,cosine:f32,elevation:f32,path:f32) -> vec3f {
    let motion=moonTravel(n,ray,cosine);
    let swept=length(motion);
    let width=sqrt(square(path)+square(swept*0.19));
    let town=fieldFractal(n*17.0+warp*1.72);
    let basin=smoothstep(0.32,0.731,town);
    let shore=0.047+1.82*width;
    let coast=exp(-square((elevation-0.516)/shore))*(0.047/shore);
    let land=smoothstep(0.45-0.37*width,0.51+0.37*width,elevation);
    let meadow=1.0-smoothstep(0.53,0.74,elevation);
    let ports=(0.031+0.969*basin)*land*(coast+0.14*meadow);
    var total=vec3f(0.0);
    for(var i=0;i<5;i++){
        let sampleNormal=n+motion*(0.2*f32(i)-0.4);
        total+=portLights(sampleNormal,warp,basin,width);
    }
    let pool=vec3f(0.158,0.055,0.011);
    let resolved=1.0-smoothstep(0.00126,0.007,width);
    let movement=smoothstep(0.001,0.01,swept);
    let scatter=0.27+0.73*resolved*(1.0-0.21*movement);
    let gleam=mix(pool,0.2*total,scatter);
    let compression=1.0+movement*ports*gleam.r*2.48;
    return ports*gleam*(1.0-smoothstep(0.006,0.021,path))/compression;
}

// Intersect the ray to the surface with a concentric weather shell.
// The segment grows towards the limb, creating parallax between decks.
fn shellDistance(cosine:f32,altitude:f32) -> f32 {
    return sqrt(square(cosine)+altitude*(2.0+altitude))-cosine;
}

// The low pressure system winds a moist marine layer around its eye.
// Small changes in the shear radius break the outer bands into fronts.
fn moonWeather(n:vec3f,clock:f32,path:f32) -> vec3f {
    let pole=safeUnit(vec3f(-0.064,0.901,0.43));
    let storm=length(n-pole);
    let shear=vec3f(fieldNoise(n*13.0+1.0),fieldNoise(n*21.0+5.0),fieldNoise(n*33.0+15.0))-0.5;
    let radius=storm+dot(shear,vec3f(0.009,0.013,0.012));
    let spin=exp(-7.46*radius)*(5.31+0.31*sin(0.14*clock));
    let wind=n*cos(spin)+cross(pole,n)*sin(spin)+pole*(dot(pole,n)*(1.0-cos(spin)));
    let flow=wind+vec3f(clock*0.0024,0.0,0.0);
    let moisture=fieldFractal(flow*4.2);
    let weather=flow*9.6+1.64*moisture+0.35*shear;
    let curl=fieldFractal(weather);
    let strand=fieldFractal(flow*37.0+shear*1.6+curl*2.2);
    let across=wind-pole*dot(wind,pole);
    let jet=dot(across,vec3f(0.943,0.217,-0.265))/max(0.018,length(across));
    let vapor=smoothstep(0.15,0.87,abs(jet)+0.44*(strand-0.5));
    let wall=exp(-square((radius-0.033)*47.0));
    let cyclone=exp(-square(storm*4.68))*(0.062+0.144*vapor+0.046*jet)+0.105*wall;
    let eye=smoothstep(0.003,0.022+0.021*(strand-0.5),radius);
    let bands=(strand-0.5)*(1.0-smoothstep(0.004,0.023,path));
    let cover=(curl+0.349*bands+0.214*(moisture-0.48)+cyclone-0.021)*mix(0.49,1.0,eye);
    let canopy=cover-0.75*max(0.0,cover-0.775);
    return vec3f(canopy,moisture+0.51*cyclone,bands*eye);
}

// Erode a bank of cloud with volume noise at two condensation scales.
// The upper surface and the underside have different density profiles.
fn moonVapor(q:vec3f,h:f32,cover:f32,detail:f32) -> f32 {
    let turb=fieldNoise(q*92.0);
    let fine=fieldNoise(spinBasis*q*196.0+turb*0.77);
    let tower=cover+0.256*(turb-0.5)+0.161*(fine-0.5)*detail;
    let cap=smoothstep(0.084,0.45,h);
    return smoothstep(0.47+0.199*h*h,0.66+0.22*h*h,tower)*(0.33+0.67*cap)*(1.0-smoothstep(0.74,1.04,h));
}

fn moonClouds(n:vec3f,sun:vec3f,ray:vec3f,path:f32,clock:f32,ground:vec3f) -> vec3f {
    let cosine=saturate(dot(n,-ray));
    let mid=shellDistance(cosine,0.007);
    let column=safeUnit(n-ray*mid);
    let forecast=moonWeather(column,clock,path);
    let nl=dot(column,sun);
    let day=smoothstep(-0.23,0.17,nl);
    let detail=1.0-smoothstep(0.0022,0.0087,path);
    let cumulus=smoothstep(0.25,0.79,forecast.y);
    let ceiling=0.007+0.008*cumulus;
    let top=shellDistance(cosine,ceiling);
    let floorRay=shellDistance(cosine,0.0013);
    let stepLength=(top-floorRay)/8.0;
    let ambient=safeUnit(vec3f(-0.8,0.56,-0.21));
    let key=vec3f(3.21,1.56,0.655)*day*max(0.0,nl+0.16)*g.plasma.x;
    let blue=vec3f(0.114,0.175,0.276)*(0.64+0.62*max(0.0,dot(column,ambient)));
    let drift=vec3f(0.0019,0.0004,0.0002)*clock;
    let glow=exp(-square((nl+0.051)*6.4));
    var lit=vec3f(0.0);
    var trans=1.0;
    // Front-to-back integration over the curved shell. Follow short
    // shadow rays towards the star and the cool sky fill at each step.
    for(var i=0;i<8;i++){
        let distanceAlong=top-stepLength*(0.5+f32(i));
        let p=n-ray*distanceAlong;
        let h=(length(p)-1.0)/ceiling;
        let q=p+drift;
        let density=moonVapor(q,h,forecast.x,detail);
        var shadow=moonVapor(q+sun*0.0057,h+(0.09+0.4*nl),forecast.x,detail);
        let fill=moonVapor(q+ambient*0.0043,h+(0.09+0.18*dot(column,ambient)),forecast.x,detail);
        let beam=exp(-1.79*shadow)*(0.45+0.93*h)*(0.79+0.67*density);
        let sky=exp(-1.53*fill)*(0.28+0.97*h)*(0.68+0.69*density);
        let bronze=vec3f(0.348,0.119,0.021)*glow*beam*g.plasma.x;
        let source=key*(0.21+beam)+blue*(0.069+sky)+bronze;
        let opacity=1.0-exp(-density*stepLength*418.0);
        lit+=trans*opacity*source;
        trans*=1.0-opacity;
    }
    // A separate high cirrus layer moves across the turbulent tops.
    let cirrus=safeUnit(n-ray*shellDistance(cosine,0.017));
    let fibers=fieldFractal(cirrus*56.0+forecast.z+drift*45.0);
    let mist=0.32*smoothstep(0.396,0.775,fibers+forecast.z*0.7)*smoothstep(0.32,0.68,forecast.x);
    return mix(ground*trans+lit,blue+key,mist);
}

// A rocky, inhabited ocean world. Geometry, atmosphere and the history
// pass share the same ray interval. Distances below are in moon radii.
fn moonSurface(n:vec3f,sun:vec3f,ray:vec3f,pixelWidth:f32,clock:f32) -> vec3f {
    let cosine=saturate(dot(n,-ray));
    let path=pixelWidth/max(0.12,cosine);
    let nl=dot(n,sun);
    let day=smoothstep(-0.175,0.205,nl);
    let dusk=smoothstep(-0.39,0.12,nl);
    let edge=square(square(1.0-cosine));
    let fine=1.0-smoothstep(0.004,0.016,path);

    // Continental shelves meet folded uplands. Offset the relief along
    // the illumination tangent to pick out slopes in the low polar sun.
    let warp=vec3f(fieldFractal(n*3.1),fieldFractal(n*3.5+7.0),fieldFractal(n*3.9-4.0));
    let p=n+0.29*(warp-0.5);
    let mass=fieldFractal(p*5.7+11.0);
    let hills=fieldFractal(n*25.0+warp*2.7+mass);
    let terrain=p*87.0+hills*2.7;
    let relief=fieldFractal(terrain);
    let elevation=mass+0.29*(hills-0.5)+0.095*(relief-0.5)*fine;
    let land=smoothstep(0.454-0.82*path,0.472+0.82*path,elevation);
    let ridge=smoothstep(0.27,0.75,hills+0.36*(relief-0.5)*fine);
    let coast=exp(-31.0*abs(elevation-0.495));
    let slope=sun-n*nl;
    let face=saturate(0.49+2.7*(relief-fieldFractal(terrain+0.44*slope))*fine);
    let ice=smoothstep(0.699,0.81,elevation+0.11*ridge);
    let ocean=vec3f(0.009,0.044,0.089)+vec3f(0.011,0.123,0.142)*coast;
    let rock=mix(vec3f(0.029,0.073,0.085),vec3f(0.38,0.244,0.157),ridge*ridge);
    let landColor=mix(rock,vec3f(0.78,0.88,0.92),ice)*(0.29+1.42*face);
    let bed=mix(ocean,landColor,land);

    let ambient=vec3f(0.114,0.171,0.264)*(0.68+0.69*max(0.0,dot(n,vec3f(-0.8,0.56,-0.21))));
    let key=vec3f(3.9,1.93,0.74)*day*max(0.0,nl+0.086)*g.plasma.x;
    var color=bed*(ambient+key);
    let glint=pow(saturate(dot(reflect(ray,n),sun)),51.0);
    color+=vec3f(2.9,1.67,0.68)*glint*(1.0-land)*day*g.plasma.x;
    color+=vec3f(0.005,0.014,0.026)*(1.0-land)*(0.52+0.75*coast);
    color+=moonCities(n,ray,warp,cosine,elevation,path)*(1.0-day);
    let overcast=moonClouds(n,sun,ray,path,clock,color);

    // A long view through the lower atmosphere attenuates surface
    // contrast before the blue airglow and amber sunrise are added.
    let haze=exp(-cosine*3.82);
    let air=mix(vec3f(0.018,0.19,0.598),vec3f(1.0,0.297,0.055),dusk);
    return overcast*(1.0-0.67*haze)+air*(0.014+0.51*haze+1.1*edge)*(0.17+0.83*dusk)*g.plasma.x;
}

fn moonAtmosphere(n:vec3f,sun:vec3f,height:f32,pixelWidth:f32) -> vec3f {
    let nl=dot(n,sun);
    let warm=smoothstep(-0.27,0.41,nl);
    let w=0.0038+0.64*pixelWidth;
    let shell=exp(-abs(height)/w)*(0.0038/w);
    let haze=exp(-abs(height)*43.0);
    let blue=vec3f(0.013,0.218,0.683);
    let light=mix(blue,vec3f(1.51,0.459,0.093),warm);
    // Scale heights separate the blue outer halo from the warmer,
    // denser layer seen along rays skimming the horizon.
    let halo=exp(-abs(height)*31.0);
    let upper=blue*halo*(0.198+0.235*warm);
    let lower=light*(2.08*shell+0.24*haze)*(0.24+1.64*warm);
    return (lower+upper)*g.plasma.x;
}
