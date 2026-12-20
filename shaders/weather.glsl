// Shared by the vertex and fragment stages. All positions are in metres.
// The cloud deck and its shadow sample the same advected, periodic field.
float weatherNoise(vec2 p,float span) {
    vec2 i=floor(p),f=fract(p);
    vec2 a=mod(i,span),b=mod(i+1.,span);
    vec2 u=f*f*(3.-2.*f);
    return mix(mix(hash(a),hash(vec2(b.x,a.y)),u.x),
               mix(hash(vec2(a.x,b.y)),hash(b),u.x),u.y);
}
// @if storm_sky
// The cloud and shadow functions live in storm_sky.
// @else
float weatherCloud(vec2 world,float detail) {
    vec2 p=mod(world-uWeatherFlow.xy,4096.)/128.;
    // Integer octave rotation preserves the wrap and avoids axis-aligned edges.
    const mat2 octave=mat2(2.,1.,-1.,2.);
    float mass=.62*weatherNoise(p,32.)+.38*weatherNoise(octave*p+7.3,32.);
    if(detail>0.) {
        p=octave*(octave*p)+vec2(11.9,6.8);
        float erosion=.23*(weatherNoise(p,32.)-.5)+.12*(weatherNoise(octave*p,32.)-.5);
        if(uOptions.x>=2.&&detail>.65) {
            p=octave*(octave*p);
            float fine=.073*(weatherNoise(p,32.)-.5)+.041*(weatherNoise(octave*p,32.)-.5);
            erosion+=smoothstep(.65,.92,detail)*fine;
        }
        mass+=detail*erosion;
    }
    float threshold=.87-.79*uWeather.z;
    return smoothstep(threshold-.09,threshold+.21,mass)*smoothstep(0.,.16,uWeather.z);
}
float weatherShadow(vec3 p) {
    if(uWeather.z<=0.||uSun.w<=0.||uSun.y<=.01||p.y>=240.)return 1.;
    vec2 st=p.xz+(240.-p.y)*uSun.xz/max(.055,uSun.y);
    float cover=weatherCloud(st,0.);
    return 1.-.72*cover*smoothstep(.01,.17,uSun.y)*(1.-smoothstep(198.,240.,p.y));
}
vec3 weatherSky(vec3 sky,vec3 ray,float lod) {
    if(uWeather.z<=0.||ray.y<=0.||uEye.y>=240.)return sky;
    vec2 st=uEye.xz+(240.-uEye.y)*ray.xz/max(.025,ray.y);
    float detail=(1.-smoothstep(.2,2.1,lod))*smoothstep(.03,.16,ray.y);
    float cover=weatherCloud(st,uOptions.x>=1.?detail:0.);
    if(cover<=0.)return sky;
    float day=smoothstep(-.17,.13,uSun.y);
    vec3 base=mix(vec3(.016,.029,.064),vec3(.6,.69,.8),day);
    vec3 cloud=base*(1.-.42*cover)*(1.-.24*uWeather.x);
    if(uSun.w>0.) {
        float sun=sat(dot(ray,uSun.xyz));
        float scatter=1.-cover;
        if(lod<1.&&uOptions.x>=1.) {
            float ahead=weatherCloud(st+uSun.xz*17.,.46*detail);
            scatter*=.68;
            scatter+=.53*sat(.28+cover-ahead);
        }
        cloud+=uSunColor.rgb*uSun.w*scatter*(.14+.43*pow(sun,8.));
    }
    float fade=smoothstep(.015,.22,ray.y)*(1.-smoothstep(198.,240.,uEye.y));
    return mix(sky,cloud*uSky.w,(1.-exp(-3.7*cover))*fade);
}

// @end
// Drops use the point light mask. Mist volumes have tighter tile bounds.
uint weatherLights(vec2 uv) {
    ivec2 tile=clamp(ivec2(uv*vec2(16,8)),ivec2(0),ivec2(15,7));
    int cell=tile.x+16*tile.y;
    return uTileLights[cell/4][cell%4];
}
int weatherLight(inout uint bits) {
    uint one=bits&(~bits+1u);
    bits&=bits-1u;
    return int(floatBitsToUint(float(one))>>23u)-127;
}
vec3 weatherDropLight(vec3 off,vec2 ndc) {
    vec3 ray=unit(off);
    vec3 light=vec3(.13,.21,.33)*uSunColor.w;
    float mu=sat(dot(ray,uSun.xyz));
    light+=uSunColor.rgb*uSun.w*(.14+.92*pow(mu,8.))*(1.-.45*uWeather.z);
    uint bits=weatherLights(ndc*.5+.5);
    while(bits!=0u) {
        int i=weatherLight(bits);
        vec3 delta=(lights[i].posRadius.xyz-uEye.xyz)-off;
        float range=lights[i].posRadius.w;
        float r2=dot(delta,delta);
        if(r2>=range*range)continue;
        float facing=sat(dot(ray,unit(delta)));
        float weight=sq(sat(1.-r2/(range*range)))/(.81+r2);
// @if spotlights
        weight*=coneGain(i,-delta);
// @end
        light+=lights[i].power.rgb*weight*(.062+.39*sq(facing));
    }
    // Compress very close emitters without clipping their hue.
    return light/(1.+.26*luminance(light));
}

// Each strip follows the projected path of one drop over a short shutter
// interval. The screen-space endpoints include translation and rotation of
// the camera. The rain volume stays in world space when a camera moves.
vec4 weatherRain(int id,vec2 corner,vec3 rnd,out vec4 energy,out float depth) {
    const vec4 outside=vec4(3.,3.,1.,1.);
    energy=vec4(0.,0.,0.,-1.);
    depth=0.;
    int band=id&3;
    float scale=band<2?1.:(band==2?2.:4.);
    vec3 span=vec3(16.,8.,16.)*scale;
    float windFactor=band<2?.75:(band==2?1.:1.5);
    float cycles=floor((6.3+4.4*hash(vec2(float(id),11.)))*128./span.y+.5);
    float fall=cycles*span.y/128.;
    vec3 displacement=vec3(uWeatherWind.z*windFactor,-fall*uWeatherFlow.z,uWeatherWind.w*windFactor);
    vec3 off=mod(rnd*span+displacement-mod(uEye.xyz,span)+span*.5,span)-span*.5;
    float height=uEye.y+off.y-uLake.x;
    float edge=max(length(off.xz),abs(off.y)*2.)/span.x;
    if(height<=0.||edge>=.5)return outside;
    // A weak shear near the road bends the path toward vertical.
    float boundary=exp(-height*.64);
    off.xz-=uWeatherWind.xy*(.074*boundary);
    vec3 velocity=vec3(uWeatherWind.x*windFactor,-fall,uWeatherWind.y*windFactor);
    velocity.xz-=uWeatherWind.xy*(.04736*fall*boundary);
    vec4 head=uClip*vec4(off,0.);
    if(head.w<.22||any(greaterThan(abs(head.xy),vec2(head.w*1.25))))return outside;
    float distanceNow=length(off);
    float fade=(1.-smoothstep(.34,.50,edge))*smoothstep(.43,1.8,distanceNow)*
               smoothstep(0.,.18,height);
    if(fade<.003)return outside;

    float weight=hash(vec2(float(id),53.));
    float motion=smoothstep(3.,24.,length(uWeatherMotion.xyz));
    float exposure=(.008+.008*weight)*(1.-.4*motion);
    vec3 tailOff=off-(velocity-uWeatherMotion.xyz)*exposure;
    vec4 tail=uClip*vec4(tailOff,0.);
    if(tail.w<.16)return outside;
    vec2 a=head.xy/head.w,b=tail.xy/tail.w;
    if(uWeatherMotion.w>0.) {
        vec4 old=uPrevious*vec4(tailOff,0.);
        if(old.w>.16) {
            vec2 rotation=old.xy/old.w-b;
// @if taa
            rotation-=2.*uResolve.zw;
// @end
            // A shot change must not paint a streak across the screen.
            float stable=1.-smoothstep(.045,.18,length(rotation));
            b+=rotation*stable*min(1.7,exposure/uWeatherMotion.w);
        }
    }
    vec2 delta=(a-b)*uSize.xy;
    float pixels=length(delta);
    if(pixels<.3)return outside;
    vec2 normal=vec2(-delta.y,delta.x)/pixels;
    b=mix(a,b,min(1.,.19*uSize.y/pixels));
    float pixelScale=clamp(sqrt(uSize.y/900.),.86,1.4);
    float halfWidth=clamp(.78+.46*weight+1.32/head.w,.83,2.3)*pixelScale;
    vec2 endpoint=corner.y>0.?a:b;
    endpoint+=normal*corner.x*halfWidth*2.*uSize.zw;
// @if storm_sky
    float gain=(.21+1.59*sq(sq(weight)))*fade*sqrt(uWeather.x)*
        vec4(1.85,1.28,1.,.81)[int(uOptions.x)];
// @else
    float gain=(.21+1.59*sq(sq(weight)))*fade*sqrt(uWeather.x)*uWeatherFlow.w;
// @end
    gain*=inversesqrt(scale*(1.+.0026*pixels))*(1.-.36*motion);
    energy=vec4(weatherDropLight(off,a)*gain,-1.);
    depth=corner.y>0.?distanceNow:length(tailOff);
    // The particle fragment shader tests linear distance against scene depth.
    return vec4(endpoint,0.,1.);
}
float weatherStreak(vec2 q) {
    float transverse=sq(sat(1.-1.1*q.x*q.x));
    return transverse*(.69+.31*q.y)*smoothstep(0.,.33,1.-abs(q.y));
}

// A film first connects low spots. Additional water progressively covers
// the coarser bed while preserving small gaps in the specular response.
float weatherFilm(vec2 st,float pool) {
    float local=.81*pool+.19*noise(st*vec2(.34,2.51));
    return smoothstep(.55-.30*uWeather.y,.83-.20*uWeather.y,local);
}

// A compact radial wave packet in each cell. Its support stays within the
// cell even at maximum radius. A second offset grid crosses those boundaries.
vec2 weatherRing(vec2 p,float clock) {
    vec2 cell=floor(p);
    float seed=hash(cell);
    float cycles=112.+floor(86.*seed);
    float tick=clock*cycles/128.+seed;
    float age=fract(tick);
    vec2 key=cell+mod(floor(tick),cycles)*vec2(19.,7.);
    float strength=smoothstep(0.,.22,uWeather.x-hash(key+41.));
    if(strength<=0.)return vec2(0.);
    vec2 centre=.27+.46*vec2(hash(key+4.7),hash(key-3.1));
    vec2 d=fract(p)-centre;
    float r=length(d);
    float offset=r-(.013+.18*age);
    if(abs(offset)>.062)return vec2(0.);
    float x=offset/(.016+.011*age);
    float crest=x*exp(-x*x);
    float wake=(x+1.75)*exp(-sq(x+1.75));
    float fade=smoothstep(0.,.045,age)*(1.-age)*(1.-smoothstep(.041,.062,abs(offset)));
    return d/max(.001,r)*(crest+.47*wake)*fade*strength;
}
vec2 weatherRipples(vec2 st,float dist) {
    if(uWeather.x<=0.||dist>=20.)return vec2(0.);
    float near=1.-smoothstep(4.,20.,dist);
    vec2 waves=weatherRing(st*1.89,uWeatherFlow.z);
    if(uOptions.x>=2.)waves+=weatherRing(st*2.7+12.65,uWeatherFlow.z);
    return waves*near*.83;
}

// Integrate the low mist layer along a depth-clipped segment. Analytic
// light volumes add local colour without marching every pixel through it.
vec3 weatherAir(vec3 color,vec2 uv,vec3 ray,float dist) {
    if(max(uWeather.w,uWeather.x)<=0.)return color;
    float reach=min(dist,96.);
    float base=uLake.x;
    float eyeH=max(0.,uEye.y-base);
    float endH=max(0.,uEye.y+ray.y*reach-base);
    float a=eyeH*1.37,b=endH*1.37;
    float column=abs(a-b)<.001?exp(-a):(exp(-a)-exp(-b))/(b-a);
    float density=reach*(.00165*uWeather.x+.024*column*uWeather.w);
    vec2 st=(uEye.xz+ray.xz*min(9.,reach*.48)-uWeatherWind.zw)*.125;
    float drift=.57+.78*weatherNoise(st,8.);
    float opacity=1.-exp(-density*drift);
    float day=smoothstep(-.18,.16,uSun.y);
    vec3 tint=mix(vec3(.018,.034,.071),vec3(.47,.55,.64),day)*uAir.z;
// @if storm_sky
    tint*=1.-.81*smoothstep(.5,.97,uWeather.z);
// @end
    vec3 haze=mix(color,tint,opacity);
    if(uOptions.x<1.||uWeather.w<=0.)return haze;
    ivec2 tile=clamp(ivec2(uv*vec2(16,8)),ivec2(0),ivec2(15,7));
    int cell=tile.x+16*tile.y;
    uint bits=uMistLights[cell/4][cell%4];
    vec3 glow=vec3(0.);
    while(bits!=0u) {
        int i=weatherLight(bits);
        vec3 light=lights[i].posRadius.xyz;
        float range=lights[i].posRadius.w;
        float high=smoothstep(1.25,5.6,light.y-base);
        float radius=min(4.2,range*.29);
        vec3 delta=light-uEye.xyz;
        delta.y-=high*min(1.8,range*.14);
        // Upper fixtures light a longer column. The road layer confines
        // low lamps to a shallow pool. Work in a unit ellipsoid's metric.
        float ys=mix(2.42,.51,high);
        vec3 axis=ray*vec3(1.,ys,1.);
        delta.y*=ys;
        float inv=1./dot(axis,axis);
        float along=dot(delta,axis)*inv;
        float r2=dot(delta-axis*along,delta-axis*along);
        if(r2>=radius*radius)continue;
        float halfChord=sqrt((radius*radius-r2)*inv);
        float path=min(reach,along+halfChord)-max(0.,along-halfChord);
        if(path<=0.)continue;
        float falloff=sq(1.-r2/(radius*radius))/(1.+1.2*r2);
// @if spotlights
        // Integrate three points within the unoccluded part of the mist.
        if(lights[i].cone.w!=0.) {
            vec3 mid=uEye.xyz-light+ray*(max(0.,along-halfChord)+path*.5);
            vec3 spread=ray*path*.38;
            falloff*=(coneGain(i,mid-spread)+2.*coneGain(i,mid)+coneGain(i,mid+spread))*.25;
        }
// @end
        glow+=lights[i].power.rgb*(path*falloff);
    }
    glow*=.00043*drift*uWeather.w;
    float peak=max(glow.r,max(glow.g,glow.b));
    return haze+glow/(1.+3.*luminance(glow)+2.5*peak);
}
