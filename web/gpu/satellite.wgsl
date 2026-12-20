// Distance along the ray, impact parameter and entry. Compute in
// satellite radii to preserve the illuminated edge at grazing angles.
fn moonHit(eye:vec3f,ray:vec3f) -> vec3f {
    let d=(g.satellite.xyz-eye)/max(.01,g.satellite.w);
    let z=dot(d,ray);
    let b=length(z*ray-d);
    let entry=(z-sqrt(max(0.,1.-b*b)))*g.satellite.w;
    return vec3f(z,b,select(-1.,entry,b<=1.));
}
// A rocky, inhabited ocean world. Geometry, atmosphere and the history
// pass share the same ray interval. Distances below are in moon radii.
fn moonSurface(n:vec3f,sun:vec3f,ray:vec3f,pixelWidth:f32,clock:f32) -> vec3f {
    let cosine=max(0.0,dot(n,-ray));
    let path=pixelWidth/max(.12,cosine);
    let nl=dot(n,sun);
    let day=smoothstep(-.16,.22,nl);
    let dusk=smoothstep(-.42,.15,nl);
    let edge=pow(1.0-cosine,3.0);
    let warp=vec3f(fieldFractal(n*3.1),fieldFractal(n*3.5+7.0),fieldFractal(n*3.9-4.0));
    let p=n+.29*(warp-.5);
    let mass=fieldFractal(p*5.7+11.0);
    let hills=fieldFractal(n*25.0+warp*2.7+mass);
    let fine=1.0-smoothstep(.004,.016,path);
    let relief=fieldFractal(p*94.0+hills*2.7);
    let elevation=mass+.29*(hills-.5)+.095*(relief-.5)*fine;
    let land=smoothstep(.454-.92*path,.472+.92*path,elevation);
    let ridge=smoothstep(.27,.75,hills+.36*(relief-.5)*fine);
    let coast=exp(-35.0*abs(elevation-.495));
    let ocean=vec3f(.008,.045,.086)+vec3f(.018,.087,.095)*coast;
    let rock=mix(vec3f(.048,.067,.077),vec3f(.41,.333,.261),ridge*ridge);
    let bed=mix(ocean,rock,land);
    // Offset a second cloud sample towards the light for relief near
    // the terminator. All displacement uses the spherical normal.
    let wind=n+vec3f(clock*.0024,0.0,0.0);
    let weather=wind*8.6+warp*2.2+fieldFractal(wind*4.0);
    let curl=fieldFractal(weather);
    let shade=fieldFractal(weather+sun*.14);
    let wisps=fieldFractal(wind*54.0+warp*4.0+curl*2.1);
    let cloud=smoothstep(.46,.78,curl+.30*(wisps-.49)*fine);
    let bevel=saturate(.51+3.1*(curl-shade));
    let veil=mix(vec3f(.20,.29,.41),vec3f(.86,.95,1.0),bevel);
    let albedo=mix(bed,veil,cloud);
    var color=albedo*(vec3f(.025,.055,.107)+vec3f(3.9,1.94,.76)*day*max(0.0,nl+.094)*g.plasma.x);
    let glint=pow(max(0.0,dot(reflect(ray,n),sun)),45.0);
    color+=vec3f(3.1,1.78,.77)*glint*(1.0-land)*(1.0-cloud)*day*g.plasma.x;
    // Dense knots along coastlines with broken, much thinner routes
    // feeding the inland basins. Filter the smallest lamps into a haze.
    let town=fieldFractal(p*47.0+warp);
    let grid=fieldNoise(spinBasis*n*379.0+warp*7.0+relief*1.3);
    let grit=mix(.44,fieldNoise(spinBasis*(spinBasis*n)*1264.0+3.7*warp),1.0-smoothstep(.00047,.0037,path));
    let ports=smoothstep(.41,.68,town)*(coast+.19*ridge)*land;
    let streets=smoothstep(.56,.81,.56*grid+.44*grit);
    let road=exp(-112.0*abs(town-.57))*.085;
    let network=ports*(.036+smoothstep(.48,.75,grid)*.32+streets*3.6+road);
    color+=vec3f(1.0,.452,.116)*network*(1.0-day)*(1.0-.91*cloud)*fine;
    // Colder scattered light on the unlit limb, amber at sunrise.
    let air=mix(vec3f(.014,.116,.31),vec3f(.88,.244,.041),dusk);
    return color+air*(.032+1.6*edge)*(.17+.83*dusk)*g.plasma.x;
}

fn moonAtmosphere(n:vec3f,sun:vec3f,height:f32,pixelWidth:f32) -> vec3f {
    let warm=smoothstep(-.32,.48,dot(n,sun));
    let w=.004+.63*pixelWidth;
    let shell=exp(-abs(height)/w)*(.004/w);
    let haze=exp(-abs(height)*48.0);
    let blue=vec3f(.017,.147,.45);
    let light=mix(blue,vec3f(1.43,.501,.116),warm);
    return (light*(1.9*shell+.21*haze)+blue*haze*.29)*(.26+1.6*warm)*g.plasma.x;
}
