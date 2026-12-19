in vec2 uv;
out vec4 fragColor;
uniform sampler2D t8;
uniform sampler2D t9;
// @if bloom
uniform sampler2D t14;
// @if surfaces
#ifdef SC_SURFACES
uniform sampler2D t15;
#endif
// @end
uniform sampler2D t16;
// @end
uniform sampler2D t30;

vec3 filmic(vec3 x) {
    // Smooth highlight rolloff. Blend a luminance curve into the per-channel
    // curve to retain warm colors near white.
    x=max(x,vec3(0.))*0.79;
    vec3 f=(x*(2.51*x+0.03))/(x*(2.43*x+0.59)+0.14);
    float l=max(0.0001,luminance(x));
    float lfilm=(l*(2.51*l+0.03))/(l*(2.43*l+0.59)+0.14);
    return mix(f,x*(lfilm/l),0.19/(1.+0.18*l));
}
float selected(vec2 coord) {
    return abs(objectId(texture(t8,coord).rg)-uDebug.y)<0.5 ? 1.:0.;
}
float gridLine(vec2 p,float stepSize) {
    vec2 cell=p/stepSize;
    vec2 line=abs(fract(cell-0.5)-0.5)/max(fwidth(cell),vec2(1.e-6));
    return 1.-min(1.,min(line.x,line.y));
}
// @if cinematic
// Estimate a shutter path from the previous camera and rigid poses. The
// previous camera is reset on cuts. Reject mismatched depths at silhouettes.
vec3 shutter(vec4 current, float dist, vec2 px) {
    vec2 spread=vec2(0.);
    if(uLens.z>0.) {
        vec3 p=uEye.xyz+viewRay(uv)*dist;
        int label=int(texture(t8,uv).a*255.+.5);
        if(label>=3 && label<=194 && (uLake.z<.5||abs(p.y-uLake.x)>.02)){
            int i=3*(label-3);
            vec4 r=vec4(p,1.);
            p=vec3(dot(uMotion[i],r),dot(uMotion[i+1],r),dot(uMotion[i+2],r));
        }
        vec4 old=uPrevious*vec4(p,1.);
        if(old.w>0.)spread=(.5*old.xy/old.w+.5-uv-uResolve.zw)*.44;
    }
    float travel=length(spread/px);
    spread*=min(1.,.026/max(1.e-6,length(spread)));
    float radius=clamp(uFocus.y*abs(1.-uFocus.x/max(.35,dist)),0.,16.);
    if(travel+radius<.6)return current.rgb;
    vec3 sum=current.rgb;
    float amount=1.;
    float rnd=grain(gl_FragCoord.xy);
    vec2 phase=vec2(cos(rnd*TAU),sin(rnd*TAU));
    for(int i=0;i<20;i++) {
        float t=(float(i)+rnd)*.05;
        // Decouple aperture radius from shutter time.
        float r=sqrt(fract(t*7.+.23));
        vec2 shift=phase*r*radius*px*vec2(.84,1.08)+spread*(t-.5);
        vec4 value=texture(t30,uv+shift);
        float w=1.-smoothstep(.005,.04,abs(value.a-current.a));
        w=mix(.022,1.,w);
        sum+=w*value.rgb;
        amount+=w;
        phase=mat2(-.73737,.67549,-.67549,-.73737)*phase;
    }
    return sum/amount;
}
// Horizontal glare travels further than the small, soft two-axis halo.
vec3 streak(vec2 st) {
    vec3 beam=vec3(0.);
    for(int i=0;i<11;i++) {
        float x=(.5+float(i))/11.;
// @if surfaces
#ifdef SC_SURFACES
        // Use the horizontally prefiltered bloom buffer. Otherwise a
        // subpixel lamp leaves eleven separate copies of itself.
        vec2 dx=vec2(.0013+.082*x*x,0.);
        vec3 light=.62*(texture(t15,st-dx).rgb+texture(t15,st+dx).rgb);
#else
// @end
        vec2 dx=vec2(.0013+.108*x*x,0.);
        vec3 light=texture(t14,st-dx).rgb+texture(t14,st+dx).rgb;
// @if surfaces
#endif
// @end
        beam+=min(light,vec3(8.))*(1.-x*x);
    }
    return beam*vec3(.034,.051,.081);
}
// @else
vec3 focusBlur(vec4 c,float dist) {
    float radius=min(13.,uFocus.y*abs(1.-uFocus.x/max(0.35,dist)));
    if(radius<0.65)return c.rgb;
    vec3 sum=c.rgb;
    float amount=1.;
    vec2 dir=vec2(1,0);
    for(int i=0;i<14;i++){
        vec2 ofs=dir*radius*sqrt((float(i)+1.)/14.)*uSize.zw;
        vec4 tap=texture(t30,uv+ofs);
        float w=0.05+0.95*smoothstep(-0.02,0.0,tap.a-c.a);
        sum+=tap.rgb*w;amount+=w;
        dir=mat2(-0.73737,0.67549,-0.67549,-0.73737)*dir;
    }
    return sum/amount;
}
// @end
void main() {
    vec4 src=texture(t30,uv);
    vec3 color=src.rgb;
    vec2 px=uSize.zw;
// @if upscale
    px=uResolve.xy;
// @end
    float dist=exp2(src.a*13.)-1.;
    if(uDebug.x<0.5) {
// @if cinematic
        color=shutter(src,dist,px);
        if(uLens.x>0.)color+=streak(uv)*uLens.x;
// @else
        if(uFocus.y>0.01) color=focusBlur(src,dist);
        if(uLens.y>0. && uFocus.y<0.01) {
            vec3 blur=0.25*(texture(t30,uv+vec2(px.x,0)).rgb+texture(t30,uv-vec2(px.x,0)).rgb+
                            texture(t30,uv+vec2(0,px.y)).rgb+texture(t30,uv-vec2(0,px.y)).rgb);
            vec3 diff=clamp(color-blur,-0.37*color,0.48*color);
            color=max(vec3(0.),color+diff*uLens.y);
        }
// @end
// @if bloom
        if(uLens.x>0.) color+=(0.86*texture(t16,uv).rgb+0.14*texture(t14,uv).rgb)*uLens.x;
// @end
        vec2 center=uv-0.5;
        float vignette=1.-uGrade.w*smoothstep(0.042,0.48,dot(center,center));
        color=filmic(color*exp2(uGrade.x)*vignette);
        color=mix(vec3(luminance(color)),color,uGrade.z);
        color=pow(max(color,vec3(0)),vec3(uGrade.y));
// @if cinematic
        // Cold film shadows, warm shoulder and a soft black point.
        float l=smoothstep(.03,.78,luminance(color));
        color*=mix(vec3(.82,.99,1.075),vec3(1.068,1.013,.938),l);
        color+=vec3(.0013,.0018,.0038)*(1.-l);
// @else
        color*=vec3(1.015,1.005,0.987);
// @end
    }
    color=pow(clamp(color,0.,1.),vec3(1./2.2));
    if(uDebug.z>0. || uCursor.w>0.) {
        float depth=texture(t9,uv).r;
        vec3 p=reconstruct(uv,depth);
        if(uDebug.z>0.) {
            float line=0.37*gridLine(p.xz,1.)+0.42*gridLine(p.xz,5.);
            float fade=(1.-smoothstep(20.,100.,dist))*step(0.5,depth);
            if(objectId(texture(t8,uv).rg)<0.5)color=mix(color,vec3(0.71,0.78,0.86),line*fade);
        }
        if(uCursor.w>0.) {
            float d=distance(p.xz,uCursor.xz);
            float edge=1.-smoothstep(0.012,0.035+0.0015*dist,abs(d-uCursor.w));
            color=mix(color,vec3(1.,0.63,0.18),edge*0.91+0.094*step(d,uCursor.w));
        }
    }
    if(uDebug.y>0.5) {
        vec2 d=1.48*px;
        float here=selected(uv);
        float around=selected(uv+vec2(d.x,0))+selected(uv-vec2(d.x,0))+
                     selected(uv+vec2(0,d.y))+selected(uv-vec2(0,d.y));
        if(abs(around-4.*here)>0.1) color=mix(color,vec3(1.,0.637,0.187),0.92);
    }
    color+=(grain(gl_FragCoord.xy)-0.5)/255.;
    fragColor=vec4(color,1.);
}
