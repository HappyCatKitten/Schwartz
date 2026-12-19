// Directional, dispersive waves in metres. Only the longer wavelengths
// displace the intersection. Short waves contribute to the shading normal.
// @if landscapes
#ifdef SC_LANDSCAPES
uniform sampler2DArray t37;
#endif
// @end
vec2 slope(vec2 p);
vec3 swell(vec2 p,float time){
    // For each component omega = sqrt(g k), direction = (kx,kz)/k.
    const vec4 kx=vec4(.281,.491,.672,-.177);
    const vec4 kz=vec4(.183,-.028,.727,.522);
    const vec4 amplitude=vec4(.122,.091,.052,.044);
    vec4 phase=kx*p.x+kz*p.y-vec4(1.813,2.197,3.116,2.326)*time;
    vec4 dx=amplitude*cos(phase);
    return vec3(dot(kx,dx),dot(kz,dx),dot(amplitude,sin(phase)))*uLake.y;
}
float seaHit(vec3 ray,float distance){
    if(distance>1800.)return distance;
    float t=uEye.w*max(uSky.z,.05);
    vec2 p=uEye.xz+ray.xz*distance;
    float lift=swell(p,t).z;
    float fade=smoothstep(.021,.22,-ray.y);
    // One bounded Newton step. Near the horizon a tangent intersection
    // can otherwise jump over hundreds of metres between frames.
    float travel=lift/max(.14,-ray.y);
    vec3 surface=swell(p-ray.xz*travel,t);
    travel+=(surface.z+travel*ray.y)/max(.14,dot(surface.xy,ray.xz)-ray.y);
    return max(.02,distance-fade*clamp(travel,-2.,2.));
}
vec3 seaNormal(vec2 p,float dist,float time,out float foam) {
    vec3 longWave=swell(p,time);
    vec2 advect=vec2(.65,.31)*time;
    vec2 q=p-longWave.xy*2.7;
    vec2 s=slope(q*vec2(.37,.19)-advect*.73)*.104;
    s+=slope(q.yx*vec2(.71,.81)-advect.yx*.88).yx*.083;
    float close=1.-smoothstep(80.,660.,dist);
    float fine=1.-smoothstep(20.,155.,dist);
    q+=s*1.04;
    s+=slope(q*vec2(1.88,2.32)-advect*1.8)*.081*close;
    s+=slope(q*vec2(4.33,6.45)+advect.yx*2.1)*.059*fine;
    s+=slope(q*vec2(13.13,15.73)-advect*3.4)*.041*fine*fine;
    float far=1.-smoothstep(280.,1850.,dist);
    vec2 total=(longWave.xy+s*uLake.y)*far;
    foam=smoothstep(.165,.348,length(total))*
        smoothstep(.055,.185,longWave.z)*(1.-smoothstep(180.,685.,dist));
    return unit(vec3(-total.x,1.,-total.y));
}
vec3 seaColor(vec2 st,vec3 ray,float dist,float thickness,
              sampler2D mirrorMap,sampler2D depthMap,sampler2D colorMap) {
    vec3 p=uEye.xyz+ray*dist;
    float time=uEye.w*max(.05,uSky.z);
    float foam;
    vec3 n=seaNormal(p.xz,dist,time,foam);
    vec3 r=reflect(ray,n);
    float nv=sat(dot(n,-ray)), glancing=sat(-ray.y);
    float f=.0204+.9796*pow5(1.-max(nv,glancing*.42));
    // Integrate the unresolved short waves at grazing angles. A perfectly
    // smooth infinite plane would mirror the sky out to the horizon.
    f*=1.-.56*smoothstep(230.,1300.,dist);
    // Steer the reflection along screen right and camera forward so a
    // camera turn doesn't reverse the ripples.
    vec3 forward=unit(vec3(viewRay(vec2(.5)).x,.0,viewRay(vec2(.5)).z)+vec3(0,0,.0001));
    vec2 warp=vec2(dot(n.xz,vec2(-forward.z,forward.x)),dot(n.xz,forward.xz));
    vec2 q=st+warp*vec2(.125,.33)*(.52+nv);
    float border=smoothstep(0.,.042,min(min(q.x,1.-q.x),min(q.y,1.-q.y)));
    vec3 sky=skyColor(unit(vec3(r.x,abs(r.y),r.z)),2.1);
    vec3 reflected=sky;
    if(uLake.w>.5) {
        vec2 stretch=vec2(.0002,.0014+.0048*(1.-nv));
        vec3 image=texture(mirrorMap,q).rgb*.5;
        image+=.25*(texture(mirrorMap,q+stretch).rgb+texture(mirrorMap,q-stretch).rgb);
        reflected=mix(sky,image,border*.96);
    }
    float shade=shadow(p,vec3(0,1,0));
    float shelter=1.;
// @if landscapes
#ifdef SC_LANDSCAPES
    if(uLand[3].a>0.){
        vec2 at=(p.xz-vec2(uLand[4].a,uLand[5].a))*uLand[6].a;
        vec4 transfer=textureLod(t37,vec3(at,uLand[3].a-1.),0.);
        float weight=1.-smoothstep(.97,.999,max(abs(at.x*2.-1.),abs(at.y*2.-1.)));
        shade=mix(shade,transfer.g,weight);
        shelter=mix(1.,transfer.r,weight);
    }
#endif
// @end
    vec2 refractUV=clamp(st-warp*.096*sat(thickness*.42),.001,.999);
    vec3 samplePos=reconstruct(refractUV,texture(depthMap,refractUV).r);
    if(samplePos.y>p.y || dot(samplePos-p,ray)<0.)refractUV=st;
    vec3 bed=texture(colorMap,refractUV).rgb;
    float depth=max(.0,thickness*glancing);
    float path=min(110.,mix(thickness,depth,.46));
    vec3 trans=exp(-vec3(.69,.245,.201)*path);
    float shallows=1.-smoothstep(.0,10.,depth);
    float silt=noise(p.xz*.012+.28*n.xz)*.74+noise(p.xz*.031)*.26;
    vec3 deep=toLinear(uWater.rgb)*vec3(.67,.61,.86);
    vec3 clear=vec3(.014,.42,.35);
    vec3 scatter=mix(deep,clear,shallows*(.38+.49*silt));
    scatter*=.19*shelter+.86*shade;
    if(depth<7.) {
        vec2 caustic=p.xz-n.xz*.5;
        vec2 ridges=slope(caustic*1.26+time*.27)+.6*slope(caustic*1.77-time*.39);
        float light=exp(-4.4*abs(ridges.x*ridges.y));
        bed*=vec3(.83,.94,.98)*(.73+.83*light*shade);
    }
    vec3 transmitted=mix(scatter,bed,trans);
    vec3 h=unit(uSun.xyz-ray);
    float nh=sat(dot(n,h)),vh=sat(dot(-ray,h));
    float rough=.053+.083*smoothstep(120.,800.,dist);
    float a2=rough*rough;
    float micro=a2/(PI*sq(1.-nh*nh*(1.-a2)));
    float glitter=min(4.5,micro*(.02+.98*pow5(1.-vh))/(4.*max(nv,.09)));
    vec3 color=mix(transmitted,reflected,f)+solar()*glitter*shade;
    vec2 wind=vec2(.54,.18)*time;
    float grains=noise(p.xz*3.71-wind+n.xz)+.41*noise(p.xz*11.37+wind*1.4);
    float breaker=.34+.17*sin(5.3*depth-.86*time)+.16*noise(p.xz*.91);
    float line=1.-smoothstep(breaker*.13,breaker+.25,depth);
    foam+=line*smoothstep(.37,1.05,grains);
    return mix(color,vec3(.67,.82,.83)*(.35+1.12*shade),sat(foam*.79));
}
