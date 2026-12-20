// Polar twilight for the flight course. Evaluate this in direction space
// for the main camera, water reflection and roughness-dependent metal lobes.
fn polarHaze(ray: vec3f) -> vec3f {
    let dusk = fifthPower(saturate(dot(ray.xz,g.sun.xz)));
    return vec3f(0.055,0.102,0.184)+dusk*vec3f(0.121,0.051,0.036);
}
fn polarStars(ray: vec3f) -> vec3f {
    // Stereographic projection has no longitude seam at the pole.
    let p = ray.xz*(115.0/(1.0+ray.y));
    let id = floor(p);
    let seed = vec2f(hash2D(id),hash2D(id+134.2));
    let q = fract(p)-(0.17+0.66*seed);
    let k = hash2D(id-55.6);
    let flare = pow(k,19.0);
    let width = (0.038+0.027*flare)/(1.0+ray.y);
    let d2 = dot(q,q)/square(width);
    let power = square(k)*(0.18+4.0*flare);
    let light = power*(exp(-d2)+flare*0.047*exp(-0.15*d2));
    let tint = mix(vec3f(0.51,0.74,1),vec3f(1,0.87,0.65),seed.y);
    return tint*light*smoothstep(0.12,0.37,ray.y);
}
fn polarMoon(ray: vec3f, lod: f32) -> vec3f {
    let pole = normalize(vec3f(-0.66,0.431,-0.699));
    let glow = dot(ray,pole);
    var light = vec3f(0.11,0.16,0.29)*exp((glow-1.0)*156.0);
    let right = normalize(cross(pole,vec3f(0,1,0)));
    let up = cross(right,pole);
    let xy = vec2f(dot(ray,right),dot(ray,up))/0.025;
    let radius = length(xy);
    if glow>0.9 && radius<1.15 {
        let z = sqrt(max(0.0,1.0-square(radius)));
        let phase = saturate(dot(vec3f(xy,z),vec3f(0.81,-0.65,-0.076)));
        let edge = 0.035+0.05*lod;
        let face = 1.0-smoothstep(1.0-edge,1.0+edge,radius);
        let seas = 0.53*valueNoise(xy*2.9)+0.32*valueNoise(xy*7.8)+0.15*valueNoise(xy*25.2);
        light += vec3f(1,0.94,0.77)*face*(0.133+4.3*sqrt(phase))*
            (0.49+0.76*smoothstep(0.38,0.65,seas));
    }
    return light;
}
fn polarCurtain(az: f32, y: f32, layer: f32, t: f32, lod: f32) -> vec3f {
    let field = 0.44*sin(az+0.12)-0.02;
    let x = az+0.43*layer+field*y+0.07*sin(3.0*az+t);
    let phi = 3.0*x+0.68*sin(5.0*x-t)+1.4*layer+t;
    let u = x+0.044*sin(9.0*x+1.28*sin(phi))+0.019*sin(21.0*x+2.5*sin(phi)+t);
    let dir = vec2f(cos(u),sin(u));
    let waves = valueNoise(dir*6.1+t*0.35);
    let tendrils = valueNoise(dir*23.0+t*0.22);
    let rim = 0.32+0.136*layer+0.091*sin(4.0*u-1.19+t*0.4)+
        0.04*sin(8.0*u+2.3*layer+t)+0.067*(waves-0.5)+0.015*tendrils;
    let h = y-rim;
    let width = 0.127+0.139*waves;
    let edge = 0.023+0.018*lod;
    let band = smoothstep(-edge,1.7*edge,h)*exp(-max(0.0,h)/width*1.92);
    let haze = exp(-abs(h)*9.0);
    var detail = 0.47+0.78*(0.67*tendrils+0.33*waves);
    if lod<1.0 && h> -0.07 && g.options.x>0.0 {
        let lines = 0.52*valueNoise(dir*153.0+t*0.93)+0.32*valueNoise(dir*276.0+t*1.42)+
            0.16*valueNoise(dir*660.0+t*1.27);
        detail *= 0.55+1.51*square(lines);
    }
    let strength = saturate(0.2+0.55*sin(3.0*u+1.7*layer+t*0.68)+
        0.67*waves+0.19*cos(13.0*u-t*0.29));
    let low = mix(vec3f(0.028,0.79,0.398),vec3f(0.022,0.47,0.52),layer);
    let high = vec3f(0.485,0.087,0.69);
    let color = mix(low,high,smoothstep(0.022,width*1.17,h));
    return (0.094+0.88*strength)*(color*band*detail+mix(low,high,0.42)*0.17*haze);
}
fn polarSky(ray: vec3f, lod: f32) -> vec3f {
    let y = max(ray.y,0.0);
    let dusk = pow(saturate(dot(ray.xz,g.sun.xz)),7.0);
    let horizon = vec3f(0.138,0.252,0.397)+dusk*vec3f(0.73,0.22,0.084);
    var sky = vec3f(0.0047,0.0105,0.039)+horizon*exp(-7.3*y);
    sky += vec3f(0.158,0.046,0.061)*exp(-square((y-0.158)/0.101));
    if y>0.06 && lod<4.0 {
        var az = 0.0;
        if y<0.995 { az=atan2(ray.x,-ray.z); }
        let t = 0.061*g.eye.w+1.55;
        var curtains = polarCurtain(az,y,0.0,t,lod)+0.74*polarCurtain(az,y,1.0,t*0.68,lod);
        if lod<1.0 && g.options.x>=2.0 {
            curtains += 0.30*polarCurtain(az,y,1.43,3.8-0.39*t,lod);
        }
        sky += curtains*(1.0-smoothstep(0.75,0.995,y))*smoothstep(0.06,0.2,y)*
            (1.0-smoothstep(1.0,4.0,lod));
        if lod<0.5 {
            sky += polarStars(ray);
            let q = ray.xy*vec2f(5,11)+ray.z;
            let dust = 0.42*valueNoise(q)+0.3*valueNoise(q*2.7+4.2)+
                0.16*valueNoise(q*6.2)+0.12*valueNoise(q*19.7);
            let galaxy = exp(-square((dot(ray,vec3f(-0.52,0.78,0.31))-0.12)*8.0));
            sky += vec3f(0.052,0.057,0.091)*galaxy*smoothstep(0.24,0.82,dust);
        }
        sky += polarMoon(ray,lod);
    }
    return sky;
}
