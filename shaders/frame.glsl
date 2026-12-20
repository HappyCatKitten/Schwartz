// Shared by the desktop and ES 3.0 shader variants. Keep this in sync with gpu::Frame.
struct PointLight {
    vec4 posRadius;
    vec4 power;
// @if spotlights
    vec4 cone;
// @end
// @if rect_lights
    vec4 rectU,rectV;
// @end
};
layout(std140) uniform Globals {
    mat4 uClip, uWorld, uPrevious, uShadow0, uShadow1;
    vec4 uEye, uSun, uSunColor;
    vec4 uSky, uAir, uLake;
    vec4 uWater, uGrade, uLens;
    vec4 uEffects, uSize, uOptions;
    vec4 uDebug, uFocus, uCursor;
    PointLight lights[32];
    vec4 uSplashes[8];
    uvec4 uTileLights[64];
// @if taa
    vec4 uResolve;
// @end
// @if upscale
    vec4 uMotion[576];
// @end
// @if radiance
    vec4 uRadiance;
// @end
// @if shadow_pages
    mat4 uPageClip;
    vec4 uPageParams;
    uvec4 uPageTable[64];
// @end
// @if texture_stream
    vec4 uTiled;
// @end
// @if weather
    vec4 uWeather, uWeatherWind, uWeatherFlow, uWeatherMotion;
    uvec4 uMistLights[32];
// @end
// @if probes
    vec4 uProbe, uProbeFaces[6];
// @end
// @if contact_shadows
    vec4 uContacts[25];
// @end
// @if surfaces
    vec4 uSkyTint;
// @end
// @if reflection_maps
    vec4 uCaptureInfo, uCaptureBox[8], uCaptureExtent[8];
// @end
// @if exposure
    vec4 uMeter, uAdapt, uFilm, uShadows, uMidtones, uHighlights;
// @end
// @if surface_cache
    vec4 uCardOrigin, uCardShape, uCardFlags, uCardLo, uCardHi;
// @end
// @if radiosity
    vec4 uCardBounce;
// @end
// @if adaptive_probes
    vec4 uAdaptive;
// @end
// @if horizon_ao
    vec4 uHorizon;
// @end
// @if swell
    uvec4 uSwell;
// @end
// @if buoyancy
    uvec4 uWake, uTrail;
// @end
// @if stellar
    vec4 uStar, uPlasma;
    vec4 uStellarCycle;
// @if satellite
    vec4 uSatellite;
// @end
// @end
// @if canopy
    vec4 uCanopy;
// @end
// @if aerial
    vec4 uAerial, uAerialWind;
// @end
};
uniform vec4 uPass;
// @if exposure
// Store EV in two normalized channels, also valid on RGBA8-only devices.
// Rounding the high byte back to an integer prevents drift in a 16F target.
vec2 packEV(float ev) {
    float x=clamp(.5+ev*(1./16.),0.,1.)*255.;
    return vec2(floor(x)/255.,fract(x));
}
float unpackEV(vec4 value) {
    return (floor(value.r*255.+.5)+value.g)*(16./255.)-8.;
}
// @end
// @if landscapes
#ifdef SC_LANDSCAPES
// Panorama orientation, exposure and saturation. Two ground scale
// records, followed by the nine cosine-convolved RGB sky coefficients.
uniform vec4 uLand[12];
vec3 skySpace(vec3 n){
    vec2 h=uLand[0].xy;
    return vec3(h.x*n.x-h.y*n.z,n.y,h.y*n.x+h.x*n.z);
}
vec3 skyIrradiance(vec3 n){
    vec3 d=skySpace(n);
    vec3 c=uLand[3].rgb+uLand[4].rgb*d.x+uLand[5].rgb*d.y+uLand[6].rgb*d.z+
        uLand[7].rgb*(d.x*d.y)+uLand[8].rgb*(d.y*d.z)+uLand[9].rgb*(3.*d.y*d.y-1.)+
        uLand[10].rgb*(d.z*d.x)+uLand[11].rgb*(d.x*d.x-d.z*d.z);
    return max(vec3(.016),c*uLand[0].z);
}
#endif
// @end
const float PI = 3.14159265359;
const float TAU = 6.28318530718;
float sat(float v) { return clamp(v,0.0,1.0); }
float sq(float v) { return v*v; }
float pow5(float x) { float x2=x*x; return x2*x2*x; }
vec3 skyLight() {
// @if surfaces
    return mix(vec3(1.),uSkyTint.rgb,uSkyTint.a)*uSunColor.w;
// @else
    return vec3(uSunColor.w);
// @end
}
// @if surfaces
#ifdef SC_SURFACES
float specularVisibility(vec4 baked) {
    if(baked.a>.5)return (baked.a-.5)*2.;
    return clamp(.035+.26*baked.a+1.15*baked.r,.045,1.);
}
#endif
// @end
float luminance(vec3 c) { return dot(c,vec3(0.2126,0.7152,0.0722)); }
vec3 unit(vec3 v) { return v*inversesqrt(max(dot(v,v),1.e-14)); }
// @if spotlights
float coneGain(int i,vec3 fromSource) {
    vec4 cone=lights[i].cone;
    if(cone.w==0.)return 1.;
    float cosine=dot(cone.xyz,unit(fromSource));
// @if rect_lights
    // Mist uses the panel's far-field cosine, with no emission behind it.
    if(cone.w<0.)return sat(cosine);
// @end
    return smoothstep(cone.w,mix(cone.w,1.,.72),cosine);
}
// @end
float hash(vec2 p) {
    vec3 p3=fract(p.xyx*vec3(0.1031,0.1030,0.0973));
    p3+=dot(p3,p3.yzx+33.33);
    return fract((p3.x+p3.y)*p3.z);
}
float noise(vec2 p) {
    vec2 i=floor(p),f=fract(p);
    vec2 t=f*f*(3.0-2.0*f);
    return mix(mix(hash(i),hash(i+vec2(1,0)),t.x),
               mix(hash(i+vec2(0,1)),hash(i+vec2(1)),t.x),t.y);
}
vec2 octWrap(vec2 v) {return (1.-abs(v.yx))*mix(vec2(-1),vec2(1),greaterThanEqual(v,vec2(0)));}
vec2 packNormal(vec3 n) {
    n/=max(abs(n.x)+abs(n.y)+abs(n.z),1e-6);
    return (n.z<0. ? octWrap(n.xy) : n.xy)*0.5+0.5;
}
vec3 unpackNormal(vec2 enc) {
    vec2 a=enc*2.0-1.0;
    vec3 n=vec3(a,1.-abs(a.x)-abs(a.y));
    if(n.z<0.) n.xy=octWrap(n.xy);
    return unit(n);
}
vec3 reconstruct(vec2 uv,float depth) {
    vec4 p=uWorld*vec4(vec3(uv,depth)*2.-1.,1.);
    return p.xyz/p.w;
}
vec3 viewRay(vec2 uv) {return unit(reconstruct(uv,0.98)-uEye.xyz);}
float objectId(vec2 rg) { return dot(floor(rg*255.+0.5),vec2(1.,256.)); }
vec3 toLinear(vec3 rgb) { return max(vec3(0),rgb*(rgb*(rgb*0.305306011+0.682171111)+0.012522878)); }
float grain(vec2 pos) { return fract(52.982*fract(dot(pos,vec2(0.06711056,0.00583715)))); }
// @if local_shadows
#define SC_LOCAL_SHADOWS
// Match src/render/rect/local.rs. A spot uses the actor basis. Point
// pages use right-handed cube faces with a small filtering guard.
struct LocalBasis { vec3 right, up, forward; float slope; };
LocalBasis localBasis(PointLight lamp,int face) {
    float c=lamp.cone.w;
    if(c<0.)return LocalBasis(unit(lamp.rectU.xyz),unit(lamp.rectV.xyz),lamp.cone.xyz,4.);
    if(c>0.)return LocalBasis(lamp.rectU.xyz,lamp.rectV.xyz,lamp.cone.xyz,
        1.03125*sqrt(max(0.,1.-c*c))/c);
    const vec3 x=vec3(1,0,0),y=vec3(0,1,0),z=vec3(0,0,1);
    float s=(face&1)==0?1.:-1.;
    if(face<2)return LocalBasis(s*z,y,s*x,1.03125);
    if(face<4)return LocalBasis(x,s*z,s*y,1.03125);
    return LocalBasis(-s*x,y,s*z,1.03125);
}
// @end
