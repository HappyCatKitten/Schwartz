// A finite cloud volume above the ocean. The same 4096 m horizontal
// period as the weather controller keeps all octaves coherent at wrap.
fn stormHash(n: vec4u) -> vec4f {
    var h: vec4u = (n^(n>>vec4u(15u)))*vec4u(0xa511e9b3u);
    h = (h^(h>>vec4u(16u)))*vec4u(0x63d83595u);
    return vec4f((h^(h>>vec4u(13u)))&vec4u(65535u))*(1.0/65535.0);
}
fn stormNoise(p: vec3f, wrap: u32) -> f32 {
    let a: vec3u = vec3u(vec3i(floor(p)))&vec3u(wrap);
    let b: vec3u = (a+vec3u(1u))&vec3u(wrap);
    let f: vec3f = fract(p);
    let s: vec3f = f*f*(3.0-2.0*f);
    let xy: vec4u = vec4u(a.x,b.x,a.x,b.x)*vec4u(0x6cb06555u)
                      +vec4u(a.y,a.y,b.y,b.y)*vec4u(0x967a889bu);
    let l: vec4f = stormHash(xy+vec4u(0xaf9137d5u*a.z));
    let r: vec4f = stormHash(xy+vec4u(0xaf9137d5u*b.z));
    let z: vec4f = mix(l,r,s.z);
    let y: vec2f = mix(z.xy,z.zw,s.y);
    return mix(y.x,y.y,s.x);
}
fn stormStrength() -> f32 {
    return smoothstep(0.52,0.96,g.weather.z)*(0.82+0.18*g.weather.x);
}
fn stormVisibility() -> f32 {
    return 1.0-0.91*stormStrength();
}
fn stormCoord(p: vec2f, h: f32) -> vec3f {
    let q: vec2f = (p-g.weatherFlow.xy)/512.0;
    return vec3f(q.x+q.y+0.39*h+1.448,1.29*h+4.372,q.y-q.x-0.25*h+3.173);
}
fn stormBody(q: vec3f) -> f32 {
    return 0.65*stormNoise(q,7u)+0.35*stormNoise(q*2.0+vec3f(2.31,1.3,5.51),15u);
}
fn stormProfile(h: f32) -> f32 {
    let cap: f32 = max(0.0,h-0.12);
    return 0.734-0.387*g.weather.z+0.51*cap*cap+0.235*(1.0-smoothstep(0.0,0.23,h));
}
fn stormShadow(p: vec3f) -> f32 {
    if (g.weather.z<=0.0 || g.sun.w<=0.0 || g.sun.y<=0.01) {return 1.0;}
    let front: f32 = stormStrength();
    let height: f32 = g.lake.x+326.0+42.0*front;
    let xz: vec2f = p.xz+g.sun.xz*((height-p.y)/max(0.07,g.sun.y));
    let layer: f32 = stormBody(stormCoord(xz,0.23))-stormProfile(0.23);
    let cover: f32 = smoothstep(-0.09,0.11,layer)*smoothstep(0.0,0.22,g.weather.z);
    let fade: f32 = smoothstep(0.01,0.13,g.sun.y)*(1.0-smoothstep(height-100.0,height,p.y));
    return 1.0-fade*(0.66*cover+0.27*front);
}
fn weatherShadow(p: vec3f) -> f32 {
    return stormShadow(p);
}

// The player explicitly supplies phase and bearing, including when seeking.
// An initial discharge, a weaker return stroke and a long diffuse tail.
fn stormFlash() -> vec3f {
    if (g.weatherFlow.w==0.0) {return vec3f(0.0);}
    let code: u32 = u32(g.weatherFlow.w);
    let age: f32 = f32((code>>12u)&127u)*0.01;
    let intensity: f32 = f32(code>>19u)/31.0;
    let peak: f32 = smoothstep(0.0,0.035,age)*exp(-12.0*max(0.0,age-0.04));
    let echo: f32 = smoothstep(0.155,0.19,age)*exp(-7.3*max(0.0,age-0.192));
    let tail: f32 = smoothstep(0.0,0.14,age)*exp(-3.2*age)*(1.0-smoothstep(0.72,1.18,age));
    return vec3f(0.42,0.66,1.0)*intensity*(peak+0.62*echo+0.19*tail);
}
fn stormHeading() -> vec2f {
    let angle: f32 = f32(u32(g.weatherFlow.w)&4095u)*(6.28318530718/4096.0);
    return vec2f(sin(angle),-cos(angle));
}
fn stormJag(t: f32) -> f32 {
    let a: vec2f = fract((vec2f(0.0,1.0)+floor(t))*0.13153);
    let h: vec2f = fract(a*(a+33.217)*(1.0+a));
    return mix(h.x,h.y,fract(t))-0.5;
}
fn stormTrack(t: f32, seed: f32) -> f32 {
    return 0.053*stormJag(4.0*t+seed)+0.027*stormJag(12.0*t-seed)+
           0.012*stormJag(31.0*t+seed)+0.0058*stormJag(72.0*t-seed);
}
fn stormLine(x: f32, width: f32) -> f32 {
    let distance: f32 = abs(x);
    return 15.0*exp(-distance/width)+0.75*exp(-distance*103.0)+0.09*exp(-distance*16.0);
}
fn stormBranch(pos: vec2f, start: f32, dir: f32, span: f32, seed: f32, width: f32) -> f32 {
    let t: f32 = (start-pos.y)/span;
    if (t<0.0 || t>1.0) {return 0.0;}
    let foot: f32 = stormTrack(start,seed);
    let bend: f32 = stormTrack(start+0.68*t,seed)-foot;
    let x: f32 = pos.x-foot-t*dir-0.55*bend;
    return (1.0-smoothstep(0.18,1.0,t))*stormLine(x,width*0.64);
}
fn stormBolt(ray: vec3f, lod: f32, flash: vec3f) -> vec3f {
    if (flash.z<0.008 || ray.y<0.0 || ray.y>0.42 || lod>3.5) {return vec3f(0.0);}
    let axis: vec2f = stormHeading();
    let front: f32 = dot(ray.xz,axis);
    if (front<0.88) {return vec3f(0.0);}
    let x: f32 = dot(ray.xz,vec2f(-axis.y,axis.x))/front;
    let h: f32 = (ray.y/front+(g.eye.y-g.lake.x)/1170.0)/0.273;
    if (abs(x)>0.26 || h>1.43) {return vec3f(0.0);}
    let seed: f32 = 8.19+f32(u32(g.weatherFlow.w)&511u)*0.03419;
    let p: vec2f = vec2f(x-0.018*(h-0.5),h);
    let blur: f32 = smoothstep(0.15,2.4,lod);
    let width: f32 = clamp(1.12*g.size.w,0.00074,0.003)+0.006*blur;
    var arc: f32 = stormLine(p.x-stormTrack(h,seed),width);
    if (lod<1.5 && g.options.x>=1.0) {
        arc += 0.54*stormBranch(p,0.89,-0.119,0.44,seed,width);
        arc += 0.41*stormBranch(p,0.74,0.143,0.55,seed,width);
        arc += 0.65*stormBranch(p,0.53,-0.061,0.39,seed,width);
        arc += 0.32*stormBranch(p,0.29,0.044,0.24,seed,width);
    }
    let veil: f32 = 1.0-smoothstep(0.64,1.35,h);
    return flash*vec3f(1.66,1.21,1.0)*arc*veil*(1.0-0.73*blur)*smoothstep(0.0,0.13,flash.z);
}
fn stormAmbient(hemi: vec3f, up: f32) -> vec3f {
    return hemi*mix(vec3f(1.0),vec3f(0.24,0.32,0.42),stormStrength())+stormFlash()*(0.13+0.54*up);
}
fn stormFog(ray: vec3f) -> vec3f {
    let day: f32 = smoothstep(-0.18,0.17,g.sun.y);
    let mu: f32 = saturate(dot(ray,g.sun.xyz));
    let haze: vec3f = mix(vec3f(0.455,0.616,0.784),vec3f(0.91,0.884,0.84),mu*mu)+
                      g.sunlight.rgb*0.41*pow(mu,13.0);
    let marine: vec3f = mix(haze,vec3f(0.088,0.134,0.172)*(0.83+0.68*mu),stormStrength());
    let tint: vec3f = mix(vec3f(0.019,0.042,0.087),vec3f(1.0),day);
    return marine*g.air.z*g.sky.w*tint+0.26*stormFlash();
}

// Integrate lit opacity front to back. Smaller near steps resolve the
// broken underside while larger steps in the distance merge into haze.
fn weatherSky(sky: vec3f, ray: vec3f, lod: f32) -> vec3f {
    if (g.weather.z<=0.0 && g.weatherFlow.w==0.0) {return sky;}
    let front: f32 = stormStrength();
    let day: f32 = smoothstep(-0.16,0.12,g.sun.y);
    let mu: f32 = saturate(dot(ray,g.sun.xyz));
    let flash: vec3f = stormFlash();
    var cloudFlash: vec3f = vec3f(0.0);
    if (flash.z>0.0) {
        let axis: vec2f = stormHeading();
        let centre: vec3f = vec3f(axis.x,0.32,axis.y)*0.952424;
        let off: f32 = max(0.0,1.0-dot(ray,centre));
        cloudFlash = flash*(0.20+0.92*exp(-10.0*off)+3.6*exp(-65.0*off));
    }
    let bolt: vec3f = stormBolt(ray,lod,flash);
    let clear: vec3f = sky*mix(mix(vec3f(1.0),vec3f(0.43,0.77,1.06),smoothstep(0.0,0.35,g.weather.z)),vec3f(0.052,0.096,0.134),front)+cloudFlash;
    let low: f32 = g.lake.x+mix(235.0,163.0,front);
    let depth: f32 = mix(395.0,904.0,front);
    let entry: f32 = max(8.0,(low-g.eye.y)/max(ray.y,0.001));
    let exit: f32 = min(7750.0,(low+depth-g.eye.y)/max(ray.y,0.001));
    let horizon: vec3f = stormFog(ray);
    let fade: f32 = smoothstep(0.016,0.072,ray.y);
    let extent: f32 = smoothstep(0.0,0.18,g.weather.z);
    let backdrop: vec3f = mix(clear,horizon,(1.0-fade)*extent);
    if (entry>=exit || ray.y<=0.016 || lod>5.6) {return backdrop+bolt;}
    let reflected: bool = lod>=1.5;
    let sharp: bool = !reflected && g.options.x>=2.0;
    var count: i32 = 5+3*i32(g.options.x);
    if (g.options.x>2.0) {count=15;}
    if (reflected) {count=3+i32(g.options.x);}
    // A fixed set of concentric shells. Starting at a fixed cloud altitude
    // would resample the same density at adjacent elevations, leaving
    // horizontal bands at low angles.
    let nearHeight: f32 = max(depth*0.13,low-g.eye.y);
    let span: f32 = max(2.0,1.0+depth/nearHeight);
    let spacing: f32 = log2(span)/f32(count-1);
    let ratio: f32 = exp2(spacing);
    let first: f32 = floor(log2(entry/nearHeight)/spacing);
    var next: f32 = nearHeight*exp2(first*spacing);
    let fill: vec3f = mix(vec3f(0.235,0.355,0.57),vec3f(0.032,0.055,0.092),front)*
                      mix(vec3f(0.022,0.053,0.104),vec3f(1.0),day);
    let phase: f32 = 0.32+0.69*pow(mu,5.0)+2.8*pow(mu,27.0)+4.8*pow(mu,128.0);
    let key: vec3f = g.sunlight.rgb*g.sun.w*phase*(0.51-0.34*front);
    let startLight: vec3f = vec3f(g.sun.x+g.sun.z,0.0,g.sun.z-g.sun.x)/512.0;
    let lightStep: f32 = max(0.0,g.sun.y)/depth;
    let toLight: vec3f = startLight+vec3f(0.39,1.29,-0.25)*lightStep;
    var trans: f32 = 1.0;
    var color: vec3f = vec3f(0.0);
    for (var i: i32=0; i<15; i++) {
        if (i>=count || trans<0.019) {break;}
        let minT: f32 = max(next,entry);
        next *= ratio;
        let maxT: f32 = min(next,exit);
        if (minT>=maxT) {break;}
        let width: f32 = maxT-minT;
        let distance: f32 = 0.5*(minT+maxT);
        let p: vec3f = g.eye.xyz+distance*ray;
        let height: f32 = (p.y-low)/depth;
        let q: vec3f = stormCoord(p.xz,height);
        let profile: f32 = stormProfile(height);
        let mass: f32 = stormBody(q);
        var density: f32 = mass-profile;
        if (density< -0.204) {continue;}
        if (!reflected) {
            density += 0.24*(stormNoise(4.0*q+vec3f(1.3,9.0,4.7),31u)-0.5);
            if (sharp) {
                density += 0.129*(stormNoise(8.0*q+vec3f(4.9,10.3,0.1),63u)-0.5);
                density += 0.089*(stormNoise(16.0*q,127u)-0.5);
                if (g.options.x>2.0 && distance<2350.0) {
                    density += 0.054*(stormNoise(32.0*q.yzx+vec3f(2.8,9.3,1.0),255u)-0.5);
                }
            }
        }
        let d: f32 = smoothstep(-0.024,0.215,density)*extent*smoothstep(0.0,0.08,height);
        if (d<0.001) {continue;}
        let alpha: f32 = 1.0-exp(-d*width*(0.018+0.008*front));
        var shadow: f32 = max(0.0,(mass-profile)*4.0);
        if (!reflected && g.sun.w>0.0) {
            shadow = max(0.0,stormBody(q+toLight*83.0)-stormProfile(height+lightStep*83.0))*4.6;
            if (g.options.x>2.0) {
                shadow += max(0.0,stormNoise(q+toLight*218.0,7u)-stormProfile(height+lightStep*218.0))*3.1;
            }
        }
        let beam: f32 = exp(-1.65*shadow-0.72*d);
        let bounce: f32 = 0.59+height*0.93+(1.0-d)*0.40;
        let light: vec3f = fill*bounce+beam*key+cloudFlash*(0.36+1.21*(1.0-d));
        let haze: f32 = 1.0-exp(-distance*(0.00018+0.00011*front));
        let source: vec3f = mix(light*g.sky.w,horizon,haze);
        color += trans*alpha*source;
        trans *= 1.0-alpha;
    }
    let result: vec3f = color+trans*clear+bolt;
    let mist: f32 = smoothstep(0.18,0.77,g.weather.w)*(1.0-0.65*g.weather.x);
    let veil: f32 = mist*extent*exp(-0.74*max(0.0,ray.y));
    let wet: vec3f = mix(result,horizon,veil);
    return mix(backdrop+bolt,wet,fade*(1.0-smoothstep(3.0,5.6,lod)));
}
