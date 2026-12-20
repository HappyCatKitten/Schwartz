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
// @if material_layers
uniform sampler2D t39;
// @else
// @if surfaces
#ifdef SC_SURFACES
uniform sampler2D t39;
#endif
// @end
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
    float shade=texture(t11,uv).a;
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
// @if surface_cache
uniform sampler2D t58;
vec4 worldGloss(vec3 p,vec3 n,float dist) {
    vec2 pixel=uv*uSize.xy*.5-.5;
    vec2 f=fract(pixel);
    ivec2 size=textureSize(t58,0);
    float sum=0.;
    vec3 light=vec3(0.);
    for(int i=0;i<4;i++) {
        ivec2 q=ivec2(i&1,i>>1);
        ivec2 cell=clamp(ivec2(floor(pixel))+q,ivec2(0),size-1);
        vec4 value=texelFetch(t58,cell,0);
        if(value.a==0.)continue;
        vec2 st=(vec2(cell)+.5)*2.*uSize.zw;
        vec3 source=reconstruct(st,textureLod(t9,st,0.).x);
        float cosine=sat(dot(n,unpackNormal(textureLod(t7,st,0.).xy)));
        vec2 w=mix(1.-f,f,vec2(q));
        float weight=w.x*w.y*value.a*sq(sq(cosine));
        weight/=1.+sq(dot(n,p-source)/(.018+.003*dist));
        light+=(exp2(value.rgb*6.)-1.)*weight;
        sum+=weight;
    }
    return vec4(light/max(.0001,sum),sum*uCardFlags.y);
}
// @end
// Trace in UV and hardware depth, affine in travel / destination clip w.
// Keep the ray stationary. Only the reconstruction kernel rotates between
// frames so a nearly missed silhouette cannot become a history of hits.
vec4 traceReflection(float depth,vec3 r,float rough,out vec2 axis,out float travel) {
    axis=vec2(.896,.444);
    travel=0.;
    vec4 clip=uClip*vec4(r,0.);
    if(clip.w<-.72 && rough>.36)return vec4(0.);
    float slope=2.*uWorld[2].w;
    float invW=(2.*depth-1.)*uWorld[2].w+uWorld[3].w;
    vec3 delta=vec3(.5*clip.xy-(uv-.5)*clip.w,-clip.w*invW/slope);
    vec2 edge=mix(uv,1.-uv,greaterThan(delta.xy,vec2(0.)));
    vec2 limit=(edge-.5*uSize.zw)/max(abs(delta.xy),vec2(.00001));
    bool ultra=uOptions.x>2.;
    float reach=ultra?54.:33.;
    float end=min(min(limit.x,limit.y),1./max(.8,1./(reach*invW)+clip.w));
    float span=length(delta.xy*uSize.xy);
    if(span*end<3.)return vec4(0.);
    vec3 start=vec3(uv,depth);
    float begin=1.35/span;
    float bias=.7/span;
    float invZ=1./max(1.e-7,delta.z);
    float last=0.,hit=0.,error=0.,gap=0.,predict=end;
    int steps=ultra?20:12;
    for(int i=0;i<=steps;i++) {
        // Start on the adjacent pixel even on long rays. Stop short of
        // narrow features when the previous sample predicts a crossing.
        float a=min(predict,mix(begin,end,sq(float(i)/float(steps))));
        vec3 q=start+delta*a;
        float d=q.z-textureLod(t9,q.xy,0.).r;
        if(d>0. && last>0.) {hit=a;error=d;break;}
        last=d<0.?a:0.;
        gap=-d;
        predict=d<0.?a+bias-d*invZ:end;
    }
    if(hit==0.)return vec4(0.);

    // Refine to a subpixel bracket. Reject crossings against a much
    // closer foreground object using exact perspective depth in metres.
    int refinements=ultra?6:5;
    for(int i=0;i<refinements;i++) {
        if((hit-last)*span<.35)break;
        float a=.5*(last+hit);
        vec3 q=start+delta*a;
        float d=q.z-textureLod(t9,q.xy,0.).r;
        if(d>0.) {hit=a;error=d;} else {last=a;gap=-d;}
    }
    float invHit=invW*(1.-clip.w*hit);
    float w=1./invHit;
    float penetration=w-1./(invHit-error*slope);
    float pixel=2.*uSize.w*length(uWorld[1].xyz)*w;
    float bracket=abs(clip.w)*(hit-last)*w*w*invW;
    // A grazing plane spans more view depth per texel than a front-facing
    // wall. Account for that slope without admitting distant occluders.
    vec2 sampleUV=uv+hit*delta.xy;
    vec3 surface=unpackNormal(textureLod(t7,sampleUV,0.).rg);
    float incidence=max(.12,abs(dot(surface,viewRay(sampleUV))));
    float thickness=.015+min(.27,2.*pixel/incidence)+min(.16,bracket);
    if(penetration>=thickness)return vec4(0.);
    float refined=mix(last,hit,gap/max(1.e-9,gap+error));
    // Interpolate continuous depths only. At a jump the interpolated UV
    // can land on the wrong side, pulling in a bright background fringe.
    float split=abs(gap+error-delta.z*(hit-last))*(-slope)*w*w;
    if(split>thickness)refined=hit;
    vec2 coord=uv+refined*delta.xy;
    travel=refined/(invW*(1.-clip.w*refined));
    float facing=dot(-r,unpackNormal(textureLod(t7,coord,0.).xy));
    float weight=smoothstep(.02,.26,facing)*smoothstep(1.35,3.8,refined*span);
    weight*=1.-smoothstep(.48,1.,penetration/thickness);
    weight*=1.-smoothstep(.60,.72,-clip.w)*smoothstep(.24,.36,rough);
    weight*=1.-smoothstep(.65*reach,reach,travel);
    vec2 border=min(coord,1.-coord)*uSize.xy;
    float margin=min(border.x,border.y);
    weight*=smoothstep(1.,max(4.,uSize.y*(.03+.09*sq(rough))),margin);
    if(uLens.z>0.) {
        float phase=mod(uOptions.w,8.);
        float angle=TAU*fract(grain(gl_FragCoord.xy)+phase*.375);
        axis=vec2(cos(angle),sin(angle));
    }
    return vec4(coord,refined,weight);
}

// A bilinear HDR lookup alone leaks foreground across depth discontinuities.
// Validate each texel before combining colour. Inverse depth is affine on
// the hit plane, even on an oblique pavement seen at a grazing angle.
struct ReflectionPlane { vec3 normal; vec2 center; vec2 slope; float invW; };
vec4 reflectionTap(ReflectionPlane plane,vec2 pixel,float amount) {
    if(any(lessThan(pixel,vec2(0.))) || any(greaterThanEqual(pixel,uSize.xy)))return vec4(0.);
    ivec2 at=ivec2(pixel);
    float depth=texelFetch(t9,at,0).r;
    vec2 offset=pixel-plane.center;
    float prediction=dot(offset,plane.slope);
    float expected=plane.invW+clamp(prediction,-.15*plane.invW,.15*plane.invW);
    float tolerance=plane.invW*(.004+uSize.w*(2.5+length(offset)));
    float actual=(2.*depth-1.)*uWorld[2].w+uWorld[3].w;
    float residual=abs(actual-expected);
    if(depth>=.9999999 || residual>=tolerance)return vec4(0.);
    float agreement=dot(plane.normal,unpackNormal(texelFetch(t7,at,0).rg));
    float w=amount*(1.-smoothstep(.3,1.,residual/tolerance))*smoothstep(.05,.78,agreement);
    return vec4(texelFetch(t11,at,0).rgb,1.)*w;
}
vec4 reflectionGather(vec4 hit,vec2 axis,vec3 relative,vec3 n,float nv,float rough) {
    vec2 pixel=hit.xy*uSize.xy;
    vec2 center=floor(pixel);
    vec3 normal=unpackNormal(texelFetch(t7,ivec2(center),0).rg);
    float d=texelFetch(t9,ivec2(center),0).r;
    float invW=(2.*d-1.)*uWorld[2].w+uWorld[3].w;
    float distanceToPlane=dot(normal,relative);
    vec2 slope=vec2(dot(normal,uWorld[0].xyz),dot(normal,uWorld[1].xyz));
    slope=abs(distanceToPlane)>.03?2.*slope*uSize.zw/distanceToPlane:vec2(0.);
    ReflectionPlane plane=ReflectionPlane(normal,center,slope,invW);

    vec2 corner=floor(pixel-.5),f=fract(pixel-.5);
    float radius=sq(rough)*hit.z*uSize.y*.43;
    float blur=.81*smoothstep(.45,2.,radius);
    vec4 sum=vec4(0.);
    for(int i=0;i<4;i++) {
        vec2 shift=vec2(float(i&1),float(i>>1));
        vec2 w=mix(1.-f,f,shift);
        sum+=reflectionTap(plane,corner+shift,w.x*w.y*(1.-blur));
    }
    if(blur>0.) {
        // At grazing incidence the reflection cone projects to an ellipse.
        // Taps rotate inside that ellipse without moving the intersection.
        vec4 direction=uClip*vec4(n,0.);
        vec2 major=(.5*direction.xy-(uv-.5)*direction.w)*uSize.xy;
        major=dot(major,major)>.0001?normalize(major):vec2(1.,0.);
        vec2 minor=vec2(-major.y,major.x)*mix(.48,1.,nv);
        int count=uOptions.x>2.?8:4;
        float size=min(radius,count==8?12.:8.);
        for(int i=0;i<count;i++) {
            vec2 tap=(axis.x*major+axis.y*minor)*(size*sqrt((float(i)+.5)/float(count)));
            sum+=reflectionTap(plane,floor(pixel+tap),blur/float(count));
            axis=vec2(-.73737*axis.x-.67549*axis.y,.67549*axis.x-.73737*axis.y);
        }
    }
    return vec4(sum.rgb/max(sum.w,.0001),smoothstep(.08,.84,sum.w));
}

vec3 reflectedLight(vec3 color,vec3 p,vec3 ray,float dist,float depth) {
    vec4 m=textureLod(t7,uv,0.);
    float rough=m.b,metal=m.a;
// @if material_layers
    vec3 n=unpackNormal(m.rg);
    float nv=dot(n,-ray);
    vec4 baked=readLayer(textureLod(t39,uv,0.),n,max(.023,nv));
    rough=layerFilter(rough,metal);
// @end
    float cutoff=mix(.43,.62,sat(metal*1.42));
    if(rough>=cutoff)return color;
// @if material_layers
// @else
    vec3 n=unpackNormal(m.rg);
    float nv=dot(n,-ray);
// @end
    float viewLimit=1.-0.088*smoothstep(0.22,0.4,rough);
// @if surface_cache
    if(nv<.025 || (nv>=viewLimit && uCardFlags.y==0.))return color;
// @else
    if(nv<0.025 || nv>=viewLimit)return color;
// @end
    vec3 r=reflect(ray,n);
    vec2 axis;
    float travel;
    vec4 hit=traceReflection(depth,r,rough,axis,travel);
// @if surface_cache
    if(uLake.z>.5 && p.y+r.y*travel<uLake.x)hit.w=0.;
    vec4 world=vec4(0.);
    if(uCardFlags.y>0. && hit.w<.999)world=worldGloss(p,n,dist);
    if(hit.w<=0. && world.a<=0.)return color;
// @else
    if(hit.w<=0. || (uLake.z>0.5 && p.y+r.y*travel<uLake.x))return color;
// @end
    float weight=hit.w*smoothstep(0.02,0.15,nv);
    weight*=1.-smoothstep(0.28,cutoff,rough);
    weight*=1.-smoothstep(viewLimit-0.06,viewLimit,nv);
    weight*=1.-smoothstep(32.,70.,dist);

    vec4 filtered=vec4(0.);
    if(weight>0.)filtered=reflectionGather(hit,axis,p+r*travel-uEye.xyz,n,nv,rough);
    weight*=filtered.w;
    vec3 light=mix(fogColor(r),min(filtered.rgb,vec3(8.)),transmittance(p,p+r*travel));

    // Replace the same Fresnel-weighted environment term as lighting.frag.
    vec4 base=textureLod(t6,uv,0.);
    vec3 f0=mix(vec3(0.04),toLinear(base.rgb),metal);
// @if material_layers
    vec3 envF=layerEnvironment(ggxEnergy(f0,m.b,nv).spec);
// @else
    vec3 envF=ggxEnergy(f0,rough,nv).spec;
// @end
    float horizon=smoothstep(-0.14-rough*0.68,0.04+rough*0.44,r.y);
    float day=smoothstep(-0.2,0.18,uSun.y);
    vec3 specEnv=mix(vec3(0.09,0.097,0.1)*day,skyColor(r,rough*8.2),horizon)*skyLight();
// @if stellar
    if(uStar.w>0.)specEnv=stellarSpecular(p,r,rough,1.);
// @end
// @if surfaces
#ifdef SC_SURFACES
// @if material_layers
// @else
    vec4 baked=textureLod(t39,uv,0.);
// @end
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
// @if reflection_maps
    specEnv=captureReflection(specEnv,p,r,rough);
// @end
    vec2 environmentGain=vec2(1.);
// @if horizon_ao
    if(uHorizon.x>0.) {
        float openMaterial=base.a;
// @if surfaces
#ifdef SC_SURFACES
        if(baked.a>0.)openMaterial*=specularVisibility(baked);
#endif
// @end
        environmentGain=horizonTerms(horizonFilter(uv,p,n,t9,t7),n,-ray,rough,openMaterial);
    }
// @end
// @if contact_shadows
    vec2 materialOpen=vec2(base.a,glossyOcclusion(base.a,nv,rough));
#ifdef SC_SURFACES
    if(baked.a>0.)materialOpen*=specularVisibility(baked);
#endif
    if(abs(textureLod(t8,uv,0.).a*255.-1.)>.5)
        environmentGain=contactTerms(environmentGain,contactOpen(p,n),rough,materialOpen);
// @end
    specEnv*=environmentGain.y;
// @if surface_cache
    // Both traces replace the same preintegrated BRDF contribution. Never
    // add the reflection a second time where screen tracing already hit.
    float traced=world.a*(1.-weight)*smoothstep(.02,.15,nv);
    return color+envF*glossyOcclusion(base.a,nv,rough)*
        (weight*(light-specEnv)+traced*(world.rgb-specEnv));
// @else
    return color+weight*envF*glossyOcclusion(base.a,nv,rough)*(light-specEnv);
// @end
}
// @end

// @if aerial
// Recover quarter-resolution sun visibility without mixing a distant
// layer into nearby stems, cables or the edge of a sail.
vec3 columnLight(vec2 st,float path) {
    ivec2 size=textureSize(t13,0);
    vec2 at=st*vec2(size)-.5,f=fract(at);
    float z=log2(1.+path)/13.;
    vec3 sum=vec3(0.);
    float weight=0.;
    for(int j=0;j<4;j++) {
        ivec2 d=ivec2(j&1,j>>1);
        vec4 tap=texelFetch(t13,clamp(ivec2(floor(at))+d,ivec2(0),size-1),0);
        vec2 k=mix(1.-f,f,vec2(d));
        float v=k.x*k.y/(1.+sq(96.*(tap.a-z)));
        sum+=v*tap.rgb;weight+=v;
    }
    return sum/max(1.e-6,weight);
}
float phaseHG(float mu,float g) {
    float d=max(.001,1.+g*g-2.*g*mu);
    return (1.-g*g)/(4.*PI*d*sqrt(d));
}
vec3 aerialPerspective(vec3 color,vec3 ray,float dist,bool sky) {
    float path=aerialPath(dist,sky);
    float h=airHeight(uEye.y);
    float dy=airHeight(uEye.y+ray.y*path)-h;
    vec3 column=columnLight(uv,path);
    vec2 sunlit=1.-clamp((1.-column.xy)*uAerialWind.w,0.,1.);
    float molecular=airColumn(h,dy,6.25*uAerial.w);
    float aerosol=airColumn(h,dy,uAerial.w)*2.*column.z;
    float density=uAir.x*uAerial.x*path;
    // Wavelength-dependent molecular loss and a broader aerosol spectrum.
    vec3 r=density*vec3(.106,.247,.594)*molecular;
    vec3 m=density*vec3(.56,.55,.53)*uAerial.y*aerosol;
    vec3 extinction=r+m;
    vec3 trans=exp(-extinction);
    float mu=clamp(dot(ray,uSun.xyz),-1.,1.);
    float rayleigh=3.*(1.+mu*mu)/(16.*PI);
    float mie=mix(phaseHG(mu,-.21),phaseHG(mu,uAerial.z),.83);
    vec3 scatter=r*rayleigh*sunlit.x+.88*m*mie*sunlit.y;
    vec3 directSun=solar()*(.32+uEffects.z)*scatter/max(extinction,vec3(.00001));
    // The local sky is the diffuse source. Let it fill dense shadowed
    // columns, while keeping the direct solar term directional.
    vec3 diffuse=fogColor(ray)*(.36+.24*(1.-trans));
    return color*trans+(1.-trans)*(directSun+diffuse);
}
// @end
void main() {
    float depth=texture(t9,uv).r;
    vec3 p=reconstruct(uv,depth);
    vec3 ray=unit(p-uEye.xyz);
    float dist=length(p-uEye.xyz);
    bool background=depth>=0.9999999;
    float airSide=uEye.y-uLake.x;
// @if swell
    if(uSwell.z!=0u)airSide=uLake.w<-.5?-1.:1.;
// @end
// @if stellar
    if(uStar.w>0.) {
        vec2 disk=starInterval(uEye.xyz,ray);
// @if satellite
        float moon=moonHit(uEye.xyz,ray).z;
        if(moon>0. && (disk.x<0. || moon<disk.x))disk.x=moon;
// @end
        if(disk.x>0. && disk.x<dist) {
            dist=disk.x;
            background=true;
        }
    }
// @end
    vec3 color=texture(t11,uv).rgb;
    vec4 indirect=vec4(0.);
// @if water
    // The lake already has a planar reflection. Avoid tracing or gathering
    // indirect light for the hidden bed, except in the diagnostic views.
    float surfaceDistance=waterDistance(ray,dist);
    bool water=surfaceDistance<dist;
// @else
    const bool water=false;
// @end
// @if reflections
    if(!background && !water && uOptions.x>=2. && dist<70. && uDebug.x<0.5 &&
       (uLake.z<0.5 || airSide>0.))
        color=reflectedLight(color,p,ray,dist,depth);
// @end
// @if indirect
    if(!background && (!water || uDebug.x>0.5) && (uEffects.x>0. || uEffects.y>0.)) {
        indirect=filterIndirect(dist);
        float openLight=1.;
// @if contact_shadows
        if(uContacts[0].y>.5&&uContacts[0].x>0.&&abs(textureLod(t8,uv,0.).a*255.-1.)>.5)
            openLight=contactOpen(p,unpackNormal(textureLod(t7,uv,0.).rg));
// @end
        // Standard SSAO, when enabled instead of the horizon pass, can
        // only add the occlusion still missing from the lighting pass.
        color*=min(1.,(1.-min(0.86,indirect.a*uEffects.x))/openLight);
        if(uEffects.y>0.) {
            vec3 base=toLinear(texture(t6,uv).rgb);
            vec4 m=texture(t7,uv);
            float nv=clamp(dot(unpackNormal(m.rg),-ray),.023,1.);
            vec3 f0=mix(vec3(.04),base,m.a);
            vec3 diffuse=base*(1.-m.a)*(1.-ggxEnergy(f0,m.b,nv).spec);
            color+=diffuse*indirect.rgb*(uEffects.y*openLight);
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
        if(uContacts[0].y<.5 && uContacts[0].x>0. && dist<50.) color*=contactVisibility(p);
// @end
// @if aerial
        if(uAerial.x<=0.) {
// @end
        float transmission=transmittance(uEye.xyz,p);
// @if ocean
        if(water && uLake.z>2.5)transmission=max(transmission,.58);
 // @end
        color=mix(fogColor(ray),color,transmission);
// @if aerial
        }
// @end
// @if water
        if(uLake.z>0.5 && airSide<0.) color=mix(toLinear(uWater.rgb),color,exp(-dist*0.266));
// @end
    }
// @if volumetrics
// @if aerial
    if(uAerial.x>0.) {
        if(uLake.z<.5||airSide>=0.)
            color=aerialPerspective(color,ray,dist,background);
    }else
// @end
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
// @if horizon_ao
        if(mode==3&&uHorizon.x>0.)
            color=vec3(1.-horizonFilter(uv,reconstruct(uv,depth),unpackNormal(m.rg),t9,t7).w);
// @end
        if(mode==4)color=indirect.rgb*2.;
// @if radiance
        if(mode==4 && !background && uRadiance.w>0.)color=radianceDiffuse(p,unpackNormal(m.rg),vec3(0.));
// @end
        if(mode==5)color=vec3(1.-exp(-dist*0.023));
        if(mode==6)color=texture(t11,uv).rgb;
        if(mode==7)color=vec3(m.b,m.a,0.);
// @if shadow_pages
        if(mode==8)color=texture(t11,uv).rgb;
// @end
        if(background)color=vec3(0.027);
    }
    fragColor=vec4(max(vec3(0.),color),log2(1.+dist)/13.);
}
