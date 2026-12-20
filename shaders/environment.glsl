// @if skies
uniform sampler2DArray t2;
// @end
// @if shadows
uniform sampler2DShadow t4;
uniform sampler2DShadow t5;
uniform sampler2DShadow t20;
// @end
// Integrated height-correlated Smith GGX, fit to 71 alpha x 78 view samples.
// x = missing single-scatter power at unit Fresnel, y = Schlick residual.
// Both are reflected fractions, so no additional PI appears in environment light.
vec2 ggxDirectional(float a, float cosine) {
    float v = clamp(cosine, 0.023, 1.0);
    float a2 = a*a;
    float x = 1.0 - v*inversesqrt(v*v*(1.0-a2)+a2);
    vec4 angle = vec4(1.0, x, x*x, x*x*x);
    vec4 width = vec4(1.0, a, a2, a2*a);
    float loss = sat(dot(angle, mat4(
        0.0, 1.28053224, 1.1416398, -2.55438127,
        0.0, 13.17884028, -33.90740627, 21.63700224,
        0.60551264, 2.35217955, 38.76609967, -42.98361073,
        12.65680868, 6.05357588, -83.52566563, 65.32257955) * width) /
        dot(angle, mat4(
        1.0, 4.33807751, 21.2905643, -13.35550647,
        6.8620309, 60.86002781, -127.93951769, 45.51630805,
        -2.20399903, -46.04309559, 107.26795037, -54.56277697,
        13.47507343, 19.28921205, -99.0259977, 65.14068405) * width));
    float p = a/(v+a);
    vec4 u = vec4(1.0, p, p*p, p*p*p);
    vec3 w = vec3(1.0, sqrt(v+a), v+a);
    float edge = sq(1.0-v)*(1.0-v)*dot(u, mat3x4(
        1.05821342, -1.99566077, 4.17185899, -2.28019673,
        -1.6123977, 2.69597698, -4.93997288, 2.7723512,
        0.4849881, 0.7025082, -2.00233351, 1.26955341) * w) /
        dot(u, mat3x4(
        1.0, -1.73687779, 4.64827064, -3.39166104,
        -1.12435809, 0.83825896, -0.04177618, 2.25977968,
        0.90491578, 0.17983993, -0.20949967, 4.35467767) * w);
    return vec2(loss, clamp(edge, 0.0, 1.0-loss));
}

// The same two quantities averaged over a cosine-weighted hemisphere.
vec2 ggxMean(float r) {
    vec4 u = vec4(1.0, r, r*r, r*r*r);
    float loss = sq(u.z)*dot(u, vec4(8.66254921, 11.79544453, -25.1956008, 10.18875858)) /
        dot(u, vec4(1.0, 9.15177328, -3.17089772, 2.24295226));
    float edge = dot(u.xyz, vec3(0.04676586, -0.05750306, 0.02081169)) /
        dot(u.xyz, vec3(1.0, -1.67747868, 4.32891176));
    return vec2(loss, edge);
}

vec3 ggxReflectance(vec3 f0, vec3 scatter, vec2 terms) {
    return f0*(1.0-terms.x) + (vec3(1.0)-f0)*terms.y + scatter*terms.x;
}

struct GGXEnergy { vec3 spec; vec3 scatter; vec3 multiple; vec3 invEscape; float alpha; };
GGXEnergy ggxEnergy(vec3 f0, float rough, float nv) {
    float r = max(0.08, rough);
    vec2 d = ggxDirectional(r*r, nv);
    vec2 mean = ggxMean(r);
    // Schlick averaged over the projected hemisphere. Hill's correction
    // starts the returning lobe at the second bounce, avoiding double counting.
    vec3 f = mix(f0, vec3(1.0), 1.0/21.0);
    vec3 scatter = f*f*(1.0-mean.x)/(vec3(1.0)-f*mean.x);
    vec3 spec = ggxReflectance(f0, scatter, d);
    vec3 escape = vec3(1.0)-ggxReflectance(f0, scatter, mean);
    return GGXEnergy(spec, scatter, scatter*(d.x/mean.x), vec3(1.0)/max(escape, vec3(1.e-6)), r*r);
}

// Return both diffuse transmission factors and the broad Kulla-Conty
// lobe. Light and view use the same directional response.
vec3 ggxBroad(vec3 f0, GGXEnergy e, vec3 diffuse, float nl) {
    vec2 d = ggxDirectional(e.alpha, nl);
    vec3 transmit = vec3(1.0)-ggxReflectance(f0, e.scatter, d);
    return (diffuse*transmit*e.invEscape + e.multiple*d.x)/PI;
}

float glossyOcclusion(float ao,float nv,float rough) {
    return sat(pow(nv+ao,exp2(-16.*rough-.5))-1.+ao);
}
vec3 solar() {return uSunColor.rgb*uSun.w;}
// @if stellar
// Ray interval of the glowing disk. Work in a star-centred frame to
// preserve precision at grazing angles. A miss returns a negative entry.
vec2 starInterval(vec3 eye,vec3 ray) {
    vec3 delta=uStar.xyz-eye;
    float along=dot(delta,ray);
    vec3 q=delta-ray*along;
    float d=sq(uStar.w)-dot(q,q);
    float root=sqrt(max(d,0.));
    return d<0.?vec2(-1.):vec2(along-root,along+root);
}
// @if satellite
// Work in satellite radii. Return the axial distance, impact parameter
// and entry in world units. The atmosphere extends past the solid disk.
vec3 moonHit(vec3 eye,vec3 ray){
    vec3 d=(uSatellite.xyz-eye)/max(.01,uSatellite.w);
    float z=dot(d,ray);
    float b=length(z*ray-d);
    float entry=(z-sqrt(max(0.,1.-b*b)))*uSatellite.w;
    return vec3(z,b,b<=1.?entry:-1.);
}
// @end
vec3 stellarFill(vec3 n) {
    vec3 fill=mix(vec3(.035,.030,.029),vec3(.095,.163,.26),.5+.5*n.y);
    return fill+vec3(.16,.34,.57)*sq(sat(dot(n,vec3(-.801,.281,.526))));
}
// Broaden reflected service strips with the specular cone. Merge the
// gaps first, then spread the remaining energy over the wider lobe.
float bankReflection(float side,float along,float width,float blur) {
    float cone=width+blur;
    float gap=1.-smoothstep(.025,.18,blur);
    float lamp=.76+gap*.24*cos(43.*along);
    float beam=1./(1.+sq(side/cone));
    return lamp*beam*(width/cone);
}
vec3 stellarSpecular(vec3 p,vec3 r,float rough,float sunlit) {
    vec3 d=uStar.xyz-p;
    float radius=clamp(uStar.w*inversesqrt(max(dot(d,d),1.e-6)),.0001,1.);
    float sep=length(r-unit(d));
    float spread=.004+1.6*rough*rough;
    float disk=1.-smoothstep(radius-spread,radius+spread,sep);
    float center=sat(1.-sq(sep/(radius+spread)));
    float power=(13.+16.*center)*disk*sq(radius/(radius+spread*.55));
    float limb=1.72*exp(-abs(sep-radius)/(spread+.082))*(radius/(radius+spread));
    vec3 reflection=(vec3(1.,.63,.32)*power+vec3(1.,.26,.056)*limb)*uPlasma.x*sunlit;
    float blur=.022+.66*rough*rough;
    float band=dot(r,vec3(.345,.901,-.264))+.22;
    float dock=dot(r,vec3(-.712,.321,.624))-.46;
    float bank=bankReflection(band,r.x,.041,blur)*(.49+.46*r.z);
    float rail=bankReflection(dock,r.y,.029,blur)*(.65-.58*r.x);
    float light=sq(sat(dot(r,vec3(-.62,.52,.587))));
    return reflection+(stellarFill(r)*(.46+.46*rough)+vec3(1.15,2.85,4.81)*bank+
        vec3(3.47,1.39,.45)*rail+vec3(.56,1.37,2.05)*sq(sq(light)))*skyLight();
}
// @end
// @if landscapes
#ifdef SC_LANDSCAPES
uniform sampler2DArray t41;
vec3 panorama(vec3 ray,float lod) {
    vec3 d=skySpace(ray);
    float elev=asin(clamp(d.y,-1.,1.));
    float horizon=asin(clamp(uLand[1].y,.01,1.));
    float toSun=asin(clamp(uSun.y,.01,1.));
    // Keep both the horizon and the disk aligned when the stage places
    // its directional light at a different elevation to the scan.
    if(elev>0.){
        float bend=elev<toSun?elev*horizon/toSun:
            horizon+(elev-toSun)*(PI*.5-horizon)/max(.001,PI*.5-toSun);
        // Keep distant ridges outside the sun's azimuth at their measured
        // height. Warping the full horizon stretches them into spires.
        vec2 a=ray.xz,b=uSun.xz;
        float alignment=dot(a,b)/max(.00001,length(a)*length(b));
        elev=mix(elev,bend,smoothstep(.15,.91,alignment));
    }
    vec2 at=vec2(atan(d.z,d.x)/TAU+.5,clamp(.5-elev/PI,.001,.999));
    vec3 hdr=(exp2(10.*textureLod(t41,vec3(at,0.),max(lod,0.)).rgb)-1.)*.125;
    float mu=sat(dot(ray,uSun.xyz));
    float r=.000016+lod*lod*.00058;
    vec3 disk=solar()*smoothstep(1.-r,1.-.55*r,mu)*(8./(1.+lod*lod*4.));
    vec3 tint=mix(vec3(luminance(hdr)),hdr,uLand[0].w);
    return max(vec3(0.),tint*uLand[0].z+disk);
}
#endif
// @end
vec3 skyColor(vec3 ray,float lod) {
// @if landscapes
#ifdef SC_LANDSCAPES
// @if storm_sky
    if(uLand[1].x>0.)return weatherSky(panorama(ray,lod),ray,lod);
// @else
    if(uLand[1].x>0.)return panorama(ray,lod);
// @end
#endif
// @end
// @if worlds
    if(uFocus.w>0.5) return polarSky(ray,lod)*uSky.w;
// @end
// @if skies
    float altitude=asin(clamp(ray.y,-1.,1.));
    float azimuth=atan(ray.x,-ray.z)-atan(uSun.x,-uSun.z);
    float h=max(0.001,altitude);
    float original=mix(0.0813,0.661,uSky.x);
    float elevation=asin(clamp(uSun.y,0.0,1.));
    // Remap the photographed sun elevation without stretching the last
    // texel row over the lower sky at high elevations.
    float dy=h<elevation ? h*original/max(0.001,elevation)
        : h+(original-elevation)*exp(-1.35*(h-elevation));
    float y=clamp(1.-dy*0.63661977,0.002,0.998);
    float x=fract(azimuth/TAU+mix(0.61182,0.59961,uSky.x));
    vec3 encoded=textureLod(t2,vec3(x,y,uSky.x),max(0.,lod)).rgb;
    vec3 photo=(exp2(7.*encoded)-1.)*0.125;
// @end
    float mu=sat(dot(ray,uSun.xyz));
    float horizon=exp(-max(0.,ray.y)*3.9);
    vec3 atmosphere=mix(vec3(0.165,0.365,0.68),vec3(0.84,0.88,0.89),horizon);
    float glow=0.11*pow(mu,4.)+0.38*pow(mu,21.)+1.6*pow(mu,256.);
// @if skies
    vec3 sky=mix(atmosphere,photo,uSky.y)+uSunColor.rgb*glow;
// @else
    vec3 sky=atmosphere+uSunColor.rgb*glow;
// @end
    float twilight=smoothstep(-0.175,0.13,uSun.y);
    sky*=mix(vec3(0.02,0.037,0.082),vec3(1.),twilight);
    float diskWidth=0.000035+lod*lod*0.00055;
    float disk=smoothstep(1.-diskWidth,1.-0.6*diskWidth,mu);
    sky+=solar()*disk*(6./(1.+lod*lod*3.));
// @if weather
    return weatherSky(max(vec3(0.),sky*uSky.w),ray,lod);
// @else
    return max(vec3(0.),sky*uSky.w);
// @end
}
// @if shadows
float compareShadow(sampler2DShadow map,vec3 p,float radius,vec2 gradient) {
    vec2 a=radius*vec2(-0.86,0.37),b=radius*vec2(0.37,0.86);
    vec3 da=vec3(a,dot(a,gradient)),db=vec3(b,dot(b,gradient));
    return 0.25*(texture(map,p+da)+texture(map,p+db)+texture(map,p-da)+texture(map,p-db));
}
float borderFade(vec3 uv) {
    vec3 d=abs(uv*2.-1.);
    return smoothstep(0.865,0.997,max(max(d.x,d.y),d.z));
}
float shadow(vec3 p,vec3 n) {
    float slope=1.-sat(dot(n,uSun.xyz));
    float texel=1./uDebug.w;
    float offset=0.004+(0.36+slope)*texel*78.;
// @if receiver_plane
    // Per-tap receiver depth in light space. See sun_camera in render.rs.
    vec2 plane=(uShadow0*vec4(n,0.)).xy*38./max(0.13,dot(n,uSun.xyz));
    vec2 innerGradient=plane*(38./160.),outerGradient=plane*(154./360.);
// @else
    vec2 innerGradient=vec2(0.),outerGradient=vec2(0.);
// @end
    vec3 nearPos=(uShadow0*vec4(p+n*offset,1.)).xyz*0.5+0.5;
    nearPos.z-=(0.007+0.014*slope+texel*5.)/320.;
    float fade=borderFade(nearPos);
    float vis=1.;
    if(fade<1.) {
        vis=compareShadow(t4,nearPos,1.03*texel,innerGradient);
// @if shadow_pages
        vis=pageShadow(p,n,vis);
// @end
        if(uLens.w>0.5) {
            vec3 moving=(uShadow0*vec4(p+n*offset*1.85,1.)).xyz*0.5+0.5;
            moving.z-=(0.018+0.029*slope+texel*10.)/320.;
            vis=min(vis,compareShadow(t20,moving,1.65*texel,innerGradient));
        }
    }
    if(fade>0.) {
        vec3 farPos=(uShadow1*vec4(p+n*(offset*3.6),1.)).xyz*0.5+0.5;
        farPos.z-=(0.032+0.08*slope+texel*18.)/720.;
        float edge=borderFade(farPos);
        float other=1.;
        if(edge<1.) other=mix(compareShadow(t5,farPos,texel*0.94,outerGradient),1.,edge);
// @if stable_sun
        if(uPageTable[63].w==1u)other=pageShadow(p,n,other);
// @end
        vis=mix(vis,other,fade);
    }
    return vis;
}
float sunVisibility(vec3 p) {
    vec3 a=(uShadow0*vec4(p,1.)).xyz*0.5+0.5;
    if(borderFade(a)<0.05) {
        float s=texture(t4,a);
        return (uLens.w>0.5)?min(s,texture(t20,a)):s;
    }
    vec3 b=(uShadow1*vec4(p,1.)).xyz*0.5+0.5;
    if(borderFade(b)<1.) return texture(t5,b);
    return 1.;
}
// @else
float shadow(vec3 p,vec3 n) {return 1.;}
float sunVisibility(vec3 p) {return 1.;}
// @end
// The lighting pass writes sun visibility at the water intersection to
// its spare alpha channel. Composition can release the shadow samplers.
// @if ocean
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
// @end
// @if water
float waterDistance(vec3 ray,float dist) {
// @if swell
    if(uSwell.z!=0u)return swellHit(ray,dist);
// @end
    if(uLake.z<.5 || ray.y>=-.00001 || uEye.y<=uLake.x)return dist;
    float hit=(uLake.x-uEye.y)/ray.y;
// @if ocean
    if(uLake.z>2.5 && hit<dist+2.)hit=seaHit(ray,hit);
// @end
    return min(dist,hit);
}
// @end
// @if aerial
// Integrate an exponential layer along the view ray. A short series at
// grazing angles avoids subtracting two almost identical densities.
float airColumn(float altitude,float rise,float height) {
    float x=rise/height;
    float a=exp(-altitude/height);
    if(abs(x)<.03)return a*(1.-.5*x+x*x/6.);
    return (a-exp(-(altitude+rise)/height))/x;
}
float aerialPath(float distanceToSurface,bool sky) {
    // The panorama already contains distant atmosphere. Include only
    // the local column between the camera and its horizon.
    return sky?clamp(7.*uAerial.w,100.,1400.):min(2400.,distanceToSurface);
}
float airHeight(float y) {
    return max(0.,y-(uLake.z>.5?uLake.x:0.));
}
// @end
float transmittance(vec3 from,vec3 to) {
    float distance=length(to-from);
    distance*=mix(0.29,1.0,smoothstep(0.,104.,distance));
    float floorHeight=uLake.z>0.5?uLake.x:0.;
    float scale=1./max(2.,uAir.y);
    float h0=max(-2.,from.y-floorHeight)*scale;
    float h1=max(-2.,to.y-floorHeight)*scale;
    float d=h1-h0;
    float column=abs(d)<0.01 ? exp(-h0) : (exp(-h0)-exp(-h1))/d;
    float density=uAir.x*(0.78*column+0.22);
    return exp(-distance*density);
}
vec3 fogColor(vec3 ray) {
// @if storm_sky
    if(uWeather.z>.001)return stormFog(ray);
// @end
// @if landscapes
#ifdef SC_LANDSCAPES
    if(uLand[1].x>0.){
        vec3 h=unit(vec3(ray.x,.047,ray.z));
// @if ocean
        if(uLake.z>2.5){
            float alignment=sat(dot(h,uSun.xyz));
            vec3 sky=mix(vec3(.48,.68,.94),vec3(1.48,1.31,1.14),alignment*alignment);
            return mix(sky,min(panorama(h,5.),vec3(2.4)),.43)*uAir.z;
        }
// @end
        return min(panorama(h,7.),vec3(3.2))*uAir.z;
    }
#endif
// @end
// @if worlds
    if(uFocus.w>0.5) return polarHaze(ray)*uAir.z*uSky.w;
// @end
    float mu=sat(dot(ray,uSun.xyz));
    vec3 haze=mix(vec3(0.455,0.616,0.784),vec3(0.91,0.884,0.84),mu*mu);
    haze+=uSunColor.rgb*0.41*pow(mu,13.);
    float daylight=smoothstep(-0.18,0.17,uSun.y);
    return haze*uAir.z*uSky.w*mix(vec3(0.019,0.042,0.087),vec3(1.),daylight);
}
