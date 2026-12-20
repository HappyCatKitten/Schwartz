in vec2 uv;
out vec4 fragColor;
uniform sampler2D t8;
uniform sampler2D t9;
// @if bloom
uniform sampler2D t14;
// @if cinematic
uniform sampler2D t15;
// @end
uniform sampler2D t16;
// @end
uniform sampler2D t30;

// @if exposure
uniform sampler2D t47;
uniform sampler2D t48;
float displayEV() {
    float ev=uGrade.x;
    if(uMeter.w>0. && uPass.y>0.) {
        vec4 state=uPass.y==47.?texelFetch(t47,ivec2(0),0):texelFetch(t48,ivec2(0),0);
        ev+=unpackEV(state);
    }
    return ev;
}

// A monotone toe and shoulder in scene-linear light. The slope at
// black controls low-light separation without moving the white point.
float filmDensity(float x,float toe) {
    float y=(x*(x+.029*exp2(toe)))/(x*(x+.316)+.089);
    return pow(y,max(.01,uGrade.y));
}
vec3 filmGrade(vec3 scene) {
    // Change the camera white balance at constant neutral exposure.
    // Positive warmth adds amber, positive tint moves green to magenta.
    vec3 gain=exp2(vec3(.26,-.026,-.36)*uFilm.y+vec3(.16,-.10,.19)*uFilm.z);
    vec3 c=max(scene,vec3(0.))*(gain/luminance(gain));
    // Overlapping tonal bands use stops relative to scene middle gray.
    // Weights sum to one, so equal controls offset the whole range once.
    float stop=log2(max(luminance(c),1.e-7)/.18);
    float low=1.-smoothstep(-3.,.1,stop);
    float high=smoothstep(.15,2.7,stop);
    c*=exp2(low*uShadows.rgb+(1.-low-high)*uMidtones.rgb+high*uHighlights.rgb);
    float l=luminance(c);
    // Keep saturation on a line of constant hue. Pull back all three
    // channels together if a channel would leave the working gamut.
    float lo=min(c.r,min(c.g,c.b));
    float saturation=min(max(0.,uGrade.z),l/max(1.e-7,l-lo));
    c=mix(vec3(l),c,saturation);
    float peak=max(c.r,max(c.g,c.b));
    // A little peak weighting in the toe keeps saturated low-luminance
    // colours (especially deep blue LEDs) above the black point.
    float anchor=mix(l,peak,.25);
    float middle=filmDensity(anchor,uFilm.w);
    float limit=filmDensity(peak,uFilm.w);
    float scale=min(middle/max(1.e-7,anchor),limit/max(1.e-7,peak));
    // Bright coloured sources keep their hue through the shoulder.
    // Only the hottest part approaches a neutral, luminous white.
    float white=sq(l)/(sq(l)+24.);
    vec3 mapped=mix(c*scale,vec3(limit),white);
    float black=.00085*sq(1.+uFilm.w);
    return vec3(black)+mapped*(1.-black);
}
// @end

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
// @if stellar
// @if satellite
// The last point on the visible horizon along the moon-to-star great circle.
// Sample the resolved bloom here so an intervening wing can eclipse the flare.
vec3 eclipseGlint(vec2 st) {
    vec3 a=uSatellite.xyz-uEye.xyz;
    vec3 b=uStar.xyz-uEye.xyz;
    float d=length(a);
    float r=length(b);
    if(uSatellite.w<=0.||d<=uSatellite.w||d>=r||r<=uStar.w)return vec3(0.);
    vec3 moon=a/d;
    vec3 sun=b/r;
    float sine=uSatellite.w/d;
    float cosine=sqrt(max(0.,1.-sine*sine));
    vec3 tangent=unit(sun-moon*dot(sun,moon));
    vec3 ray=moon*cosine+tangent*sine;
    float separation=length(ray-sun)*r/uStar.w;
    float weight=(1.-smoothstep(.50,1.08,separation))*smoothstep(.4,1.36,sine*r/uStar.w);
    vec4 projected=uClip*vec4(ray,0.);
    if(weight<=0.||projected.w<=0.)return vec3(0.);
    vec2 spot=.5+.5*projected.xy/projected.w+uResolve.zw;
    weight*=1.-smoothstep(.45,.5,max(abs(spot.x-.5),abs(spot.y-.5)));
    vec3 energy=textureLod(t16,spot,0.).rgb;
    float power=smoothstep(.014,.56,luminance(energy));
    vec2 aspect=vec2(uResolve.y/uResolve.x,1.);
    vec2 q=(st-spot)*aspect;
    float h=max(.002,1.3*uResolve.y);
    float radius=length(q);
    float blade=exp(-abs(q.y)/h-abs(q.x)*5.7);
    float streak=exp(-abs(q.y)*78.-abs(q.x)*5.1);
    float glow=exp(-radius*9.5)+3.*exp(-radius*42.);
    vec2 ghost=(st-.5+.76*(spot-.5))*aspect;
    float halo=exp(-abs(length(ghost)-.065)*77.);
    vec3 warm=vec3(1.,.452,.155)*(.71*glow+3.7*blade+.56*streak);
    return weight*power*(warm+vec3(.039,.071,.104)*halo);
}
// @end
// Sample resolved highlights, including silhouettes, rather than adding
// a screen-space disc. The bright limb scatters across foreground edges.
// A reflected, slightly defocused copy supplies a faint internal ghost.
vec3 stellarGlare(vec2 st) {
    vec4 clip=uClip*vec4(uStar.xyz,1.);
    if(clip.w<=0.)return vec3(0.);
    vec2 axis=clip.xy*(.5/clip.w);
    vec2 delta=axis+.5-st;
    float gate=1.-smoothstep(.48,.84,max(abs(axis.x),abs(axis.y)));
    if(gate<=0.)return vec3(0.);
    vec3 shaft=vec3(0.);
    float phase=grain(gl_FragCoord.xy);
    for(int i=0;i<16;i++){
        float f=(float(i)+phase)/16.;
        vec2 tap=st+delta*(f*.52);
        vec3 radiance=textureLod(t16,tap,0.).rgb;
        float border=max(abs(tap.x-.5),abs(tap.y-.5));
        shaft+=min(radiance,vec3(6.))*(1.-f)*(1.-smoothstep(.48,.5,border));
    }
    vec2 ghost=.5-(st-.5)*vec2(.73,.85);
    vec2 shift=vec2(.004,.006);
    vec3 flare=textureLod(t16,ghost+shift,0.).rgb+textureLod(t16,ghost-shift,0.).rgb;
    float vignette=1.-smoothstep(.27,.58,length(st-.5));
    return gate*(shaft*vec3(.034,.026,.018)+min(flare,vec3(7.))*vec3(.006,.009,.012)*vignette);
}
// @end
// Estimate a shutter path from the previous camera and rigid poses. The
// previous camera is reset on cuts. Reject mismatched depths at silhouettes.
vec3 shutter(vec4 current, float dist, vec2 px) {
    vec2 spread=vec2(0.);
    if(uLens.z>0.) {
        // Resolved depth and position live on a stable display grid,
        // but the actor labels and inverse clip are still jittered.
        vec2 sceneUV=uv-uResolve.zw;
        vec3 p=uEye.xyz+viewRay(sceneUV)*dist;
        int label=int(texture(t8,sceneUV).a*255.+.5);
        if(label>=3 && label<=194 && (uLake.z<.5||abs(p.y-uLake.x)>.02)){
            int i=3*(label-3);
            vec4 r=vec4(p,1.);
            p=vec3(dot(uMotion[i],r),dot(uMotion[i+1],r),dot(uMotion[i+2],r));
        }
        vec4 old=uPrevious*vec4(p,1.);
        if(old.w>0.)spread=(.5*old.xy/old.w+.5-uv)*.44;
    }
// @if supersample
    bool dense=uSize.x*px.x>1.001;
    // Extend the effective shutter only on the fastest moving surfaces.
    if(dense)spread*=mix(1.5,2.05,smoothstep(1.5,4.,length(spread/px)));
// @end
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
// @if supersample
    if(dense)return mix(current.rgb,sum/amount,smoothstep(.6,1.35,travel+radius));
// @end
    return sum/amount;
}
// The first blur pass creates a continuous horizontal profile. Convolve
// that profile with a second, wider Gaussian. Limit tap spacing in source
// texels so isolated LEDs never resolve into separated copies at high DPI.
vec3 streak(vec2 st) {
    float spacing=min(.0072,4./float(textureSize(t15,0).x));
    vec3 beam=texture(t15,st).rgb;
    float total=1.;
    for(int i=1;i<=11;i++) {
        float x=float(i);
        float w=exp2(-.063*x*x);
        vec2 dx=vec2(x*spacing,0.);
        vec3 left=texture(t15,st-dx).rgb*step(dx.x,st.x);
        vec3 right=texture(t15,st+dx).rgb*step(dx.x,1.-st.x);
        beam+=(left+right)*w;
        total+=2.*w;
    }
// @if stellar
    // Cylindrical glass scatters short wavelengths more strongly.
    // Isolate cold overexposed emitters from the broad solar disk.
    if(uStar.w>0.) {
        vec3 blue=vec3(0.);
        for(int i=1;i<=12;i++) {
            vec2 d=vec2(float(i)*.011,0.);
            vec3 a=textureLod(t16,st-d,0.).rgb*step(d.x,st.x);
            vec3 b=textureLod(t16,st+d,0.).rgb*step(d.x,1.-st.x);
            vec3 hot=max(vec3(0.),a+b-vec3(1.));
            blue+=hot*max(0.,hot.b-hot.r)*(.043-.003*float(i));
        }
        beam+=min(blue,vec3(1.1))*vec3(.39,.75,1.1)*total;
    }
// @end
    return (beam/total)*vec3(.22,.27,.36);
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
// @if stellar
        if(uStar.w>0. && uLens.x>0.)color+=stellarGlare(uv)*uLens.x;
// @if satellite
        if(uStar.w>0. && uLens.x>0.)color+=eclipseGlint(uv)*uLens.x;
// @end
// @end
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
// @if exposure
        vec3 scene=color*exp2(displayEV())*vignette;
        float grade=sat(uFilm.x);
        if(grade<1.) {
// @else
        vec3 scene=color*exp2(uGrade.x)*vignette;
// @end
            color=filmic(scene);
            color=mix(vec3(luminance(color)),color,uGrade.z);
            color=pow(max(color,vec3(0)),vec3(uGrade.y));
// @if cinematic
            // Legacy cinematic colour for projects authored against it.
            float l=smoothstep(.03,.78,luminance(color));
            color*=mix(vec3(.82,.99,1.075),vec3(1.068,1.013,.938),l);
            color+=vec3(.0013,.0018,.0038)*(1.-l);
// @else
            color*=vec3(1.015,1.005,0.987);
// @end
// @if exposure
        }
        if(grade>0.)color=mix(color,filmGrade(scene),grade);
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
