layout(location=0) in vec3 position;
layout(location=1) in vec3 normal;
layout(location=2) in vec2 texcoord;
layout(location=3) in vec4 tintStyle;
layout(location=4) in vec4 row0;
layout(location=5) in vec4 row1;
layout(location=6) in vec4 row2;
layout(location=7) in vec4 tintId;
layout(location=8) in vec4 params;
out vec3 worldPos;
// @if surfaces
#ifdef SC_SURFACES
out vec4 tangentSign;
#endif
// @end
// @if coatings
out vec3 coatPos;
out vec3 coatNormal;
// @end
out vec3 geometricNormal;
out vec2 st;
out vec3 vertexColor;
flat out float style;
flat out vec4 surface;
flat out vec4 colorId;
void main() {
#ifdef LAND_ONLY
    worldPos=position;
    geometricNormal=normal;
    vertexColor=tintStyle.rgb;
    st=texcoord;
    style=-1.;
    colorId=vec4(0.);
    surface=vec4(0.);
    gl_Position=uClip*vec4(position,1.);
#else
    vec4 p=vec4(position,1.);
// @if coatings
    coatPos=position;
    coatNormal=normal;
// @end
    vec3 wp=vec3(dot(row0,p),dot(row1,p),dot(row2,p));
    style=tintStyle.w;
    st=texcoord;
// @if flora
#ifndef SOLID_ONLY
// @end
    float wind=uSky.z;
    if(style<=-2. && wind>0.) {
        float t=uEye.w*1.7;
        float wave=sin(dot(wp.xz,vec2(0.57,0.98))-t)+
                   0.6*sin(dot(wp.xz,vec2(-1.32,2.1))-t*1.36);
        if(style==-4.) {
            wp.z+=wind*st.x*(0.39*sin(t*3.1-st.x*8.6+wp.y*2.35)+0.23*wave);
            wp.y+=st.x*0.088*sin(t*2.3+st.x*5.);
        }
// @if flora
        else if(style==-3. || style==-6. || style==-7.) {
            // A common sway keeps boughs attached to the stem. The tips
            // flutter separately and carry the same motion into shadows.
            vec2 root=vec2(row0.w,row2.w);
            float sway=sin(dot(root,vec2(0.23,0.41))-t*0.67);
            wp.xz+=vec2(0.096,0.038)*sway*wind*position.y;
            if(style==-3.) wp+=vec3(0.023,0.028,0.014)*wave*wind*sq(1.-st.y);
        } else wp.xz+=vec2(0.052,0.025)*wave*wind*st.y*st.y;
// @end
    }
// @if flora
    // Grass roots follow the slope while the blades grow towards the sky.
    if(style==-2. || style==-5.) {
        vec3 up=vec3(row0.y,row1.y,row2.y);
        wp+=(vec3(0.,length(up),0.)-up)*(0.72*max(0.,position.y));
    }
#endif
// @end
// @if landscapes
#ifdef SC_LANDSCAPES
    if(tintId.a==60007. && tintStyle.y>0.) {
        vec2 root=vec2(row0.w,row2.w);
        float phase=uEye.w*1.72-dot(root,vec2(.73,.85));
        float gust=sin(phase)+.36*sin(phase*1.93+dot(wp.xz,vec2(1.43,2.4)));
        wp.xz+=vec2(.71,.55)*uSky.z*gust*tintStyle.y;
    }
#endif
// @end
    worldPos=wp;
    mat3 cofactors=mat3(cross(row1.xyz,row2.xyz),cross(row2.xyz,row0.xyz),cross(row0.xyz,row1.xyz));
    geometricNormal=unit(normal*cofactors);
// @if instancing
    float parity=dot(row0.xyz,cofactors[0])<0. ? -1. : 1.;
    geometricNormal*=parity;
// @if landscapes
#ifdef SC_LANDSCAPES
#ifndef SHADOW_PASS
    if(tintId.a==60007. && tintStyle.x>0.) {
        // Preserve the silhouette of thin cables as they become smaller
        // than a pixel. Only explicitly marked vertices use this bias.
        float yScale=length(vec3(uClip[0].y,uClip[1].y,uClip[2].y));
        float pixel=abs((uClip*vec4(wp,1.)).w)*2.*uSize.w/max(.01,yScale);
        wp+=geometricNormal*clamp(tintStyle.x*pixel-.008,0.,.047);
        worldPos=wp;
    }
#endif
#endif
// @end
// @end
// @if surfaces
#ifdef SC_SURFACES
    if(style>=32.) {
        // The glTF tangent is a rotation about the normal. Its signed
        // angle and handedness share one float, preserving both UV sets.
        vec3 axis=abs(normal.z)<.95 ? vec3(0,0,1) : vec3(0,1,0);
        vec3 u=unit(cross(axis,normal));
        float angle=abs(tintStyle.b)-4.;
        vec3 t=cos(angle)*u+sin(angle)*cross(normal,u);
        tangentSign=vec4(unit(vec3(dot(t,row0.xyz),dot(t,row1.xyz),dot(t,row2.xyz))),sign(tintStyle.b));
// @if instancing
        tangentSign.w*=parity;
// @end
    }
#endif
// @end
    vertexColor=tintStyle.rgb;
    surface=params;
    colorId=tintId;
#ifdef SHADOW_PASS
// @if rect_lights
    if(uPass.w< -1.5) {
        int i=int(uPass.x);
        vec3 rel=wp-lights[i].posRadius.xyz;
        float z=dot(rel,lights[i].cone.xyz);
        float f=lights[i].posRadius.w,n=.0125;
        vec2 xy=vec2(dot(rel,normalize(lights[i].rectU.xyz)),
                     dot(rel,normalize(lights[i].rectV.xyz)));
        gl_Position=vec4(.25*xy,((f+n)*z-2.*n*f)/(f-n),z);
        return;
    }
// @end
    gl_Position=(uPass.x<0.5 ? uShadow0 : uShadow1)*vec4(wp,1.);
// @if shadow_pages
    if(uPass.x>=2.) {
        gl_Position=uPageClip*vec4(wp,1.);
        gl_Position.xy=(gl_Position.xy-uPass.yz-vec2(.5))*(2.*uPageParams.x);
    }
// @end
#else
#ifdef MIRROR_PASS
    wp.y=2.*uLake.x-wp.y;
#endif
    gl_Position=uClip*vec4(wp,1.);
#endif
#endif
}
