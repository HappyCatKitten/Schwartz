// @if skies
uniform sampler2DArray t2;
// @end
// @if shadows
uniform sampler2DShadow t4;
uniform sampler2DShadow t5;
uniform sampler2DShadow t20;
// @end
vec3 solar() {return uSunColor.rgb*uSun.w;}
vec3 skyColor(vec3 ray,float lod) {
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
float compareShadow(sampler2DShadow map,vec3 p,float radius) {
    float a=texture(map,p+vec3(-0.86,0.37,0.)*radius);
    a+=texture(map,p+vec3(0.37,0.86,0.)*radius);
    a+=texture(map,p+vec3(0.86,-0.37,0.)*radius);
    a+=texture(map,p+vec3(-0.37,-0.86,0.)*radius);
    return 0.25*a;
}
float borderFade(vec3 uv) {
    vec3 d=abs(uv*2.-1.);
    return smoothstep(0.865,0.997,max(max(d.x,d.y),d.z));
}
float shadow(vec3 p,vec3 n) {
    float slope=1.-sat(dot(n,uSun.xyz));
    float texel=1./uDebug.w;
    float offset=0.004+(0.36+slope)*texel*78.;
    vec3 nearPos=(uShadow0*vec4(p+n*offset,1.)).xyz*0.5+0.5;
    nearPos.z-=(0.007+0.014*slope+texel*5.)/320.;
    float fade=borderFade(nearPos);
    float vis=1.;
    if(fade<1.) {
        vis=compareShadow(t4,nearPos,1.03*texel);
// @if shadow_pages
        vis=pageShadow(p,n,vis);
// @end
        if(uLens.w>0.5) {
            vec3 moving=(uShadow0*vec4(p+n*offset*1.85,1.)).xyz*0.5+0.5;
            moving.z-=(0.018+0.029*slope+texel*10.)/320.;
            vis=min(vis,compareShadow(t20,moving,1.65*texel));
        }
    }
    if(fade>0.) {
        vec3 farPos=(uShadow1*vec4(p+n*(offset*3.6),1.)).xyz*0.5+0.5;
        farPos.z-=(0.032+0.08*slope+texel*18.)/720.;
        float edge=borderFade(farPos);
        float other=1.;
        if(edge<1.) other=mix(compareShadow(t5,farPos,texel*0.94),1.,edge);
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
// @if worlds
    if(uFocus.w>0.5) return polarHaze(ray)*uAir.z*uSky.w;
// @end
    float mu=sat(dot(ray,uSun.xyz));
    vec3 haze=mix(vec3(0.455,0.616,0.784),vec3(0.91,0.884,0.84),mu*mu);
    haze+=uSunColor.rgb*0.41*pow(mu,13.);
    float daylight=smoothstep(-0.18,0.17,uSun.y);
    return haze*uAir.z*uSky.w*mix(vec3(0.019,0.042,0.087),vec3(1.),daylight);
}
