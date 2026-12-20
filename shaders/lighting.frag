in vec2 uv;
out vec4 fragColor;
uniform sampler2D t6;
uniform sampler2D t7;
uniform sampler2D t8;
uniform sampler2D t9;
// @if material_layers
uniform sampler2D t39;
// @else
// @if surfaces
#ifdef SC_SURFACES
uniform sampler2D t39;
#endif
// @end
// @end

// GGX microfacets, Smith joint visibility and Schlick Fresnel.
vec3 direct(vec3 n,vec3 view,vec3 l,vec3 diffuse,vec3 f0,GGXEnergy energy,float a2,float nv,bool foliage) {
    float nl=dot(n,l);
    float back=foliage?(sat(-nl)*0.43+0.12)*pow(sat(dot(-view,l)),2.):0.;
    nl=sat(nl);
    vec3 h=unit(view+l);
    float nh=sat(dot(n,h)),vh=sat(dot(view,h));
    // Cross products retain precision around polished highlights.
    vec3 axis=cross(n,h);
    float d=a2/(PI*sq(max(a2,dot(axis,axis)+a2*nh*nh)));
    float g=0.5/max(1.e-6,nl*sqrt(nv*nv*(1.-a2)+a2)+nv*sqrt(nl*nl*(1.-a2)+a2));
    vec3 f=mix(f0,vec3(1),pow5(1.-vh));
// @if material_layers
    float dg=d*g;
    if(optical.stretch>0.)dg=stretchDG(n,view,l,h,nh,nl,nv,a2);
    vec3 lower=(ggxBroad(f0,energy,diffuse,nl)+dg*f)*nl;
    if(optical.coverage>0.)lower=filmDirect(lower,nv,nl,nh,vh,dot(axis,axis));
    return lower+diffuse*back*vec3(.84,.78,.38);
// @else
    return (ggxBroad(f0,energy,diffuse,nl)+d*g*f)*nl+diffuse*back*vec3(0.84,0.78,0.38);
// @end
}
// @if canopy
#ifdef SC_LANDSCAPES
// A thin leaf receives diffuse back lighting and a broader forward lobe
// when viewed against the sun. Both lobes depend on projected leaf area.
float canopySun(vec3 n,vec3 view) {
    float cosine=dot(n,uSun.xyz);
    float back=sat(-cosine);
    float edge=1.-abs(cosine);
    float forward=sq(sq(sat(dot(-view,uSun.xyz))));
    return (.17*edge+.78*back+forward*(.37*edge+1.12*back))/PI;
}
#endif
// @end
// @if plumes
// A narrow spot is also an exhaust source. Integrate a pair of ellipsoidal
// Gaussians analytically along the visible part of the ray. Transform the
// ray rather than the covariance to retain precision far from the nozzle.
float gasColumn(vec3 eye,vec3 ray,vec3 axis,float span,float radius,float limit) {
    float k=radius/span-1.;
    vec3 o=eye+axis*(dot(eye,axis)*k);
    vec3 v=ray+axis*(dot(ray,axis)*k);
    float velocity=length(v);
    vec3 dir=v/velocity;
    float mid=-dot(dir,o);
    vec3 offset=o+mid*dir;
    float edge=1.6*radius;
    float visible=smoothstep(-edge,edge,mid)-smoothstep(-edge,edge,mid-limit*velocity);
    return exp(-dot(offset,offset)/sq(radius))*visible/sqrt(velocity);
}
vec3 exhaustLight(vec3 eye,vec3 ray,float limit,bool mirror) {
    vec2 pair=starInterval(eye,ray);
    if(pair.x>0.)limit=min(limit,pair.x);
    ivec2 tile=clamp(ivec2(uv*vec2(16,8)),ivec2(0),ivec2(15,7));
    int cell=tile.x+16*tile.y+(mirror?128:0);
    uint bits=uTileLights[cell/4][cell%4];
    vec3 sum=vec3(0.);
    while(bits!=0u) {
        uint one=bits&(~bits+1u);
        int i=int(floatBitsToUint(float(one))>>23u)-127;
        bits&=bits-1u;
        PointLight lamp=lights[i];
        if(lamp.cone.w<.98)continue;
        float reach=lamp.posRadius.w;
        vec3 p=eye-lamp.posRadius.xyz;
        vec3 axis=lamp.cone.xyz;
        float radius=reach*sqrt(max(.0001,1.-sq(lamp.cone.w)));
        float along=dot(p,axis);
        float speed=dot(ray,axis);
        // Keep only the half-space beyond the nozzle.
        float entry=0.;
        float exitAt=limit;
        if(speed>.00001)entry=max(0.,-along/speed);
        else if(speed<-.00001)exitAt=min(limit,-along/speed);
        else if(along<0.)continue;
        if(entry>=exitAt)continue;
        p+=entry*ray;
        float core=gasColumn(p,ray,axis,reach*.24,radius*.46,exitAt-entry);
        float tail=gasColumn(p,ray,axis,reach*.455,radius*.79,exitAt-entry);
        // A hot axial filament inside a broader, cooler annular sheath.
        // Shift the waist downstream and clip it to the same visible ray.
        if(tail>.0001){
            float thread=gasColumn(p-.085*reach*axis,ray,axis,reach*.221,radius*.211,exitAt-entry);
            float jacket=gasColumn(p-.196*reach*axis,ray,axis,reach*.307,radius*.56,exitAt-entry);
            float body=gasColumn(p-.196*reach*axis,ray,axis,reach*.307,radius*.41,exitAt-entry);
            vec3 inner=vec3(2.6,1.43,1.)*thread*.79;
            vec3 outer=vec3(.37,1.12,1.54)*max(0.,jacket-body)*1.12;
            sum+=lamp.power.rgb*(inner+outer+core*1.45+tail*.167);
        }
    }
    return sum;
}
// @end
void main() {
    float depth=texture(t9,uv).r;
    bool mirror=uPass.x>0.5;
    vec3 eye=uEye.xyz;
    if(mirror)eye.y=2.*uLake.x-eye.y;
    vec3 p=reconstruct(uv,depth);
    vec3 shadowPoint=p;
    float waterSun=1.;
// @if water
    if(!mirror && uLake.z>.5 && (uLake.z<1.5 || uLake.z>2.5 || uDebug.x>.5)) {
        float distanceToBed=length(p-eye);
        vec3 direction=unit(p-eye);
        float t=waterDistance(direction,distanceToBed);
        if(t<distanceToBed) {
            shadowPoint=eye+t*direction;
            waterSun=shadow(shadowPoint,vec3(0.,1.,0.));
        }
    }
// @end
    // Keep diagnostic shadow lookups with the regular sun lighting. The
    // composite pass can now use all reflection sources even on 16 units.
    int diagnostic=int(uDebug.x+.5);
    bool shadowView=diagnostic==6;
// @if shadow_pages
    shadowView=shadowView||diagnostic==8;
// @end
    if(!mirror && shadowView) {
        vec3 receiver=unpackNormal(texture(t7,uv).rg);
// @if canopy
#ifdef SC_LANDSCAPES
        vec4 transfer=texture(t39,uv);
        if(transfer.a==0. && any(greaterThan(transfer.rgb*uCanopy.x,vec3(0.))) && dot(receiver,uSun.xyz)<0.)
            receiver=-receiver;
#endif
// @end
        float shade=shadow(shadowPoint,receiver);
        fragColor=vec4(vec3(shade),waterSun);
// @if shadow_pages
        if(diagnostic==8)fragColor.rgb=pageDebug(shadowPoint,shade);
// @end
        return;
    }
// @if stellar
    vec3 envelope=vec3(0.);
    if(uStar.w>0.) {
        vec3 ray=viewRay(uv);
        if(mirror)ray.y=-ray.y;
        bool sky=depth>=.9999999;
// @if satellite
        float pixelAngle=length(fwidth(ray))*.65;
// @end
        float limit=sky ? 1e15:length(p-uEye.xyz);
        bool covered=stellarSky(eye,ray,limit,sky,envelope);
// @if satellite
        if(uSatellite.w>0.) {
            vec3 moon=moonHit(eye,ray);
            float disk=starInterval(eye,ray).x;
            float clearPath=disk>0.?min(disk,limit):limit;
            if(moon.x>0. && moon.y<1.17 && (moon.z>0.?moon.z:moon.x*uSatellite.w)<clearPath) {
                vec3 tangent=(eye-uSatellite.xyz)/uSatellite.w+ray*moon.x;
                vec3 sun=unit(uStar.xyz-uSatellite.xyz);
                float pixel=moon.x*pixelAngle;
                if(moon.z>0.){
                    vec3 n=unit(tangent-ray*sqrt(max(0.,1.-sq(moon.y))));
                    float clock=uStellarCycle.x<0.?uEye.w:uStellarCycle.x;
                    envelope=moonSurface(n,sun,ray,pixel,clock);
                    covered=true;
                    limit=moon.z;
                }
                envelope+=moonAtmosphere(unit(tangent),sun,moon.y-1.,pixel);
            }
        }
// @end
// @if plumes
        envelope+=exhaustLight(eye,ray,limit,mirror);
// @end
        if(covered) {
            fragColor=vec4(min(envelope,vec3(120.)),waterSun);
            return;
        }
    }
// @end
    if(depth>=0.9999999) {
        vec3 ray=viewRay(uv);
        if(mirror)ray.y=-ray.y;
        vec3 sky=skyColor(ray,mirror?1.65:0.);
        float air=max(0.,1.-max(0.,ray.y)*9.);
        float horizon=0.29*air*air*sat(uAir.x*300.);
// @if water
        // At grazing angles a long path through the water's boundary layer
        // should approach the same colour from either side of the horizon.
        if (uLake.z>0.5 && eye.y>uLake.x)
            horizon=max(horizon,(1.-smoothstep(0.,0.107,ray.y))*sat(uAir.x*1400.));
// @if ocean
        if(uLake.z>2.5)horizon=.28*(1.-smoothstep(0.,.065,ray.y));
// @end
// @end
        sky=mix(sky,fogColor(ray),horizon);
        fragColor=vec4(sky,waterSun);
        return;
    }
    if(mirror) p.y=2.*uLake.x-p.y;
    vec4 a=texture(t6,uv);
    vec4 b=texture(t7,uv);
    vec4 meta=texture(t8,uv);
    vec3 base=toLinear(a.rgb);
    vec3 n=unpackNormal(b.rg);
    float rough=b.b,metal=b.a;
    vec3 view=unit(eye-p);
    float nv=clamp(dot(n,view),.023,1.);
    vec3 f0=mix(vec3(0.04),base,metal);
    GGXEnergy energy=ggxEnergy(f0,rough,nv);
    vec3 diffuse=base*(1.-metal)*(1.-energy.spec);
    float a2=sq(sq(max(0.08,rough)));
    bool foliage=abs(meta.a*255.-1.)<0.5;
    vec3 receiverNormal=n;
// @if material_layers
    vec4 baked=readLayer(textureLod(t39,uv,0.),n,nv);
// @end
// @if surfaces
#ifdef SC_SURFACES
// @if material_layers
// @else
    vec4 baked=texture(t39,uv);
// @end
// @if canopy
#ifdef SC_LANDSCAPES
    vec3 through=baked.rgb*uCanopy.x;
    bool plant=baked.a==0. && any(greaterThan(through,vec3(0.)));
    if(plant) {
        // Bias the shadow lookup toward the incident side of a thin
        // sheet, including when its visible normal faces away from the sun.
        if(dot(n,uSun.xyz)<0.)receiverNormal=-n;
        foliage=false;
    }
#endif
// @end
#endif
// @end
    float vis=shadow(p,receiverNormal);
// @if surfaces
#ifdef SC_SURFACES
    if(baked.a>0. && baked.a<.5)vis=baked.g;
#endif
// @end
// @if contact_shadows
    bool thin=foliage;
// @if canopy
#ifdef SC_LANDSCAPES
    thin=thin||plant;
#endif
// @end
    vec4 supportProfile=thin?vec4(0.):contactProfile(p,n);
    vis=min(vis,contactRay(supportProfile,uSun.xyz));
// @end
// @if weather
    vis*=weatherShadow(p);
// @end
    vec3 sun=solar();
    vec3 lit=direct(n,view,uSun.xyz,diffuse,f0,energy,a2,nv,foliage)*sun*vis;
// @if stellar
    if(uStar.w>0.) {
        // The photosphere is an extended light source. Its glossy disk
        // also appears in the specular environment, so omit the delta lobe.
        vec3 toSun=uStar.xyz-p;
        vec3 l=unit(toSun);
        float radius=min(1.,uStar.w*inversesqrt(max(dot(toSun,toSun),1.e-6)));
        float nl=dot(n,l);
        float form=mix(max(0.,nl),sq(max(0.,nl+radius))/max(.0001,4.*radius),step(abs(nl),radius));
        float cone=smoothstep(.90,.99,dot(l,uSun.xyz));
        vis=mix(1.,vis,cone);
        vec3 irradiance=vec3(1.,.475,.179)*uPlasma.x*(6.55*min(3.,sq(3.*radius)));
        lit=diffuse*irradiance*(form*vis/PI)+envelope;
        // A cold, oblique key on the backs of the collectors. It follows
        // the bright limb of the nebula in the environment.
        vec3 blue=unit(vec3(-.62,.52,.587));
        float visibility=.15+.85*sat(-dot(l,n)+.18);
        lit+=direct(n,view,blue,diffuse,f0,energy,max(a2,.0049),nv,false)*
             vec3(.38,.82,1.39)*visibility*uPlasma.z;
        float grazing=pow(1.-nv,4.)*smoothstep(-.19,.30,nl)*vis*(1.-.94*max(0.,nl));
        lit+=grazing*vec3(1.,.414,.11)*uPlasma.x*min(3.4,radius*8.);
    }
// @end
// @if canopy
#ifdef SC_LANDSCAPES
    if(plant)lit+=through*sun*(canopySun(n,view)*vis);
#endif
// @end
// @if material_layers
    // Filter the single reflection ray, retaining base GGX for direct lights.
    rough=layerFilter(rough,metal);
// @end
    float up=n.y*0.5+0.5;
    float day=smoothstep(-0.2,0.18,uSun.y);
    vec3 hemisphere=mix(vec3(0.218,0.187,0.15),vec3(0.51,0.65,0.84),up);
    hemisphere*=mix(vec3(0.048,0.067,0.135),vec3(1),day);
    // Ambient scales the sky. A lamp or emissive surface can illuminate
    // a closed room even when there is no ambient light.
// @if landscapes
#ifdef SC_LANDSCAPES
    if(uLand[1].x>0.)hemisphere=skyIrradiance(n);
#endif
// @end
    hemisphere*=skyLight();
// @if storm_sky
    hemisphere=stormAmbient(hemisphere,up);
// @end
    vec3 ambient=diffuse*hemisphere;
    vec3 refl=reflect(-view,n);
    float horizon=smoothstep(-0.14-rough*0.68,0.04+rough*0.44,refl.y);
    vec3 specEnv=hemisphere;
    if(metal>0.03 || rough<0.54) {
        vec3 upper=skyColor(refl,rough*8.2);
        specEnv=mix(vec3(0.09,0.097,0.1)*day,upper,horizon)*skyLight();
    }
// @if stellar
    if(uStar.w>0.) {
        ambient=diffuse*stellarFill(n)*skyLight();
        specEnv=stellarSpecular(p,refl,rough,vis);
    }
// @end
// @if radiance
    vec3 liveReturn=vec3(0.);
    float liveConfidence=0.;
    if (uRadiance.w>0.) {
// @if surfaces
#ifdef SC_SURFACES
        if(baked.a>0.) {
            // The authored map retains high frequency sky visibility. Only
            // sample returned light here so open sky isn't counted twice.
            liveReturn=radianceDiffuse(p,n,vec3(0.),liveConfidence);
        } else
#endif
// @end
        {
            ambient=diffuse*radianceDiffuse(p,n,hemisphere);
            if(metal>0.03 || rough<0.54)specEnv=radianceSpecular(p,n,refl,rough,specEnv);
        }
    }
// @end
// @if probes
    if(uProbe.w>0. && rough<.54)
        specEnv=localReflection(specEnv,p,refl,rough);
// @end
// @if surfaces
#ifdef SC_SURFACES
    if(baked.a>.5) {
        ambient=diffuse*(exp2(14.*baked.rgb)-1.)/32.;
// @if radiance
        // The local atlas includes direct lamp lighting and one static
        // return. Preserve its penumbrae, folding in the live coloured field.
        ambient+=diffuse*liveReturn*(.32+.36*specularVisibility(baked));
// @end
        specEnv*=specularVisibility(baked);
    } else if(baked.a>0.) {
        vec3 skyDiffuse=vec3(.49,.70,.96)*skyLight();
// @if landscapes
#ifdef SC_LANDSCAPES
        if(uLand[1].x>0.)skyDiffuse=skyIrradiance(n)*skyLight()/max(.28,.5+.5*n.y);
#endif
// @end
        vec3 scattered=mix(vec3(.025,.034,.049),vec3(.08,.084,.085),up)*(baked.a*2.)*skyLight();
        vec3 bounced=sun*(baked.b*baked.b/PI);
// @if radiance
        // Blend out the stored monochrome return as directional probes
        // become reliable. Keep detail around doorways and narrow recesses.
        bounced=bounced*(1.-.78*liveConfidence)+liveReturn*(.52+.48*sat(2.*baked.a));
// @end
        ambient=diffuse*(skyDiffuse*baked.r+scattered+bounced);
        specEnv*=specularVisibility(baked);
    }
#endif
// @end
// @if reflection_maps
    // The local capture already contains the room’s sky visibility.
    specEnv=captureReflection(specEnv,p,refl,rough);
// @end
// @if canopy
#ifdef SC_LANDSCAPES
    if(plant) {
        // Diffuse sky enters the reverse side even in cast shadow.
        vec3 opposite=uLand[1].x>0.?skyIrradiance(-n)*skyLight():hemisphere;
        ambient+=.29*through*opposite;
    }
#endif
// @end
    vec2 environmentGain=vec2(1.);
// @if horizon_ao
    if(!mirror&&uHorizon.x>0.) {
        float openMaterial=a.a;
// @if surfaces
#ifdef SC_SURFACES
        if(baked.a>0.)openMaterial*=specularVisibility(baked);
#endif
// @end
        vec4 field=horizonFilter(uv,p,n,t9,t7);
        environmentGain=horizonTerms(field,n,view,rough,openMaterial);
    }
// @end
// @if contact_shadows
    vec2 materialOpen=vec2(a.a,glossyOcclusion(a.a,nv,rough));
#ifdef SC_SURFACES
    if (baked.a>0.)materialOpen*=specularVisibility(baked);
#endif
    environmentGain=contactTerms(environmentGain,1.-supportProfile.w,rough,materialOpen);
// @end
    ambient*=environmentGain.x;
    specEnv*=environmentGain.y;
// @if material_layers
    lit+=ambient*a.a*optical.throughput+layerEnvironment(energy.spec)*specEnv*glossyOcclusion(a.a,nv,rough);
// @else
    lit+=ambient*a.a+energy.spec*specEnv*glossyOcclusion(a.a,nv,rough);
// @end
// @if rect_lights
    // Derivatives must be taken before entering the per-tile light list.
    vec3 receiver=unit(cross(dFdx(p),dFdy(p)));
    PanelLobe panel=panelLobe(n,view,nv,rough);
// @end
    ivec2 tile=clamp(ivec2(uv*vec2(16,8)),ivec2(0),ivec2(15,7));
    int cell=tile.x+16*tile.y+(mirror ? 128 : 0);
    uint bits=uTileLights[cell/4][cell%4];
    while(bits!=0u) {
        // A single-bit uint converts exactly to a power of two. Its float
        // exponent gives the bit index even on GLSL ES 3.00 without findLSB.
        uint one=bits&(~bits+1u);
        int i=int(floatBitsToUint(float(one))>>23u)-127;
        bits=bits&(bits-1u);
        vec3 l=lights[i].posRadius.xyz-p;
        float range=lights[i].posRadius.w;
        float d2=dot(l,l);
        if(d2>=range*range)continue;
        float cutoff=sq(sat(1.-sq(d2/(range*range))));
        vec3 localDiffuse=diffuse;
// @if surfaces
#ifdef SC_SURFACES
        // Only fixtures represented in the local atlas lose live diffuse.
        if(baked.a>.5 && lights[i].power.w<.5)localDiffuse=vec3(0.);
#endif
// @end
// @if rect_lights
        if(lights[i].cone.w<0.) {
// @if material_layers
            lit+=panelLight(lights[i],l,receiver,panel,localDiffuse*optical.throughput,
                layerEnvironment(energy.spec),cutoff);
// @else
            lit+=panelLight(lights[i],l,receiver,panel,localDiffuse,energy.spec,cutoff);
// @end
            continue;
        }
// @end
        float falloff=cutoff/(0.18+d2);
// @if spotlights
        falloff*=coneGain(i,-l);
// @end
        vec3 direction=unit(l);
        float visibility=1.;
// @if local_shadows
        if(falloff>0. && lights[i].rectU.w>.5)visibility=localVisibility(lights[i],l,receiver);
// @end
// @if contact_shadows
        visibility=min(visibility,contactRay(supportProfile,direction));
// @end
        lit+=direct(n,view,direction,localDiffuse,f0,energy,a2,nv,foliage)*lights[i].power.rgb*(falloff*visibility);
    }
    float glow=exp2(8.*meta.b)-1.;
    vec3 emission=base;
// @if surfaces
#ifdef SC_SURFACES
    bool spare=baked.a==0.&&any(greaterThan(baked.rgb,vec3(0.)));
// @if canopy
#ifdef SC_LANDSCAPES
    spare=spare&&uCanopy.x==0.;
#endif
// @end
    if(spare)emission=baked.rgb;
    int code=int(meta.a*255.+.5);
    if(code>=195&&code<255){
        int k=code-195;
        vec2 bin=vec2((k%20)/4,k%4);
        vec3 q=k>=40?vec3(bin.yx,3.):(k>=20?vec3(4.,bin):vec3(bin.x,5.,bin.y));
        q/=vec3(4.,5.,3.);
        emission=q*q;
    }
#endif
// @end
    lit+=emission*glow;
    if(mirror)lit=mix(fogColor(-view),lit,transmittance(eye,p));
    fragColor=vec4(min(lit,vec3(120.)),waterSun);
}
