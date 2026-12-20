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
// @if stellar
#ifdef SOLID_ONLY
out vec3 localSurface;
#endif
// @end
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
// @if canopy
#ifdef SC_LANDSCAPES
uniform sampler2D t38;
// The placement origin anchors a whole plant to the same travelling gust.
// A smaller, shorter wave flexes the crown without splitting shared stems.
vec3 canopySlope(vec3 p,vec2 origin,vec3 axis,float height) {
    vec2 wind=vec2(.8,.6),across=vec2(-.6,.8);
    float t=uEye.w*uCanopy.z;
    float run=dot(origin,wind);
    float crosswind=dot(origin,across);
    float swell=sin(.39*run-.92*t+.48*sin(.29*crosswind+.36*t));
    float wave=sin(.94*run+.38*crosswind-2.21*t);
    float envelope=.30+.70*sq(.5+.5*swell);
    float flutter=sin(2.18*dot(p.xz,wind)+3.6*p.y-4.8*t);
    float tip=smoothstep(.04,.31,height);
    float lean=.40+.79*swell+envelope*(1.12*wave+.39*tip*flutter);
    float twist=.40*sin(crosswind*.63+run*.27-1.42*t);
    vec2 flow=wind*lean+across*twist;
    vec3 bend=vec3(flow.x,0.,flow.y);
    return (bend-axis*dot(bend,axis))*(.032*min(3.,uSky.z*uCanopy.y));
}
#endif
// @end
void main() {
// @if stellar
#ifdef SOLID_ONLY
    localSurface=position;
#endif
// @end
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
// @if canopy
    vec3 stem=vec3(0.),slope=vec3(0.);
    bool flexible=false;
// @end
    if(tintId.a==60007. && tintStyle.y>0.) {
        vec2 root=vec2(row0.w,row2.w);
// @if canopy
        // A null canopy restores the original landscape wind. With the
        // effect active, a zero motion multiplier holds the plant still.
        if(any(greaterThan(uCanopy,vec4(0.))) && style>=32. && style<1056.) {
            int flags=3*(int(style)-31);
            if((flags>>8)<textureSize(t38,0).y)
                flexible=(int(texelFetch(t38,ivec2(flags&255,flags>>8),0).x)&384)!=0;
        }
        if(flexible) {
            // UV1.y stores .032 times height above the root, in model
            // metres. Correct it for instance scale, then bend on an arc.
            vec3 up=vec3(row0.y,row1.y,row2.y);
            stem=unit(up);
            float h=tintStyle.y*(1./.032)*length(up);
            slope=canopySlope(wp,root,stem,h);
            wp+=h*(slope-stem*(.5*dot(slope,slope)));
        } else
// @end
        {
            float phase=uEye.w*1.72-dot(root,vec2(.73,.85));
            float gust=sin(phase)+.36*sin(phase*1.93+dot(wp.xz,vec2(1.43,2.4)));
            wp.xz+=vec2(.71,.55)*uSky.z*gust*tintStyle.y;
        }
    }
#endif
// @end
    worldPos=wp;
    mat3 cofactors=mat3(cross(row1.xyz,row2.xyz),cross(row2.xyz,row0.xyz),cross(row0.xyz,row1.xyz));
    geometricNormal=unit(normal*cofactors);
// @if canopy
#ifdef SC_LANDSCAPES
    // First-order inverse transpose of the same stem shear as the position.
    if(flexible)geometricNormal=unit(geometricNormal-stem*dot(geometricNormal,slope));
#endif
// @end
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
        vec3 tangent=vec3(dot(t,row0.xyz),dot(t,row1.xyz),dot(t,row2.xyz));
// @if canopy
#ifdef SC_LANDSCAPES
        if(flexible)tangent+=slope*dot(tangent,stem);
#endif
// @end
        tangentSign=vec4(unit(tangent),sign(tintStyle.b));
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
// @if local_shadows
        int code=int(uPass.x),i=code&31;
        LocalBasis basis=localBasis(lights[i],code>>5);
        vec3 rel=wp-lights[i].posRadius.xyz;
        float z=dot(rel,basis.forward);
        float f=lights[i].posRadius.w,n=.0125;
        vec2 xy=vec2(dot(rel,basis.right),dot(rel,basis.up));
        gl_Position=vec4(xy/basis.slope,((f+n)*z-2.*n*f)/(f-n),z);
// @else
        int i=int(uPass.x);
        vec3 rel=wp-lights[i].posRadius.xyz;
        float z=dot(rel,lights[i].cone.xyz);
        float f=lights[i].posRadius.w,n=.0125;
        vec2 xy=vec2(dot(rel,normalize(lights[i].rectU.xyz)),
                     dot(rel,normalize(lights[i].rectV.xyz)));
        gl_Position=vec4(.25*xy,((f+n)*z-2.*n*f)/(f-n),z);
// @end
        return;
    }
// @end
    gl_Position=(uPass.x<0.5 ? uShadow0 : uShadow1)*vec4(wp,1.);
// @if shadow_pages
    if(uPass.x>=2.) {
        gl_Position=uPageClip*vec4(wp,1.);
// @if stable_sun
        if(uPass.y>=16.) {
            uvec4 header=uPageTable[63];
            vec2 q=(gl_Position.xy+uintBitsToFloat(header.xy))/uintBitsToFloat(header.z);
            gl_Position.xy=(q-(uPass.yz-vec2(16.,0.))-.5)*(2.*uPageParams.x);
        } else
// @end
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
