// Resolve one dielectric shell against the previously composed scene.
// The private depth attachment keeps the nearest face within this group.
in vec3 worldPos;
in vec3 geometricNormal;
flat in vec4 colorId;
flat in vec4 surface; // roughness, tint opacity, glass IOR, thickness in metres
uniform sampler2D t9;
uniform sampler2D t45;
out vec4 fragColor;

struct GlassSlab {
    vec3 inside;
    float path;
    vec3 transmit;
    vec3 reflectance;
};
GlassSlab glassSlab(vec3 ray,vec3 n,vec3 tint,float opacity,float ior,float thickness) {
    vec3 inside=refract(ray,n,1./ior);
    float ci=sat(-dot(ray,n)),ct=max(.00001,-dot(inside,n));
    float path=thickness/ct;
    float rs=(ci-ior*ct)/max(.00001,ci+ior*ct);
    float rp=(ior*ci-ct)/max(.00001,ior*ci+ct);
    float f=ior<=1.?0.:.5*(rs*rs+rp*rp);
    // Tint specifies transmittance through 5 mm of material. Beer-Lambert
    // attenuation uses the longer path at oblique incidence. Sum the
    // incoherent returns between parallel faces as a geometric series.
    vec3 reference=mix(vec3(1.),tint,opacity);
    vec3 a=pow(max(reference,vec3(.00001)),vec3(path/.005));
    vec3 t=a*sq(1.-f)/max(vec3(.00001),1.-f*f*a*a);
    return GlassSlab(inside,path,t,vec3(f)+a*f*t);
}

// Reject foreground texels before interpolation, including opaque objects
// at the edge of an offset lookup and previously resolved nearer panels.
vec4 glassTap(vec2 pixel,vec2 slope,float distanceToGlass,float weight) {
    if(any(lessThan(pixel,vec2(0.))) || any(greaterThanEqual(pixel,uSize.xy)))return vec4(0.);
    ivec2 at=ivec2(pixel);
    float plane=gl_FragCoord.z+dot(pixel+.5-gl_FragCoord.xy,slope);
    if(texelFetch(t9,at,0).r<plane)return vec4(0.);
    vec4 c=texelFetch(t45,at,0);
    if(exp2(13.*c.a)-1.<distanceToGlass*.996)return vec4(0.);
    return vec4(c.rgb,1.)*weight;
}

vec3 glassBackground(GlassSlab slab,vec3 ray,vec4 center,vec2 slope,float dist,float rough,float ior) {
    // At the second interface the ray returns to its incident direction.
    // Project the lateral offset at the background depth, not the pane.
    float behind=max(dist,exp2(13.*center.a)-1.);
    vec4 direction=uClip*vec4(ray,0.);
    vec4 shift=uClip*vec4(slab.inside*slab.path,0.);
    float w=max(.0001,direction.w);
    vec2 delta=.5*(shift.xy-direction.xy*(shift.w/w))/(behind*w);
    vec2 pixel=gl_FragCoord.xy+delta*uSize.xy;
    vec2 corner=floor(pixel-.5),f=fract(pixel-.5);
    float gap=1.-dist/behind;
    float radius=min(14.,.35*sq(rough)*(1.-1./ior)*gap*uSize.y/max(.45,length(uWorld[1].xyz)));
    float blur=.86*smoothstep(.35,1.75,radius);
    vec4 sum=vec4(0.);
    for(int i=0;i<4;i++) {
        vec2 shift=vec2(float(i&1),float(i>>1));
        vec2 weight=mix(1.-f,f,shift);
        sum+=glassTap(corner+shift,slope,dist,weight.x*weight.y*(1.-blur));
    }
    if(blur>0.) {
        const vec2 disk[4]=vec2[4](vec2(.31,.1),vec2(-.18,.54),vec2(-.63,.37),vec2(.69,.61));
        for(int i=0;i<4;i++) {
            vec2 off=disk[i]*radius;
            sum+=glassTap(floor(pixel+off),slope,dist,blur*.125);
            sum+=glassTap(floor(pixel-off),slope,dist,blur*.125);
        }
    }
    return mix(center.rgb,sum.rgb/max(sum.a,.0001),smoothstep(.05,.4,sum.a));
}

float glassHighlight(vec3 n,vec3 view,vec3 l,float f0,float a2) {
    float nl=sat(dot(n,l)),nv=max(.023,dot(n,view));
    vec3 h=unit(view+l);
    float nh=sat(dot(n,h)),vh=sat(dot(view,h));
    float d=a2/(PI*sq((1.-nh*nh)+a2*nh*nh));
    float smith=.5/max(1.e-6,nl*sqrt(nv*nv*(1.-a2)+a2)+nv*sqrt(nl*nl*(1.-a2)+a2));
    return d*smith*mix(f0,1.,pow5(1.-vh))*nl;
}

vec3 glassLighting(vec3 p,vec3 n,vec3 view,float ior,float rough) {
    if(ior<=1.)return vec3(0.);
    float f0=sq((ior-1.)/(ior+1.));
    float a2=sq(sq(max(rough,.08)));
    float visibility=shadow(p,n);
// @if weather
    visibility*=weatherShadow(p);
// @end
    vec3 light=solar()*(glassHighlight(n,view,uSun.xyz,f0,a2)*visibility);
    ivec2 tile=clamp(ivec2(gl_FragCoord.xy*uSize.zw*vec2(16,8)),ivec2(0),ivec2(15,7));
    int cell=tile.x+16*tile.y;
    uint bits=uTileLights[cell/4][cell%4];
    while(bits!=0u) {
        uint one=bits&(~bits+1u);
        int i=int(floatBitsToUint(float(one))>>23u)-127;
        bits=bits&(bits-1u);
        vec3 l=lights[i].posRadius.xyz-p;
        float range=lights[i].posRadius.w;
        float d2=dot(l,l);
        if(d2>=range*range)continue;
        float falloff=sq(sat(1.-sq(d2/(range*range))))/(.18+d2);
// @if spotlights
        falloff*=coneGain(i,-l);
// @end
        float spread=a2;
// @if rect_lights
        if(lights[i].cone.w<0.) {
            vec3 u=lights[i].rectU.xyz,v=lights[i].rectV.xyz;
            spread=min(1.,a2+.125*(dot(u,u)+dot(v,v))/max(d2,.001));
        }
// @end
        light+=lights[i].power.rgb*(falloff*glassHighlight(n,view,unit(l),f0,spread));
    }
    return light;
}

void main() {
    vec2 slope=vec2(dFdx(gl_FragCoord.z),dFdy(gl_FragCoord.z));
    ivec2 pixel=ivec2(gl_FragCoord.xy);
    if(gl_FragCoord.z>=texelFetch(t9,pixel,0).r)discard;
    vec3 p=worldPos;
    float dist=length(p-uEye.xyz);
    vec4 background=texelFetch(t45,pixel,0);
    if(exp2(13.*background.a)-1.<dist*.996)discard;
    vec3 ray=unit(p-uEye.xyz);
    vec3 n=unit(geometricNormal);
    if(dot(n,ray)>0.)n=-n;
    float rough=sat(surface.x),ior=max(1.,surface.z);
    GlassSlab slab=glassSlab(ray,n,toLinear(colorId.rgb),sat(surface.y),ior,max(0.,surface.w));
    vec3 through=glassBackground(slab,ray,background,slope,dist,rough,ior);
    vec3 r=reflect(ray,n);
    float horizon=smoothstep(-.14-rough*.68,.04+rough*.44,r.y);
    float day=smoothstep(-.2,.18,uSun.y);
    vec3 reflected=mix(vec3(.09,.097,.1)*day,skyColor(r,rough*8.2),horizon)*skyLight();
// @if probes
    if(uProbe.w>0. && rough<.54)reflected=localReflection(reflected,p,r,rough);
// @end
// @if reflection_maps
    reflected=captureReflection(reflected,p,r,rough);
// @end
    vec3 front=slab.reflectance*reflected+glassLighting(p,n,-ray,ior,rough);
// @if contact_shadows
    if(uContacts[0].y<.5 && uContacts[0].x>0. && dist<50.)front*=contactVisibility(p);
// @end
    // The background already contains the eye-to-pane atmosphere. Keep
    // that segment once even where the glass absorbs background light.
    float clear=transmittance(uEye.xyz,p);
    vec3 color=slab.transmit*through+clear*front+(1.-slab.transmit)*(1.-clear)*fogColor(ray);
    fragColor=vec4(clamp(color,vec3(0.),vec3(120.)),log2(1.+dist)/13.);
}
