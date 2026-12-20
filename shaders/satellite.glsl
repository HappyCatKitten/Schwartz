// Estimate the ground swept by the shutter. Transform a projected motion
// vector back onto the local tangent. Ignore the subpixel jitter cycle.
vec3 moonTravel(vec3 n,vec3 ray,float cosine) {
// @if taa
    vec4 point=vec4(uSatellite.xyz+uSatellite.w*n,1.);
    vec4 clip=uClip*point;
    vec4 prev=uPrevious*point;
    if(min(clip.w,prev.w)<.01||uLens.z<=0.){return vec3(0.);}
    vec2 delta=prev.xy/prev.w-clip.xy/clip.w-2.*uResolve.zw;
    float speed=length(.5*delta*uSize.xy);
    vec3 travel=(uWorld*vec4(delta*clip.w,0.,0.)).xyz/uSatellite.w;
    vec3 tangent=travel+ray*(dot(travel,n)/max(.15,cosine));
    return tangent*(smoothstep(.85,2.,speed)*.8/max(1.,length(tangent)*10.));
// @else
    return vec3(0.);
// @end
}

// A pair of road networks connects the towns along the continental
// shelf. Average a narrow Gaussian line over its projected footprint.
vec3 portLights(vec3 n,vec3 warp,float basin,float path) {
    vec3 p=axisTurn*n;
    float curve=fieldNoise(18.*n+warp*2.7);
    float route=fieldNoise(29.*p+warp*1.6);
    float line=sqrt(.00028+sq(path*13.));
    float trunk=exp(-sq((curve-.51)/line))*(.0167/line);
    float lane=exp(-sq((route-.53)/line))*(.0167/line);
    float pavement=fieldNoise(166.*p+warp*4.7+1.9*route);
    float lamps=fieldNoise(314.*n+3.1*warp+curve);
    float blocks=mix(.48,pavement,1.-smoothstep(.0024,.008,path))+
        1.14*(lamps-.5)*(1.-smoothstep(.0012,.0047,path));
    float urban=smoothstep(.51,.87,blocks);
    float hubs=trunk*lane+.59*sq(urban)*basin;
    float roads=(trunk+.65*lane)*(.27+.67*urban);
    float lights=.057+3.27*roads+1.7*sq(urban);
    vec3 emitted=vec3(1.3,.577,.112)*lights+vec3(.81,1.11,1.3)*hubs;
    return emitted/(1.+lights*.8);
}

vec3 moonCities(vec3 n,vec3 ray,vec3 warp,float cosine,float elevation,float path) {
    vec3 motion=moonTravel(n,ray,cosine);
    float swept=length(motion);
    float width=sqrt(sq(path)+sq(swept*.19));
    float town=fieldFractal(n*17.+warp*1.72);
    float basin=smoothstep(.32,.731,town);
    float shore=.047+1.82*width;
    float coast=exp(-sq((elevation-.516)/shore))*(.047/shore);
    float land=smoothstep(.45-.37*width,.51+.37*width,elevation);
    float meadow=1.-smoothstep(.53,.74,elevation);
    float ports=(.031+.969*basin)*land*(coast+.14*meadow);
    vec3 total=vec3(0.);
    for(int i=0;i<5;i++){
        vec3 sampleNormal=n+motion*(.2*float(i)-.4);
        total+=portLights(sampleNormal,warp,basin,width);
    }
    vec3 pool=vec3(.158,.055,.011);
    float resolved=1.-smoothstep(.00126,.007,width);
    float movement=smoothstep(.001,.01,swept);
    float scatter=.27+.73*resolved*(1.-.21*movement);
    vec3 gleam=mix(pool,.2*total,scatter);
    float compression=1.+movement*ports*gleam.r*2.48;
    return ports*gleam*(1.-smoothstep(.006,.021,path))/compression;
}

// Intersect the ray to the surface with a concentric weather shell.
// The segment grows towards the limb, creating parallax between decks.
float shellDistance(float cosine,float altitude) {
    return sqrt(sq(cosine)+altitude*(2.+altitude))-cosine;
}

// The low pressure system winds a moist marine layer around its eye.
// Small changes in the shear radius break the outer bands into fronts.
vec3 moonWeather(vec3 n,float clock,float path) {
    vec3 pole=unit(vec3(-.064,.901,.43));
    float storm=length(n-pole);
    vec3 shear=vec3(fieldNoise(n*13.+1.),fieldNoise(n*21.+5.),fieldNoise(n*33.+15.))-.5;
    float radius=storm+dot(shear,vec3(.009,.013,.012));
    float spin=exp(-7.46*radius)*(5.31+.31*sin(.14*clock));
    vec3 wind=n*cos(spin)+cross(pole,n)*sin(spin)+pole*(dot(pole,n)*(1.-cos(spin)));
    vec3 flow=wind+vec3(clock*.0024,0.,0.);
    float moisture=fieldFractal(flow*4.2);
    vec3 weather=flow*9.6+1.64*moisture+.35*shear;
    float curl=fieldFractal(weather);
    float strand=fieldFractal(flow*37.+shear*1.6+curl*2.2);
    vec3 across=wind-pole*dot(wind,pole);
    float jet=dot(across,vec3(.943,.217,-.265))/max(.018,length(across));
    float vapor=smoothstep(.15,.87,abs(jet)+.44*(strand-.5));
    float wall=exp(-sq((radius-.033)*47.));
    float cyclone=exp(-sq(storm*4.68))*(.062+.144*vapor+.046*jet)+.105*wall;
    float eye=smoothstep(.003,.022+.021*(strand-.5),radius);
    float bands=(strand-.5)*(1.-smoothstep(.004,.023,path));
    float cover=(curl+.349*bands+.214*(moisture-.48)+cyclone-.021)*mix(.49,1.,eye);
    float canopy=cover-.75*max(0.,cover-.775);
    return vec3(canopy,moisture+.51*cyclone,bands*eye);
}

// Erode a bank of cloud with volume noise at two condensation scales.
// The upper surface and the underside have different density profiles.
float moonVapor(vec3 q,float h,float cover,float detail) {
    float turb=fieldNoise(q*92.);
    float fine=fieldNoise(axisTurn*q*196.+turb*.77);
    float tower=cover+.256*(turb-.5)+.161*(fine-.5)*detail;
    float cap=smoothstep(.084,.45,h);
    return smoothstep(.47+.199*h*h,.66+.22*h*h,tower)*(.33+.67*cap)*(1.-smoothstep(.74,1.04,h));
}

vec3 moonClouds(vec3 n,vec3 sun,vec3 ray,float path,float clock,vec3 ground) {
    float cosine=sat(dot(n,-ray));
    float mid=shellDistance(cosine,.007);
    vec3 column=unit(n-ray*mid);
    vec3 forecast=moonWeather(column,clock,path);
    float nl=dot(column,sun);
    float day=smoothstep(-.23,.17,nl);
    float detail=1.-smoothstep(.0022,.0087,path);
    float cumulus=smoothstep(.25,.79,forecast.y);
    float ceiling=.007+.008*cumulus;
    float top=shellDistance(cosine,ceiling);
    float floorRay=shellDistance(cosine,.0013);
    float stepLength=(top-floorRay)/8.;
    vec3 ambient=unit(vec3(-.8,.56,-.21));
    vec3 key=vec3(3.21,1.56,.655)*day*max(0.,nl+.16)*uPlasma.x;
    vec3 blue=vec3(.114,.175,.276)*(.64+.62*max(0.,dot(column,ambient)));
    vec3 drift=vec3(.0019,.0004,.0002)*clock;
    float glow=exp(-sq((nl+.051)*6.4));
    vec3 lit=vec3(0.);
    float trans=1.;
    // Front-to-back integration over the curved shell. Follow short
    // shadow rays towards the star and the cool sky fill at each step.
    for(int i=0;i<8;i++){
        float distanceAlong=top-stepLength*(.5+float(i));
        vec3 p=n-ray*distanceAlong;
        float h=(length(p)-1.)/ceiling;
        vec3 q=p+drift;
        float density=moonVapor(q,h,forecast.x,detail);
        float shadow=moonVapor(q+sun*.0057,h+(.09+.4*nl),forecast.x,detail);
        float fill=moonVapor(q+ambient*.0043,h+(.09+.18*dot(column,ambient)),forecast.x,detail);
        float beam=exp(-1.79*shadow)*(.45+.93*h)*(.79+.67*density);
        float sky=exp(-1.53*fill)*(.28+.97*h)*(.68+.69*density);
        vec3 bronze=vec3(.348,.119,.021)*glow*beam*uPlasma.x;
        vec3 source=key*(.21+beam)+blue*(.069+sky)+bronze;
        float opacity=1.-exp(-density*stepLength*418.);
        lit+=trans*opacity*source;
        trans*=1.-opacity;
    }
    // A separate high cirrus layer moves across the turbulent tops.
    vec3 cirrus=unit(n-ray*shellDistance(cosine,.017));
    float fibers=fieldFractal(cirrus*56.+forecast.z+drift*45.);
    float mist=.32*smoothstep(.396,.775,fibers+forecast.z*.7)*smoothstep(.32,.68,forecast.x);
    return mix(ground*trans+lit,blue+key,mist);
}

// A rocky, inhabited ocean world. Geometry, atmosphere and the history
// pass share the same ray interval. Distances below are in moon radii.
vec3 moonSurface(vec3 n,vec3 sun,vec3 ray,float pixel,float clock) {
    float cosine=sat(dot(n,-ray));
    float path=pixel/max(.12,cosine);
    float nl=dot(n,sun);
    float day=smoothstep(-.175,.205,nl);
    float dusk=smoothstep(-.39,.12,nl);
    float edge=sq(sq(1.-cosine));
    float fine=1.-smoothstep(.004,.016,path);

    // Continental shelves meet folded uplands. Offset the relief along
    // the illumination tangent to pick out slopes in the low polar sun.
    vec3 warp=vec3(fieldFractal(n*3.1),fieldFractal(n*3.5+7.),fieldFractal(n*3.9-4.));
    vec3 p=n+.29*(warp-.5);
    float mass=fieldFractal(p*5.7+11.);
    float hills=fieldFractal(n*25.+warp*2.7+mass);
    vec3 terrain=p*87.+hills*2.7;
    float relief=fieldFractal(terrain);
    float elevation=mass+.29*(hills-.5)+.095*(relief-.5)*fine;
    float land=smoothstep(.454-.82*path,.472+.82*path,elevation);
    float ridge=smoothstep(.27,.75,hills+.36*(relief-.5)*fine);
    float coast=exp(-31.*abs(elevation-.495));
    vec3 slope=sun-n*nl;
    float face=sat(.49+2.7*(relief-fieldFractal(terrain+.44*slope))*fine);
    float ice=smoothstep(.699,.81,elevation+.11*ridge);
    vec3 ocean=vec3(.009,.044,.089)+vec3(.011,.123,.142)*coast;
    vec3 rock=mix(vec3(.029,.073,.085),vec3(.38,.244,.157),ridge*ridge);
    vec3 landColor=mix(rock,vec3(.78,.88,.92),ice)*(.29+1.42*face);
    vec3 bed=mix(ocean,landColor,land);

    vec3 ambient=vec3(.114,.171,.264)*(.68+.69*max(0.,dot(n,vec3(-.8,.56,-.21))));
    vec3 key=vec3(3.9,1.93,.74)*day*max(0.,nl+.086)*uPlasma.x;
    vec3 color=bed*(ambient+key);
    float glint=pow(sat(dot(reflect(ray,n),sun)),51.);
    color+=vec3(2.9,1.67,.68)*glint*(1.-land)*day*uPlasma.x;
    color+=vec3(.005,.014,.026)*(1.-land)*(.52+.75*coast);
    color+=moonCities(n,ray,warp,cosine,elevation,path)*(1.-day);
    vec3 overcast=moonClouds(n,sun,ray,path,clock,color);

    // A long view through the lower atmosphere attenuates surface
    // contrast before the blue airglow and amber sunrise are added.
    float haze=exp(-cosine*3.82);
    vec3 air=mix(vec3(.018,.19,.598),vec3(1.,.297,.055),dusk);
    return overcast*(1.-.67*haze)+air*(.014+.51*haze+1.1*edge)*(.17+.83*dusk)*uPlasma.x;
}

vec3 moonAtmosphere(vec3 n,vec3 sun,float height,float pixel) {
    float nl=dot(n,sun);
    float warm=smoothstep(-.27,.41,nl);
    float w=.0038+.64*pixel;
    float shell=exp(-abs(height)/w)*(.0038/w);
    float haze=exp(-abs(height)*43.);
    vec3 blue=vec3(.013,.218,.683);
    vec3 light=mix(blue,vec3(1.51,.459,.093),warm);
    // Scale heights separate the blue outer halo from the warmer,
    // denser layer seen along rays skimming the horizon.
    float halo=exp(-abs(height)*31.);
    vec3 upper=blue*halo*(.198+.235*warm);
    vec3 lower=light*(2.08*shell+.24*haze)*(.24+1.64*warm);
    return (lower+upper)*uPlasma.x;
}
