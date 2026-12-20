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
    let cosine=saturate(dot(n,-ray));
    let path=pixelWidth/max(0.12,cosine);
    let nl=dot(n,sun);
    let day=smoothstep(-0.175,0.205,nl);
    let dusk=smoothstep(-0.39,0.12,nl);
    let edge=square(square(1.0-cosine));
    let fine=1.0-smoothstep(0.004,0.016,path);
    let detail=1.0-smoothstep(0.0008,0.0046,path);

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

    // Rotate the air about the local storm axis. Shear falls off with
    // distance, winding the outer cloud deck into broken spiral bands.
    let pole=safeUnit(vec3f(-0.064,0.901,0.43));
    let storm=length(n-pole);
    let falloff=exp(-square(storm*4.68));
    let spin=exp(-7.7*storm)*(5.02+0.38*sin(0.13*clock));
    let wind=n*cos(spin)+cross(pole,n)*sin(spin)+pole*(dot(pole,n)*(1.0-cos(spin)));
    let flow=wind+vec3f(clock*0.0024,0.0,0.0);
    let cells=vec3f(fieldNoise(n*41.0),fieldNoise(n*51.0+11.0),fieldNoise(n*57.0+3.0))-0.5;
    let weather=flow*9.6+warp*1.72+fieldFractal(flow*4.2)+cells*0.23;
    let curl=fieldFractal(weather);
    let shade=fieldFractal(weather+sun*0.16);
    let wisps=fieldFractal(flow*59.0+warp*3.8+curl*2.2);
    let billows=fieldNoise(flow*213.0+wisps*2.4);
    let eddies=(wisps-0.49)*fine+0.48*(billows-0.5)*detail;
    let radius=storm+dot(cells,vec3f(0.006,0.009,0.006));
    let wall=exp(-square((radius-0.031)*56.0));
    let across=wind-pole*dot(wind,pole);
    let arm=dot(across,vec3f(0.943,0.217,-0.265))/max(0.018,length(across));
    let spiral=smoothstep(0.22,0.96,abs(arm)+0.26*eddies);
    let vortex=falloff*(0.081+0.166*spiral+0.042*arm)+0.22*wall;
    let coverage=curl+0.34*eddies+vortex+0.019;
    let eyeWall=smoothstep(0.008,0.021+0.004*eddies,radius);
    let cloud=smoothstep(0.49,0.783,coverage)*eyeWall;
    // Small convection towers catch the blue sky light. A second,
    // higher veil softens the boundary between the storm and the sea.
    let tops=fieldNoise(n*157.0+weather+wisps*1.7);
    let billowLight=0.65*(tops-0.5)*fine+1.6*eddies;
    let bevel=saturate(0.53+3.1*(curl-shade)+billowLight+0.21*wall);
    let shadow=1.0-0.56*smoothstep(0.49,0.71,shade+0.48*vortex)*eyeWall;
    let veil=mix(vec3f(0.077,0.126,0.225),vec3f(0.89,0.97,1.0),bevel);
    let ambient=vec3f(0.114,0.171,0.264)*(0.68+0.69*max(0.0,dot(n,vec3f(-0.8,0.56,-0.21))));
    let key=vec3f(3.9,1.93,0.74)*day*max(0.0,nl+0.086)*g.plasma.x;
    let vapor=smoothstep(0.43,0.64,coverage)*eyeWall;
    let albedo=mix(bed*shadow,veil,cloud)+vec3f(0.095,0.17,0.25)*vapor*(1.0-cloud);
    var color=albedo*(ambient+key);
    let glint=pow(saturate(dot(reflect(ray,n),sun)),51.0);
    color+=vec3f(2.9,1.67,0.68)*glint*(1.0-land)*(1.0-cloud)*day*g.plasma.x;
    color+=vec3f(0.005,0.014,0.026)*(1.0-cloud)*(1.0-land)*(0.52+0.75*coast);

    // The port cities follow the shelf. Two warped families of contour
    // lines form their trunk routes. Integrate their widths at the limb.
    let town=fieldFractal(p*39.0+warp);
    let basin=smoothstep(0.38,0.73,town);
    let ports=(0.032+0.968*basin)*(coast+0.221*(1.0-ice)*ridge)*land;
    let grid=fieldFractal(spinBasis*n*146.0+warp*5.0+relief*0.7);
    let grit=fieldNoise(spinBasis*(spinBasis*n)*427.0+3.7*warp);
    let lamps=mix(0.47,grid,fine)+0.51*(grit-0.5)*detail;
    let blocks=smoothstep(0.491,0.85,lamps);
    let mainRoad=fieldNoise(n*24.0+warp*2.1);
    let sideRoad=fieldNoise(spinBasis*n*42.0+warp*2.7+town*0.55);
    let width=0.012+12.0*path;
    let artery=exp(-abs(mainRoad-0.48)/width)*(0.012/width);
    let lane=exp(-abs(sideRoad-0.54)/width)*(0.012/width);
    let roads=(artery+0.6*lane)*(0.38+0.62*blocks);
    let lights=ports*(0.049+3.62*roads+2.17*blocks*blocks);
    let hubs=ports*ports*square(blocks+roads);
    let cities=vec3f(1.0,0.381,0.074)*lights+vec3f(0.91,0.97,0.99)*hubs;
    // Merge unresolved lights into a dim pool at oblique angles.
    let resolved=1.0-smoothstep(0.0011,0.0055,path);
    let pool=vec3f(0.188,0.071,0.016)*ports;
    color+=mix(pool,cities/(1.0+0.82*lights),0.42+0.58*resolved)*(1.0-day)*(1.0-0.92*cloud)*fine;

    // A long view through the lower atmosphere attenuates surface
    // contrast before the blue airglow and amber sunrise are added.
    let haze=exp(-cosine*3.82);
    let air=mix(vec3f(0.018,0.19,0.598),vec3f(1.0,0.297,0.055),dusk);
    return color*(1.0-0.67*haze)+air*(0.014+0.51*haze+1.1*edge)*(0.17+0.83*dusk)*g.plasma.x;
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
