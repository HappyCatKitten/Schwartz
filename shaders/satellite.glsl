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
    float detail=1.-smoothstep(.0008,.0046,path);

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

    // Rotate the air about the local storm axis. Shear falls off with
    // distance, winding the outer cloud deck into broken spiral bands.
    vec3 pole=unit(vec3(-.064,.901,.43));
    float storm=length(n-pole);
    float falloff=exp(-sq(storm*4.68));
    float spin=exp(-7.7*storm)*(5.02+.38*sin(.13*clock));
    vec3 wind=n*cos(spin)+cross(pole,n)*sin(spin)+pole*(dot(pole,n)*(1.-cos(spin)));
    vec3 flow=wind+vec3(clock*.0024,0.,0.);
    vec3 cells=vec3(fieldNoise(n*41.),fieldNoise(n*51.+11.),fieldNoise(n*57.+3.))-.5;
    vec3 weather=flow*9.6+warp*1.72+fieldFractal(flow*4.2)+cells*.23;
    float curl=fieldFractal(weather);
    float shade=fieldFractal(weather+sun*.16);
    float wisps=fieldFractal(flow*59.+warp*3.8+curl*2.2);
    float billows=fieldNoise(flow*213.+wisps*2.4);
    float eddies=(wisps-.49)*fine+.48*(billows-.5)*detail;
    float radius=storm+dot(cells,vec3(.006,.009,.006));
    float wall=exp(-sq((radius-.031)*56.));
    vec3 across=wind-pole*dot(wind,pole);
    float arm=dot(across,vec3(.943,.217,-.265))/max(.018,length(across));
    float spiral=smoothstep(.22,.96,abs(arm)+.26*eddies);
    float vortex=falloff*(.081+.166*spiral+.042*arm)+.22*wall;
    float coverage=curl+.34*eddies+vortex+.019;
    float eyeWall=smoothstep(.008,.021+.004*eddies,radius);
    float cloud=smoothstep(.49,.783,coverage)*eyeWall;
    // Small convection towers catch the blue sky light. A second,
    // higher veil softens the boundary between the storm and the sea.
    float tops=fieldNoise(n*157.+weather+wisps*1.7);
    float billowLight=.65*(tops-.5)*fine+1.6*eddies;
    float bevel=sat(.53+3.1*(curl-shade)+billowLight+.21*wall);
    float shadow=1.-.56*smoothstep(.49,.71,shade+.48*vortex)*eyeWall;
    vec3 veil=mix(vec3(.077,.126,.225),vec3(.89,.97,1.),bevel);
    vec3 ambient=vec3(.114,.171,.264)*(.68+.69*max(0.,dot(n,vec3(-.8,.56,-.21))));
    vec3 key=vec3(3.9,1.93,.74)*day*max(0.,nl+.086)*uPlasma.x;
    float vapor=smoothstep(.43,.64,coverage)*eyeWall;
    vec3 albedo=mix(bed*shadow,veil,cloud)+vec3(.095,.17,.25)*vapor*(1.-cloud);
    vec3 color=albedo*(ambient+key);
    float glint=pow(sat(dot(reflect(ray,n),sun)),51.);
    color+=vec3(2.9,1.67,.68)*glint*(1.-land)*(1.-cloud)*day*uPlasma.x;
    color+=vec3(.005,.014,.026)*(1.-cloud)*(1.-land)*(.52+.75*coast);

    // The port cities follow the shelf. Two warped families of contour
    // lines form their trunk routes. Integrate their widths at the limb.
    float town=fieldFractal(p*39.+warp);
    float basin=smoothstep(.38,.73,town);
    float ports=(.032+.968*basin)*(coast+.221*(1.-ice)*ridge)*land;
    float grid=fieldFractal(axisTurn*n*146.+warp*5.+relief*.7);
    float grit=fieldNoise(axisTurn*(axisTurn*n)*427.+3.7*warp);
    float lamps=mix(.47,grid,fine)+.51*(grit-.5)*detail;
    float blocks=smoothstep(.491,.85,lamps);
    float mainRoad=fieldNoise(n*24.+warp*2.1);
    float sideRoad=fieldNoise(axisTurn*n*42.+warp*2.7+town*.55);
    float width=.012+12.*path;
    float artery=exp(-abs(mainRoad-.48)/width)*(.012/width);
    float lane=exp(-abs(sideRoad-.54)/width)*(.012/width);
    float roads=(artery+.6*lane)*(.38+.62*blocks);
    float lights=ports*(.049+3.62*roads+2.17*blocks*blocks);
    float hubs=ports*ports*sq(blocks+roads);
    vec3 cities=vec3(1.,.381,.074)*lights+vec3(.91,.97,.99)*hubs;
    // Merge unresolved lights into a dim pool at oblique angles.
    float resolved=1.-smoothstep(.0011,.0055,path);
    vec3 pool=vec3(.188,.071,.016)*ports;
    color+=mix(pool,cities/(1.+.82*lights),.42+.58*resolved)*(1.-day)*(1.-.92*cloud)*fine;

    // A long view through the lower atmosphere attenuates surface
    // contrast before the blue airglow and amber sunrise are added.
    float haze=exp(-cosine*3.82);
    vec3 air=mix(vec3(.018,.19,.598),vec3(1.,.297,.055),dusk);
    return color*(1.-.67*haze)+air*(.014+.51*haze+1.1*edge)*(.17+.83*dusk)*uPlasma.x;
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
