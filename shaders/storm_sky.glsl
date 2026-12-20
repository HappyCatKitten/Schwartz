// A finite cloud volume above the ocean. The same 4096 m horizontal
// period as the weather controller keeps all octaves coherent at wrap.
vec4 stormHash(uvec4 n) {
    uvec4 h = (n^(n>>uvec4(15u)))*uvec4(0xa511e9b3u);
    h = (h^(h>>uvec4(16u)))*uvec4(0x63d83595u);
    return vec4((h^(h>>uvec4(13u)))&uvec4(65535u))*(1.0/65535.0);
}
float stormNoise(vec3 p, uint wrap) {
    uvec3 a = uvec3(ivec3(floor(p)))&uvec3(wrap);
    uvec3 b = (a+uvec3(1u))&uvec3(wrap);
    vec3 f = fract(p);
    vec3 s = f*f*(3.0-2.0*f);
    uvec4 xy = uvec4(a.x,b.x,a.x,b.x)*uvec4(0x6cb06555u)
                      +uvec4(a.y,a.y,b.y,b.y)*uvec4(0x967a889bu);
    vec4 l = stormHash(xy+uvec4(0xaf9137d5u*a.z));
    vec4 r = stormHash(xy+uvec4(0xaf9137d5u*b.z));
    vec4 z = mix(l,r,s.z);
    vec2 y = mix(z.xy,z.zw,s.y);
    return mix(y.x,y.y,s.x);
}
float stormStrength() {
    return smoothstep(0.52,0.96,uWeather.z)*(0.82+0.18*uWeather.x);
}
float stormVisibility() {
    return 1.0-0.91*stormStrength();
}
vec3 stormCoord(vec2 p, float h) {
    vec2 q = (p-uWeatherFlow.xy)/512.0;
    return vec3(q.x+q.y+0.39*h+1.448,1.29*h+4.372,q.y-q.x-0.25*h+3.173);
}
float stormBody(vec3 q) {
    return 0.65*stormNoise(q,7u)+0.35*stormNoise(q*2.0+vec3(2.31,1.3,5.51),15u);
}
float stormProfile(float h) {
    float cap = max(0.0,h-0.12);
    return 0.734-0.387*uWeather.z+0.51*cap*cap+0.235*(1.0-smoothstep(0.0,0.23,h));
}
float stormShadow(vec3 p) {
    if (uWeather.z<=0.0 || uSun.w<=0.0 || uSun.y<=0.01) {return 1.0;}
    float front = stormStrength();
    float height = uLake.x+326.0+42.0*front;
    vec2 xz = p.xz+uSun.xz*((height-p.y)/max(0.07,uSun.y));
    float layer = stormBody(stormCoord(xz,0.23))-stormProfile(0.23);
    float cover = smoothstep(-0.09,0.11,layer)*smoothstep(0.0,0.22,uWeather.z);
    float fade = smoothstep(0.01,0.13,uSun.y)*(1.0-smoothstep(height-100.0,height,p.y));
    return 1.0-fade*(0.66*cover+0.27*front);
}
float weatherShadow(vec3 p) {
    return stormShadow(p);
}

// The player explicitly supplies phase and bearing, including when seeking.
// An initial discharge, a weaker return stroke and a long diffuse tail.
vec3 stormFlash() {
    if (uWeatherFlow.w==0.0) {return vec3(0.0);}
    uint code = uint(uWeatherFlow.w);
    float age = float((code>>12u)&127u)*0.01;
    float intensity = float(code>>19u)/31.0;
    float peak = smoothstep(0.0,0.035,age)*exp(-12.0*max(0.0,age-0.04));
    float echo = smoothstep(0.155,0.19,age)*exp(-7.3*max(0.0,age-0.192));
    float tail = smoothstep(0.0,0.14,age)*exp(-3.2*age)*(1.0-smoothstep(0.72,1.18,age));
    return vec3(0.42,0.66,1.0)*intensity*(peak+0.62*echo+0.19*tail);
}
vec2 stormHeading() {
    float angle = float(uint(uWeatherFlow.w)&4095u)*(6.28318530718/4096.0);
    return vec2(sin(angle),-cos(angle));
}
float stormJag(float t) {
    vec2 a = fract((vec2(0.0,1.0)+floor(t))*0.13153);
    vec2 h = fract(a*(a+33.217)*(1.0+a));
    return mix(h.x,h.y,fract(t))-0.5;
}
float stormTrack(float t, float seed) {
    return 0.053*stormJag(4.0*t+seed)+0.027*stormJag(12.0*t-seed)+
           0.012*stormJag(31.0*t+seed)+0.0058*stormJag(72.0*t-seed);
}
float stormLine(float x, float width) {
    float distance = abs(x);
    return 15.0*exp(-distance/width)+0.75*exp(-distance*103.0)+0.09*exp(-distance*16.0);
}
float stormBranch(vec2 pos, float start, float dir, float span, float seed, float width) {
    float t = (start-pos.y)/span;
    if (t<0.0 || t>1.0) {return 0.0;}
    float foot = stormTrack(start,seed);
    float bend = stormTrack(start+0.68*t,seed)-foot;
    float x = pos.x-foot-t*dir-0.55*bend;
    return (1.0-smoothstep(0.18,1.0,t))*stormLine(x,width*0.64);
}
vec3 stormBolt(vec3 ray, float lod, vec3 flash) {
    if (flash.z<0.008 || ray.y<0.0 || ray.y>0.42 || lod>3.5) {return vec3(0.0);}
    vec2 axis = stormHeading();
    float front = dot(ray.xz,axis);
    if (front<0.88) {return vec3(0.0);}
    float x = dot(ray.xz,vec2(-axis.y,axis.x))/front;
    float h = (ray.y/front+(uEye.y-uLake.x)/1170.0)/0.273;
    if (abs(x)>0.26 || h>1.43) {return vec3(0.0);}
    float seed = 8.19+float(uint(uWeatherFlow.w)&511u)*0.03419;
    vec2 p = vec2(x-0.018*(h-0.5),h);
    float blur = smoothstep(0.15,2.4,lod);
    float width = clamp(1.12*uSize.w,0.00074,0.003)+0.006*blur;
    float arc = stormLine(p.x-stormTrack(h,seed),width);
    if (lod<1.5 && uOptions.x>=1.0) {
        arc += 0.54*stormBranch(p,0.89,-0.119,0.44,seed,width);
        arc += 0.41*stormBranch(p,0.74,0.143,0.55,seed,width);
        arc += 0.65*stormBranch(p,0.53,-0.061,0.39,seed,width);
        arc += 0.32*stormBranch(p,0.29,0.044,0.24,seed,width);
    }
    float veil = 1.0-smoothstep(0.64,1.35,h);
    return flash*vec3(1.66,1.21,1.0)*arc*veil*(1.0-0.73*blur)*smoothstep(0.0,0.13,flash.z);
}
vec3 stormAmbient(vec3 hemi, float up) {
    return hemi*mix(vec3(1.0),vec3(0.24,0.32,0.42),stormStrength())+stormFlash()*(0.13+0.54*up);
}
vec3 stormFog(vec3 ray) {
    float day = smoothstep(-0.18,0.17,uSun.y);
    float mu = sat(dot(ray,uSun.xyz));
    vec3 haze = mix(vec3(0.455,0.616,0.784),vec3(0.91,0.884,0.84),mu*mu)+
                      uSunColor.rgb*0.41*pow(mu,13.0);
    vec3 marine = mix(haze,vec3(0.088,0.134,0.172)*(0.83+0.68*mu),stormStrength());
    vec3 tint = mix(vec3(0.019,0.042,0.087),vec3(1.0),day);
    return marine*uAir.z*uSky.w*tint+0.26*stormFlash();
}

// Integrate lit opacity front to back. Smaller near steps resolve the
// broken underside while larger steps in the distance merge into haze.
vec3 weatherSky(vec3 sky, vec3 ray, float lod) {
    if (uWeather.z<=0.0 && uWeatherFlow.w==0.0) {return sky;}
    float front = stormStrength();
    float day = smoothstep(-0.16,0.12,uSun.y);
    float mu = sat(dot(ray,uSun.xyz));
    vec3 flash = stormFlash();
    vec3 cloudFlash = vec3(0.0);
    if (flash.z>0.0) {
        vec2 axis = stormHeading();
        vec3 centre = vec3(axis.x,0.32,axis.y)*0.952424;
        float off = max(0.0,1.0-dot(ray,centre));
        cloudFlash = flash*(0.20+0.92*exp(-10.0*off)+3.6*exp(-65.0*off));
    }
    vec3 bolt = stormBolt(ray,lod,flash);
    vec3 clear = sky*mix(mix(vec3(1.0),vec3(0.43,0.77,1.06),smoothstep(0.0,0.35,uWeather.z)),vec3(0.052,0.096,0.134),front)+cloudFlash;
    float low = uLake.x+mix(235.0,163.0,front);
    float depth = mix(395.0,904.0,front);
    float entry = max(8.0,(low-uEye.y)/max(ray.y,0.001));
    float exit = min(7750.0,(low+depth-uEye.y)/max(ray.y,0.001));
    vec3 horizon = stormFog(ray);
    float fade = smoothstep(0.016,0.072,ray.y);
    float extent = smoothstep(0.0,0.18,uWeather.z);
    vec3 backdrop = mix(clear,horizon,(1.0-fade)*extent);
    if (entry>=exit || ray.y<=0.016 || lod>5.6) {return backdrop+bolt;}
    bool reflected = lod>=1.5;
    bool sharp = !reflected && uOptions.x>=2.0;
    int count = 5+3*int(uOptions.x);
    if (uOptions.x>2.0) {count=15;}
    if (reflected) {count=3+int(uOptions.x);}
    // A fixed set of concentric shells. Starting at a fixed cloud altitude
    // would resample the same density at adjacent elevations, leaving
    // horizontal bands at low angles.
    float nearHeight = max(depth*0.13,low-uEye.y);
    float span = max(2.0,1.0+depth/nearHeight);
    float spacing = log2(span)/float(count-1);
    float ratio = exp2(spacing);
    float first = floor(log2(entry/nearHeight)/spacing);
    float next = nearHeight*exp2(first*spacing);
    vec3 fill = mix(vec3(0.235,0.355,0.57),vec3(0.032,0.055,0.092),front)*
                      mix(vec3(0.022,0.053,0.104),vec3(1.0),day);
    float phase = 0.32+0.69*pow(mu,5.0)+2.8*pow(mu,27.0)+4.8*pow(mu,128.0);
    vec3 key = uSunColor.rgb*uSun.w*phase*(0.51-0.34*front);
    vec3 startLight = vec3(uSun.x+uSun.z,0.0,uSun.z-uSun.x)/512.0;
    float lightStep = max(0.0,uSun.y)/depth;
    vec3 toLight = startLight+vec3(0.39,1.29,-0.25)*lightStep;
    float trans = 1.0;
    vec3 color = vec3(0.0);
    for (int i=0; i<15; i++) {
        if (i>=count || trans<0.019) {break;}
        float minT = max(next,entry);
        next *= ratio;
        float maxT = min(next,exit);
        if (minT>=maxT) {break;}
        float width = maxT-minT;
        float distance = 0.5*(minT+maxT);
        vec3 p = uEye.xyz+distance*ray;
        float height = (p.y-low)/depth;
        vec3 q = stormCoord(p.xz,height);
        float profile = stormProfile(height);
        float mass = stormBody(q);
        float density = mass-profile;
        if (density< -0.204) {continue;}
        if (!reflected) {
            density += 0.24*(stormNoise(4.0*q+vec3(1.3,9.0,4.7),31u)-0.5);
            if (sharp) {
                density += 0.129*(stormNoise(8.0*q+vec3(4.9,10.3,0.1),63u)-0.5);
                density += 0.089*(stormNoise(16.0*q,127u)-0.5);
                if (uOptions.x>2.0 && distance<2350.0) {
                    density += 0.054*(stormNoise(32.0*q.yzx+vec3(2.8,9.3,1.0),255u)-0.5);
                }
            }
        }
        float d = smoothstep(-0.024,0.215,density)*extent*smoothstep(0.0,0.08,height);
        if (d<0.001) {continue;}
        float alpha = 1.0-exp(-d*width*(0.018+0.008*front));
        float shadow = max(0.0,(mass-profile)*4.0);
        if (!reflected && uSun.w>0.0) {
            shadow = max(0.0,stormBody(q+toLight*83.0)-stormProfile(height+lightStep*83.0))*4.6;
            if (uOptions.x>2.0) {
                shadow += max(0.0,stormNoise(q+toLight*218.0,7u)-stormProfile(height+lightStep*218.0))*3.1;
            }
        }
        float beam = exp(-1.65*shadow-0.72*d);
        float bounce = 0.59+height*0.93+(1.0-d)*0.40;
        vec3 light = fill*bounce+beam*key+cloudFlash*(0.36+1.21*(1.0-d));
        float haze = 1.0-exp(-distance*(0.00018+0.00011*front));
        vec3 source = mix(light*uSky.w,horizon,haze);
        color += trans*alpha*source;
        trans *= 1.0-alpha;
    }
    vec3 result = color+trans*clear+bolt;
    float mist = smoothstep(0.18,0.77,uWeather.w)*(1.0-0.65*uWeather.x);
    float veil = mist*extent*exp(-0.74*max(0.0,ray.y));
    vec3 wet = mix(result,horizon,veil);
    return mix(backdrop+bolt,wet,fade*(1.0-smoothstep(3.0,5.6,lod)));
}
