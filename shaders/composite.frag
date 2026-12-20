in vec2 uv;
out vec4 fragColor;
uniform sampler2D t6;
uniform sampler2D t7;
uniform sampler2D t8;
uniform sampler2D t9;
// @if indirect
uniform sampler2D t10;
// @end
uniform sampler2D t11;
// @if surfaces
#ifdef SC_SURFACES
uniform sampler2D t39;
#endif
// @end
// @if volumetrics
uniform sampler2D t13;
// @end
// @if water
uniform sampler2D t21;

vec2 slope(vec2 p) {
    vec2 i=floor(p),f=fract(p);
    vec2 u=f*f*(3.-2.*f);
    vec2 du=6.*f*(1.-f);
    float a=hash(i),b=hash(i+vec2(1,0)),c=hash(i+vec2(0,1)),d=hash(i+vec2(1,1));
    return du*(vec2(b-a,c-a)+(a-b-c+d)*u.yx);
}
vec3 waterNormal(vec2 p,float dist,out float froth) {
    float time=uEye.w*max(uSky.z,0.12);
    vec2 a=vec2(0.135,-0.063)*time;
    vec2 b=vec2(0.086,0.112)*time;
    vec2 grad=slope(p*vec2(0.61,1.72)+a)*0.43;
    grad+=slope(p*vec2(2.4,4.7)-b*3.1)*0.54;
    float close=1.-smoothstep(24.,138.,dist);
    if(close>0.) {
        grad+=slope(p*vec2(6.7,14.2)+a*8.6)*0.51*close;
        grad+=slope(p*vec2(15.1,29.3)+b*14.4)*0.28*close;
    }
    grad+=0.18*vec2(sin(p.x*3.1+p.y*5.7+time),cos(p.y*8.82+p.x*0.52-1.6*time));
    grad*=0.084*uLake.y;
    froth=0.;
    // An impact sends a damped ring through the reflection and refraction
    // normals. Shorter waves trail the main crest as the packet spreads.
    for(int i=0;i<8;i++){
        if(float(i)>=uFocus.z)break;
        vec4 hit=uSplashes[i];
        vec2 delta=p-hit.xy;
        float age=hit.z;
        float r=length(delta);
        float x=r-2.45*age;
        if(abs(x)>1.5 || r<0.0001)continue;
        float envelope=exp(-0.88*age-sq(x/(0.30+0.27*age)))*hit.w;
        float a=18.6*x+4.4*age;
        grad+=delta/r*(0.245*sin(a)+0.089*sin(1.69*a))*envelope;
        froth+=sat(1.-age*2.7)*envelope*(0.47+0.36*cos(a));
    }
    return unit(vec3(grad.x,1.,grad.y));
}
vec3 lake(vec3 ray,float surfaceDistance,float thickness) {
// @if ocean
    if(uLake.z>2.5)return seaColor(uv,ray,surfaceDistance,thickness,t21,t9,t11);
// @end
    vec3 p=uEye.xyz+ray*surfaceDistance;
// @if weather
    if(uLake.z>1.5){
        // A shallow film over a visible surface. Vary coverage with the
        // ground, then stretch reflected lights along the surface normal.
        vec2 st=p.xz;
        float detail=1.-smoothstep(6.,36.,surfaceDistance);
        float pool=.58*noise(st*.73)+.28*noise(st*2.7)+.14*noise(st*9.);
        float film=weatherFilm(st,pool);
        vec2 micro=slope(st*24.)*.37+slope(st*8.)*.22+slope(st*1.1)*.19;
        vec2 spatter=weatherRipples(st,surfaceDistance);
        vec2 warp=(micro*(1.-film*.68)+spatter)*uLake.y;
        vec2 q=uv+warp*vec2(.004,.027)*detail;
        vec3 reflected=vec3(0.);
        vec2 stretch=(.0015+.0072*(1.-film))*vec2(.45*warp.x,1.);
        float border=smoothstep(.0,.018,min(min(q.x,1.-q.x),min(q.y,1.-q.y)));
        if(uLake.w>.5){
            reflected=texture(t21,clamp(q,0.,1.)).rgb*.34;
            reflected+=texture(t21,clamp(q+stretch,0.,1.)).rgb*.24;
            reflected+=texture(t21,clamp(q-stretch,0.,1.)).rgb*.24;
            reflected+=texture(t21,clamp(q+stretch*2.,0.,1.)).rgb*.09;
            reflected+=texture(t21,clamp(q-stretch*2.,0.,1.)).rgb*.09;
        }
        vec3 bed=texture(t11,uv).rgb;
        float f=(.05+.95*pow5(1.-sat(-ray.y)))*(.17+.71*film);
        // Keep the first few metres slightly granular in grazing light.
        float grainy=1.+.38*detail*warp.y;
        float drop=dot(spatter,spatter)*film;
        vec3 wet=mix(bed*(1.-.26*film),reflected*grainy,f*border*uLake.w);
        // A steep ripple rim briefly catches a glint of the reflected sky.
        wet+=drop*(.058+min(reflected,vec3(.74))*.42);
        return mix(bed,wet,uWeather.y);
    }
// @end
    float froth;
    vec3 n=waterNormal(p.xz,surfaceDistance,froth);
    float nv=sat(dot(n,-ray));
    float f=0.024+0.976*pow5(1.-nv);
    vec3 specRay=reflect(ray,n);
    vec2 offset=n.xz*(0.063+0.18*nv);
    vec2 q=uv+offset*vec2(0.8,1.6);
    float inside=smoothstep(0.,0.033,min(min(q.x,1.-q.x),min(q.y,1.-q.y)));
    vec3 reflection=skyColor(specRay,2.4);
    if(uLake.w>0.5) reflection=mix(reflection,texture(t21,clamp(q,0.,1.)).rgb,inside);
    vec2 refractUV=uv+offset*sat(thickness)*0.38;
    float refractDepth=texture(t9,refractUV).r;
    vec3 samplePos=reconstruct(refractUV,refractDepth);
    if(samplePos.y>uLake.x) refractUV=uv;
    vec3 bed=texture(t11,refractUV).rgb;
    float shade=shadow(p,vec3(0,1,0));
    vec3 atten=exp(-vec3(1.43,0.56,0.476)*max(0.,thickness)*0.82);
    vec3 scatter=toLinear(uWater.rgb)*(0.26+shade*0.78)*skyLight();
    vec3 refracted=mix(scatter,bed*vec3(0.81,0.96,0.94),atten);
    float mu=sat(dot(specRay,uSun.xyz));
    float spec=pow(mu,725.)*1.38+pow(mu,95.)*0.106;
    float foamPattern=noise(p.xz*4.6+uEye.w*0.115)+0.4*noise(p.xz*14.+n.xz*5.);
    float edge=(1.-smoothstep(0.03,0.81,thickness*max(0.29,-ray.y)))*smoothstep(0.5,1.2,foamPattern);
    vec3 color=mix(refracted,reflection,f)+solar()*spec*shade;
    return mix(color,vec3(0.46,0.56,0.54)*(0.39+0.61*shade),sat(edge*0.44+froth));
}
// @end
// @if indirect
vec4 filterIndirect(float dist) {
    vec2 texel=2.*uSize.zw;
    vec2 base=floor(uv/texel-0.5);
    vec2 f=fract(uv/texel-0.5);
    vec4 result=vec4(0.);
    float sum=0.;
    for(int i=0;i<4;i++){
        vec2 shift=vec2(float(i&1),float(i>>1));
        vec2 q=(base+shift+0.5)*texel;
        vec2 w=mix(1.-f,f,shift);
        float depth=texture(t9,q).r;
        float d=distance(reconstruct(q,depth),uEye.xyz);
        float weight=w.x*w.y/(1.+12.*abs(d-dist)/(0.25+0.021*dist));
        result+=texture(t10,q)*weight;
        sum+=weight;
    }
    return result/max(sum,0.001);
}
// @end

// @if reflections
// Trace in UV and hardware depth. The ray parameter is world distance
// divided by the destination clip w, so all three coordinates are affine.
// Return UV, the ray parameter and confidence. A miss keeps the lit sky term.
vec4 traceReflection(float depth,vec3 r,float rough,out vec2 axis,out float travel) {
    axis=vec2(0.896,0.444);
    travel=0.;
    vec4 clip=uClip*vec4(r,0.);
    if(clip.w< -0.72 && rough>0.36)return vec4(0.);
    float depthSlope=2.*uWorld[2].w;
    float invW=(2.*depth-1.)*uWorld[2].w+uWorld[3].w;
    vec3 delta=vec3(0.5*clip.xy-(uv-0.5)*clip.w,-clip.w*invW/depthSlope);

    // Match the eight camera jitter positions so a still view converges.
    // Without temporal history, use the fixed filter orientation above.
    if(uLens.z>0.) {
        float pixel=grain(gl_FragCoord.xy);
        float phase=mod(uOptions.w,8.);
        float angle=TAU*fract(pixel+phase*0.375);
        axis=vec2(cos(angle),sin(angle));
        float spread=sq(rough)*0.111*sqrt(fract(7.5*pixel+phase*0.125));
        delta.xy+=axis*spread*vec2(uSize.y*uSize.z,1.);
    }

    // Clip once to the viewport and range. Skip rays confined to the source pixel.
    vec2 edge=mix(uv,1.-uv,greaterThan(delta.xy,vec2(0.)));
    vec2 limit=edge/max(abs(delta.xy),vec2(0.00001));
    bool ultra=uOptions.x>2.;
    float reach=ultra?54.:33.;
    float end=min(min(limit.x,limit.y),1./max(0.8,1./(reach*invW)+clip.w));
    float span=length(delta.xy*uSize.xy);
    if(span*end<3.)return vec4(0.);
    vec3 start=vec3(uv,depth);
    float begin=1.45/span;
    float bias=0.7/span;
    float invZ=1./max(1.e-7,delta.z);
    float last=0.,hit=0.,error=0.,gap=0.,predict=end;
    int steps=ultra?18:11;
    for(int i=1;i<=steps;i++) {
        // Take short steps near contact. Shorten a long step if it would
        // jump past the depth just sampled, e.g. on a narrow panel.
        float a=float(i)/float(steps);
        a=min(predict,begin+(end-begin)*a*a);
        vec3 q=start+delta*a;
        float d=q.z-textureLod(t9,q.xy,0.).r;
        if(d>0. && last>0.) {hit=a;error=d;break;}
        last=d<0.?a:0.;
        gap=-d;
        predict=d<0.?a+bias-d*invZ:end;
    }
    if(hit==0.)return vec4(0.);

    // Bisect the crossing, then interpolate across its final interval.
    // Bound the depth mismatch in metres to reject foreground silhouettes.
    int refinements=ultra?5:4;
    for(int i=0;i<refinements;i++) {
        float a=0.5*(last+hit);
        vec3 q=start+delta*a;
        float d=q.z-textureLod(t9,q.xy,0.).r;
        if(d>0.) {hit=a;error=d;} else {last=a;gap=-d;}
    }
    float w=1./(invW*(1.-clip.w*hit));
    float penetration=error*(-depthSlope)*w*w;
    float thickness=0.075+0.009*w+abs(clip.w)*(hit-last)*w*w*invW;
    if(penetration>=thickness)return vec4(0.);
    float refined=mix(last,hit,gap/max(1.e-9,gap+error));
    vec2 coord=uv+refined*delta.xy;
    travel=refined/(invW*(1.-clip.w*refined));
    float facing=dot(-r,unpackNormal(textureLod(t7,coord,0.).xy));
    float weight=smoothstep(0.015,0.28,facing);
    float border=max(abs(coord.x-0.5),abs(coord.y-0.5));
    weight*=1.-smoothstep(0.451,0.5,border);
    weight*=1.-smoothstep(0.66,1.,penetration/thickness);
    weight*=1.-smoothstep(0.60,0.72,-clip.w)*smoothstep(0.24,0.36,rough);
    weight*=1.-smoothstep(0.65*reach,reach,travel);
    return vec4(coord,refined,weight);
}

vec3 reflectedLight(vec3 color,vec3 p,vec3 ray,float dist,float depth) {
    vec4 m=textureLod(t7,uv,0.);
    float rough=m.b,metal=m.a;
    float cutoff=mix(0.36,0.60,sat(metal*1.42));
    if(rough>=cutoff)return color;
    vec3 n=unpackNormal(m.rg);
    float nv=dot(n,-ray);
    float viewLimit=1.-0.088*smoothstep(0.22,0.4,rough);
    if(nv<0.025 || nv>=viewLimit)return color;
    vec3 r=reflect(ray,n);
    vec2 axis;
    float travel;
    vec4 hit=traceReflection(depth,r,rough,axis,travel);
    if(hit.w<=0. || (uLake.z>0.5 && p.y+r.y*travel<uLake.x))return color;
    float weight=hit.w*smoothstep(0.02,0.15,nv);
    weight*=1.-smoothstep(0.28,cutoff,rough);
    weight*=1.-smoothstep(viewLimit-0.06,viewLimit,nv);
    weight*=1.-smoothstep(32.,70.,dist);

    // Filter the projected footprint around the hit. Read the lit HDR
    // buffer before compositing to avoid recursive reflections and feedback.
    vec3 light=textureLod(t11,hit.xy,0.).rgb;
    float radius=min(6.,sq(rough)*hit.z*uSize.y*0.26);
    if(radius>0.5) {
        vec2 x=radius*axis*uSize.zw;
        vec2 y=radius*vec2(-axis.y,axis.x)*uSize.zw;
        vec3 blur=textureLod(t11,hit.xy+x,0.).rgb+textureLod(t11,hit.xy-x,0.).rgb+
                  textureLod(t11,hit.xy+y,0.).rgb+textureLod(t11,hit.xy-y,0.).rgb;
        light=mix(light,blur*0.25,0.76*smoothstep(0.5,1.5,radius));
    }
    light=mix(fogColor(r),min(light,vec3(8.)),transmittance(p,p+r*travel));

    // Replace the same Fresnel-weighted environment term as lighting.frag.
    vec4 base=textureLod(t6,uv,0.);
    vec3 f0=mix(vec3(0.04),toLinear(base.rgb),metal);
    vec3 envF=ggxEnergy(f0,rough,nv).spec;
    float horizon=smoothstep(-0.14-rough*0.68,0.04+rough*0.44,r.y);
    float day=smoothstep(-0.2,0.18,uSun.y);
    vec3 specEnv=mix(vec3(0.09,0.097,0.1)*day,skyColor(r,rough*8.2),horizon)*skyLight();
// @if surfaces
#ifdef SC_SURFACES
    vec4 baked=textureLod(t39,uv,0.);
#endif
// @end
// @if radiance
#ifdef SC_SURFACES
    if(baked.a<=0.)
#endif
    if (uRadiance.w>0.)specEnv=radianceSpecular(p,n,r,rough,specEnv);
// @end
// @if probes
    if(uProbe.w>0. && rough<.54)specEnv=localReflection(specEnv,p,r,rough);
// @end
// @if surfaces
#ifdef SC_SURFACES
    if(baked.a>0.)specEnv*=specularVisibility(baked);
#endif
// @end
    return color+weight*envF*glossyOcclusion(base.a,nv,rough)*(light-specEnv);
}
// @end

void main() {
    float depth=texture(t9,uv).r;
    vec3 p=reconstruct(uv,depth);
    vec3 ray=unit(p-uEye.xyz);
    float dist=length(p-uEye.xyz);
    bool background=depth>=0.9999999;
    vec3 color=texture(t11,uv).rgb;
    vec4 indirect=vec4(0.);
// @if water
    // The lake already has a planar reflection. Avoid tracing or gathering
    // indirect light for the hidden bed, except in the diagnostic views.
    float surfaceDistance=dist;
    if(uLake.z>0.5 && ray.y< -0.00001 && uEye.y>uLake.x)
        surfaceDistance=(uLake.x-uEye.y)/ray.y;
// @if ocean
    if(uLake.z>2.5 && surfaceDistance<dist+2. && ray.y<-.00001 && uEye.y>uLake.x)
        surfaceDistance=seaHit(ray,surfaceDistance);
// @end
    bool water=surfaceDistance<dist;
// @else
    const bool water=false;
// @end
// @if reflections
    if(!background && !water && uOptions.x>=2. && dist<70. && uDebug.x<0.5 &&
       (uLake.z<0.5 || uEye.y>uLake.x))
        color=reflectedLight(color,p,ray,dist,depth);
// @end
// @if indirect
    if(!background && (!water || uDebug.x>0.5) && (uEffects.x>0. || uEffects.y>0.)) {
        indirect=filterIndirect(dist);
        color*=1.-min(0.86,indirect.a*uEffects.x);
        if(uEffects.y>0.) {
            vec3 base=toLinear(texture(t6,uv).rgb);
            vec4 m=texture(t7,uv);
            float nv=clamp(dot(unpackNormal(m.rg),-ray),.023,1.);
            vec3 f0=mix(vec3(.04),base,m.a);
            vec3 diffuse=base*(1.-m.a)*(1.-ggxEnergy(f0,m.b,nv).spec);
            color+=diffuse*indirect.rgb*uEffects.y;
        }
    }
// @end
// @if water
    if(water) {
        color=lake(ray,surfaceDistance,dist-surfaceDistance);
        dist=surfaceDistance;
        p=uEye.xyz+ray*dist;
        background=false;
    }
// @end
    if(!background) {
// @if contact_shadows
        if(uContacts[0].x>0. && dist<50.) color*=contactVisibility(p);
// @end
        float transmission=transmittance(uEye.xyz,p);
// @if ocean
        if(water && uLake.z>2.5)transmission=max(transmission,.58);
 // @end
        color=mix(fogColor(ray),color,transmission);
// @if water
        if(uLake.z>0.5 && uEye.y<uLake.x) color=mix(toLinear(uWater.rgb),color,exp(-dist*0.266));
// @end
    }
// @if volumetrics
    if(uEffects.z>0. || uAir.w>0.) {
        vec4 air=texture(t13,uv);
        color=mix(color,fogColor(ray),air.a)+air.rgb;
    }
// @end
// @if weather
    color=weatherAir(color,uv,ray,dist);
// @end
    if(uDebug.x>0.5) {
        vec4 m=texture(t7,uv);
        int mode=int(uDebug.x+0.5);
        if(mode==1)color=toLinear(texture(t6,uv).rgb);
        if(mode==2)color=toLinear(unpackNormal(m.rg)*0.5+0.5);
        if(mode==3)color=vec3(1.-sat(indirect.a*1.8));
        if(mode==4)color=indirect.rgb*2.;
// @if radiance
        if(mode==4 && !background && uRadiance.w>0.)color=radianceDiffuse(p,unpackNormal(m.rg),vec3(0.));
// @end
        if(mode==5)color=vec3(1.-exp(-dist*0.023));
        if(mode==6)color=vec3(shadow(p,unpackNormal(m.rg)));
        if(mode==7)color=vec3(m.b,m.a,0.);
// @if shadow_pages
        if(mode==8)color=pageDebug(p,shadow(p,unpackNormal(m.rg)));
// @end
        if(background)color=vec3(0.027);
    }
    fragColor=vec4(max(vec3(0.),color),log2(1.+dist)/13.);
}
