// Finite rectangular emitters. power.rgb is intensity on the panel axis.
// A 4 x 4 atlas holds perspective depths from the shadow-casting centres.
uniform sampler2D t43;

struct PanelLobe {
    mat3 frame;
    vec4 shape;
};

// Approximate GGX with a linearly transformed cosine. The transform
// preserves the horizon (z'=2*alpha*z), so one clipped polygon serves
// both lobes. Fit the scale and shear to the height-correlated Smith
// distribution of reflected directions. At low roughness it concentrates
// about the mirror direction instead of collapsing to a point highlight.
// The integrated energy comes from ggxEnergy, independent of this fit.
PanelLobe panelLobe(vec3 n,vec3 view,float nv,float rough) {
    vec3 x=view-n*dot(n,view);
    float sine=length(x);
    if(sine<.0001)x=cross(abs(n.z)<.95?vec3(0,0,1):vec3(0,1,0),n);
    x=unit(x);
    float a=sq(max(.08,rough));
    float s=sqrt(sq(nv)*(1.-a*a)+a*a);
    float t=1.-nv/s;
    vec3 r=vec3(1.,a,a*a);
    vec3 u=vec3(1.,t,t*t);
    float sx=dot(r,mat3(
        1.,0.,.46868+.29781*a,
        8.01208,-6.47098,-4.79254+3.37429*a,
        -2.03173,-6.592,14.93771-6.96859*a)*u);
    float sy=dot(r,mat3(
        1.,0.,.72711-.01175*a,
        -.17096,1.29487,-.85573,
        -.11695,-.54940,-.08764)*u);
    float shear=dot(r,mat3(
        1.,0.,-.67749-.00788*a,
        -2.68511,2.39180,1.11891,
        4.58572-2.77819*t,-7.60128+6.16478*t,2.068-3.27616*t)*u);
    // Suppress anisotropy as the view axis becomes undefined.
    sy=mix(sx*s*s,sy,smoothstep(0.,.12,sine));
    return PanelLobe(mat3(x,cross(n,x),n),vec4(sx*s*s,sy,shear*(1.-a*a)*sx*s*sine,2.*a));
}

vec3 panelTransform(vec3 v,vec4 shape) {
    return unit(vec3(shape.x*v.x+shape.z*v.z,shape.y*v.y,shape.w*v.z));
}

// Integrate a great-circle edge, projected onto the normal and divided
// by 2*pi. The rational fit to acos(x)/sqrt(1-x*x) on [0,1] also gives
// the correct finite limit for distant, nearly coincident corners.
float panelEdge(vec3 a,vec3 b) {
    float cosine=dot(a,b);
    float x=abs(cosine);
    float f=(.2499996+x*(.1431116+.0040551*x))/(1.+x*(1.209006+.286462*x));
    vec3 axis=cross(a,b);
    if(cosine<0.)f=.5*inversesqrt(max(dot(axis,axis),1.e-14))-f;
    return f*axis.z;
}
vec3 panelHorizon(vec3 above,vec3 below) {
    return mix(above,below,above.z/(above.z-below.z));
}

float panelIntegral(vec3 a,vec3 b,vec3 c,vec3 d,vec3 e,bool pentagon) {
    float sum=panelEdge(a,b)+panelEdge(b,c)+panelEdge(d,a);
    if(pentagon)return sat(sum+panelEdge(c,e)+panelEdge(e,d));
    return sat(sum+panelEdge(c,d));
}
vec2 panelCoverage(vec3 center,vec3 u,vec3 v,vec4 shape) {
    // Put the highest vertex first while retaining the winding.
    bool flipU=u.z<0.,flipV=v.z<0.;
    if(flipU)u=-u;
    if(flipV)v=-v;
    if(flipU!=flipV){vec3 old=u;u=v;v=old;}
    vec3 a=center+u+v,b=center-u+v,c=center-u-v,d=center+u-v,e=vec3(0.);
    if(a.z<=0.)return vec2(0.);
    bool pentagon=false;
    if(c.z<0.) {
        // Clip the actual rectangle at grazing incidence. A partially
        // visible lamp still illuminates a surface facing past its centre.
        if(b.z>0.) {
            if(d.z>0.) {e=panelHorizon(d,c);pentagon=true;}
            else d=panelHorizon(a,d);
            c=panelHorizon(b,c);
        } else {
            b=panelHorizon(a,b);
            if(d.z>0.)c=panelHorizon(d,c);
            else {d=panelHorizon(a,d);c=d;}
        }
    }
    float diffuse=panelIntegral(unit(a),unit(b),unit(c),unit(d),unit(e),pentagon);
    float glossy=panelIntegral(panelTransform(a,shape),panelTransform(b,shape),
        panelTransform(c,shape),panelTransform(d,shape),panelTransform(e,shape),pentagon);
    return vec2(diffuse,glossy);
}

// Inverse depth is affine on a plane in perspective projection. Correct
// each comparison at the actual texel centre using the receiver plane,
// rather than increasing the depth bias with the whole filter width.
struct PanelMap {
    ivec2 tile;
    float size;
    vec2 pixel;
    vec2 slope;
    float invZ;
    float invFar;
};
float panelBlocker(PanelMap map,vec2 offset) {
    vec2 pixel=floor(clamp(map.pixel+offset,vec2(0.),vec2(map.size-1.)));
    float raw=texelFetch(t43,map.tile+ivec2(pixel),0).r;
    float blocker=mix(1./.0125,map.invFar,raw);
    float delta=dot(pixel+.5-map.pixel,map.slope);
    float plane=map.invZ+clamp(delta,-.4*map.invZ,.4*map.invZ);
    return blocker>plane+map.invZ*.0025 ? blocker : 0.;
}

// @if local_shadows
#ifdef SC_LOCAL_SHADOWS
// Compare four texel centres first, then interpolate visibility. Filtering
// depth before comparison would create a false blocker between surfaces.
float panelPCF(PanelMap data,vec2 offset) {
    vec2 f=fract(data.pixel+offset-.5);
    vec2 a=offset-f;
    float up=mix(sign(panelBlocker(data,a)),sign(panelBlocker(data,a+vec2(1,0))),f.x);
    float down=mix(sign(panelBlocker(data,a+vec2(0,1))),sign(panelBlocker(data,a+vec2(1))),f.x);
    return mix(up,down,f.y);
}
float localVisibility(PointLight lamp,vec3 l,vec3 receiver) {
    int face=0;
    float handle=lamp.rectU.w;
    if(lamp.cone.w==0.) {
        vec3 a=abs(l);
        int axis=a.x>=max(a.y,a.z)?0:(a.y>=a.z?1:2);
        face=2*axis+(l[axis]>0.?1:0);
        if(face<3)handle=lamp.rectU[face];
        else handle=lamp.rectV[face-3];
    }
    LocalBasis basis=localBasis(lamp,face);
    float z=-dot(l,basis.forward);
    if(handle<.5||z<=.0125)return 1.;
    vec2 uv=.5-vec2(dot(l,basis.right),dot(l,basis.up))*(.5/(basis.slope*z));
    int slot=int(handle)-1,side=textureSize(t43,0).x/4;
    ivec2 origin=ivec2(slot&3,slot>>2)*side;
    float denom=-dot(l,receiver);
    vec2 slope=vec2(0.);
    if(abs(denom)>.025*z)slope=vec2(dot(basis.right,receiver),dot(basis.up,receiver))*
        (2.*basis.slope/(denom*float(side)));
    PanelMap data=PanelMap(origin,float(side),uv*float(side),slope,1./z,1./lamp.posRadius.w);
    return 1.-panelPCF(data,vec2(0.));
}
float panelVisibility(PanelMap data,vec2 extent,float edge) {
    // Estimate the blocker distance across the projected emitter.
    const vec2 taps[12]=vec2[12](vec2(1,0),vec2(-1,0),vec2(0,1),vec2(0,-1),
        vec2(.38,0),vec2(-.38,0),vec2(0,.38),vec2(0,-.38),
        vec2(.78,.78),vec2(-.78,.78),vec2(.78,-.78),vec2(-.78,-.78));
    vec2 search=clamp(extent*(1.55*data.invZ),vec2(1.5),vec2(data.size*.18));
    float sum=0.,count=0.;
    for(int k=0;k<=12;k++) {
        vec2 offset=vec2(0.);
        if(k<12)offset=taps[k]*search;
        float hit=panelBlocker(data,offset);
        if(hit>0.) {sum+=1./hit;count+=1.;}
    }
    if(count==0.)return 1.;
    // Similar triangles give independent projected half-widths. A point
    // of contact only needs bilinear PCF. Stable stratification avoids a
    // screen-space random pattern crawling across a moving shadow.
    vec2 radius=clamp(extent*(count/sum-data.invZ),vec2(0.),vec2(.20*data.size));
    float blocked=0.;
    if(max(radius.x,radius.y)<.35) {
        blocked=panelPCF(data,vec2(0.));
    } else {
        for(int k=0;k<16;k++) {
            vec2 q=(vec2(k,(5*k+2)%16)-7.5)/8.;
            blocked+=panelPCF(data,q*radius)/16.;
        }
    }
    return 1.-blocked*(1.-smoothstep(.44,.5,edge));
}
#endif
// @end

float panelShadow(PointLight lamp,vec3 l,vec2 halfSize,vec3 receiver,float z) {
    if(lamp.rectU.w<.5 || z<=.0125)return 1.;
    vec3 right=lamp.rectU.xyz/halfSize.x,up=lamp.rectV.xyz/halfSize.y;
    vec2 uv=.5-vec2(dot(l,right),dot(l,up))*(.125/z);
    float edge=max(abs(uv.x-.5),abs(uv.y-.5));
    if(edge>=.5)return 1.;
    int slot=int(lamp.rectU.w)-1;
    int side=textureSize(t43,0).x/4;
    ivec2 origin=ivec2(slot&3,slot>>2)*side;
    float invZ=1./z;
    float denom=-dot(l,receiver);
    vec2 slope=vec2(0.);
    if(abs(denom)>.025*z)
        slope=vec2(dot(right,receiver),dot(up,receiver))*(8./(denom*float(side)));
    PanelMap map=PanelMap(origin,float(side),uv*float(side),slope,invZ,1./lamp.posRadius.w);
    vec2 extent=halfSize*(float(side)*.125);
// @if local_shadows
#ifdef SC_LOCAL_SHADOWS
    return panelVisibility(map,extent,edge);
#endif
// @else

    // Search near the projected footprint of a blocker halfway to the
    // surface. A fixed upper bound prevents shadows from crossing tiles.
    const vec2 taps[8]=vec2[8](
        vec2(.23,.07),vec2(-.23,-.07),vec2(-.12,.39),vec2(.12,-.39),
        vec2(.81,.48),vec2(-.81,-.48),vec2(-.63,.88),vec2(.63,-.88));
    vec2 search=clamp(extent*invZ,vec2(1.5),vec2(.095*float(side)));
    float sum=panelBlocker(map,vec2(0.));
    float count=sign(sum);
    for(int k=0;k<8;++k) {
        float blocker=panelBlocker(map,taps[k]*search);
        sum+=blocker;
        count+=sign(blocker);
    }
    if(count==0.)return 1.;

    // Similar triangles in each panel axis. Contact gives a one-texel
    // transition. The penumbra grows with blocker-receiver separation.
    vec2 radius=clamp(extent*(sum/count-invZ),vec2(.75),vec2(.13*float(side)));
    const vec2 filterTaps[12]=vec2[12](
        vec2(-.92,-.42),vec2(-.75,.78),vec2(-.58,.08),vec2(-.42,-.75),
        vec2(-.25,.42),vec2(-.08,-.12),vec2(.08,.12),vec2(.25,-.42),
        vec2(.42,.75),vec2(.58,-.08),vec2(.75,-.78),vec2(.92,.42));
    vec2 jitter=vec2(grain(gl_FragCoord.xy),grain(gl_FragCoord.yx+4.))-.5;
    float blocked=0.;
    for(int k=0;k<12;++k)
        blocked+=sign(panelBlocker(map,(filterTaps[k]+.3*jitter)*radius));
    return 1.-(blocked/12.)*(1.-smoothstep(.44,.5,edge));
// @end
}

vec3 panelLight(PointLight lamp,vec3 l,vec3 receiver,PanelLobe lobe,
                vec3 diffuse,vec3 specular,float cutoff) {
    float z=-dot(lamp.cone.xyz,l);
    if(z<=0.)return vec3(0.);
    vec3 u=lamp.rectU.xyz,v=lamp.rectV.xyz;
    vec3 center=l*lobe.frame;
    vec3 localU=u*lobe.frame,localV=v*lobe.frame;
    if(center.z+abs(localU.z)+abs(localV.z)<=0.)return vec3(0.);
    vec2 halfSize=vec2(length(u),length(v));
    float visibility=panelShadow(lamp,l,halfSize,receiver,z);
    if(visibility<=0.)return vec3(0.);
    vec2 coverage=panelCoverage(center,localU,localV,lobe.shape);
    float area=4.*halfSize.x*halfSize.y;
    return lamp.power.rgb*(diffuse*coverage.x+specular*coverage.y)*
           (visibility*cutoff/max(area,1.e-6));
}
