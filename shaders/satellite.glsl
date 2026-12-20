// A rocky, inhabited ocean world. Geometry, atmosphere and the history
// pass share the same ray interval. Distances below are in moon radii.
vec3 moonSurface(vec3 n,vec3 sun,vec3 ray,float pixel,float clock) {
    float cosine=max(0.,dot(n,-ray));
    float path=pixel/max(.12,cosine);
    float nl=dot(n,sun);
    float day=smoothstep(-.16,.22,nl);
    float dusk=smoothstep(-.42,.15,nl);
    float edge=pow(1.-cosine,3.);
    vec3 warp=vec3(fieldFractal(n*3.1),fieldFractal(n*3.5+7.),fieldFractal(n*3.9-4.));
    vec3 p=n+.29*(warp-.5);
    float mass=fieldFractal(p*5.7+11.);
    float hills=fieldFractal(n*25.+warp*2.7+mass);
    float fine=1.-smoothstep(.004,.016,path);
    float relief=fieldFractal(p*94.+hills*2.7);
    float elevation=mass+.29*(hills-.5)+.095*(relief-.5)*fine;
    float land=smoothstep(.454-.92*path,.472+.92*path,elevation);
    float ridge=smoothstep(.27,.75,hills+.36*(relief-.5)*fine);
    float coast=exp(-35.*abs(elevation-.495));
    vec3 ocean=vec3(.008,.045,.086)+vec3(.018,.087,.095)*coast;
    vec3 rock=mix(vec3(.048,.067,.077),vec3(.41,.333,.261),ridge*ridge);
    vec3 bed=mix(ocean,rock,land);
    // Offset a second cloud sample towards the light for relief near
    // the terminator. All displacement uses the spherical normal.
    vec3 wind=n+vec3(clock*.0024,0.,0.);
    vec3 weather=wind*8.6+warp*2.2+fieldFractal(wind*4.);
    float curl=fieldFractal(weather);
    float shade=fieldFractal(weather+sun*.14);
    float wisps=fieldFractal(wind*54.+warp*4.+curl*2.1);
    float cloud=smoothstep(.46,.78,curl+.30*(wisps-.49)*fine);
    float bevel=sat(.51+3.1*(curl-shade));
    vec3 veil=mix(vec3(.20,.29,.41),vec3(.86,.95,1.),bevel);
    vec3 albedo=mix(bed,veil,cloud);
    vec3 color=albedo*(vec3(.025,.055,.107)+vec3(3.9,1.94,.76)*day*max(0.,nl+.094)*uPlasma.x);
    float glint=pow(max(0.,dot(reflect(ray,n),sun)),45.);
    color+=vec3(3.1,1.78,.77)*glint*(1.-land)*(1.-cloud)*day*uPlasma.x;
    // Dense knots along coastlines with broken, much thinner routes
    // feeding the inland basins. Filter the smallest lamps into a haze.
    float town=fieldFractal(p*47.+warp);
    float grid=fieldNoise(axisTurn*n*379.+warp*7.+relief*1.3);
    float grit=mix(.44,fieldNoise(axisTurn*(axisTurn*n)*1264.+3.7*warp),1.-smoothstep(.00047,.0037,path));
    float ports=smoothstep(.41,.68,town)*(coast+.19*ridge)*land;
    float streets=smoothstep(.56,.81,.56*grid+.44*grit);
    float road=exp(-112.*abs(town-.57))*.085;
    float network=ports*(.036+smoothstep(.48,.75,grid)*.32+streets*3.6+road);
    color+=vec3(1.,.452,.116)*network*(1.-day)*(1.-.91*cloud)*fine;
    // Colder scattered light on the unlit limb, amber at sunrise.
    vec3 air=mix(vec3(.014,.116,.31),vec3(.88,.244,.041),dusk);
    return color+air*(.032+1.6*edge)*(.17+.83*dusk)*uPlasma.x;
}

vec3 moonAtmosphere(vec3 n,vec3 sun,float height,float pixel) {
    float warm=smoothstep(-.32,.48,dot(n,sun));
    float w=.004+.63*pixel;
    float shell=exp(-abs(height)/w)*(.004/w);
    float haze=exp(-abs(height)*48.);
    vec3 blue=vec3(.017,.147,.45);
    vec3 light=mix(blue,vec3(1.43,.501,.116),warm);
    return (light*(1.9*shell+.21*haze)+blue*haze*.29)*(.26+1.6*warm)*uPlasma.x;
}
