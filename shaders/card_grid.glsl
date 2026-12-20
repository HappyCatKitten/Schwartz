// The volume is a tiled linear buffer. Solid cells point to a 2×2 patch
// projected along its dominant world axis. Empty cells store unsigned distance
// to the nearest occupied centre in eighths of a voxel.
uniform sampler2D t49;
uniform sampler2D t50;
uniform sampler2D t51;
uniform sampler2D t52;

// Direct HDR without another texture. Subdivide each stop so the brightest
// mantissa uses almost all eight bits. Square-root mantissas preserve weaker
// channels in coloured lights. Zero alpha remains a missing texel.
vec4 encodeCardLight(vec3 light) {
    float peak=max(light.r,max(light.g,light.b));
    float e=ceil(8.*log2(max(.0000152587890625,peak)));
    float scale=e>=64.?1./255.:exp2(-e*.125);
    return vec4(sqrt(light*scale),(e+160.)/255.);
}
vec3 decodeCardLight(vec4 v) {
    return v.rgb*v.rgb*min(255.,exp2((floor(255.*v.a+.5)-160.)*.125));
}

bool insideField(vec3 point) {
    return all(greaterThanEqual(point,vec3(0.))) && all(lessThan(point,uCardShape.xyz));
}
ivec4 gridRecord(ivec3 cell) {
    int index=cell.x+int(uCardShape.x)*(cell.z+int(uCardShape.z)*cell.y);
    ivec4 r=ivec4(255.*texelFetch(t49,ivec2(index&2047,index>>11),0)+.5);
// @if layered_cards
    if(r.z>=128){r.z|=r.w<<8;r.w=0;}
// @end
    return r;
}
ivec2 gridCard(ivec4 record) {
// @if layered_cards
    int id=record.x+256*record.y+65536*(record.z&15)-1;
// @else
    int id=record.x+256*record.y+65536*record.z-1;
// @end
    return ivec2(id&511,id>>9);
}
vec3 unpackAxes(vec2 st,float height,int axis) {
    return axis==0 ? vec3(height,st) : (axis==1 ? vec3(st.y,height,st.x) : vec3(st,height));
}
vec2 cardUV(vec3 local,int axis) {
    return axis==0 ? local.yz : (axis==1 ? local.zx : local.xy);
}
float cellExit(vec3 local,vec3 ray,vec3 inverse) {
    vec3 sides=mix(local,1.-local,greaterThan(ray,vec3(0.)))*inverse;
    return min(sides.x,min(sides.y,sides.z));
}
float fieldStep(ivec4 record,float leave) {
    // At most half a voxel diagonal from point to sample and from obstacle
    // centre to its nearest corner. Distance was rounded down, never up.
    return max(leave+.001,float(record.w)*.125-1.733);
}

// @if layered_cards
// High bits of an occupied field entry and the primary's axis form a
// reverse address in the same atlas. A pair never needs another sampler.
ivec2 pairedCard(ivec4 record,int axisCode) {
    int rank=(axisCode>>2)*2048+((record.z>>4)&7)*256+(record.z>>8);
    int id=int(uCardShape.w)-1-rank;
    return ivec2(id&511,id>>9);
}
struct CardPlane {
    ivec2 tap;
    float h;
    float slope;
    float area;
};
// Test both projected planes in ray order. Within depth quantization error
// prefer a front face so coplanar opposite sides can carry distinct colours.
CardPlane rayCard(ivec4 record,vec3 local,vec3 ray,float leave,float t,float end) {
    CardPlane best=CardPlane(ivec2(0),0.,0.,0.);
    ivec2 card=gridCard(record);
    int code=int(255.*texelFetch(t50,card,0).w+.5);
    int axis=code&3;
    for(int layer=0;layer<2;layer++) {
        if(layer>0) {
            if(record.z<128)break;
            card=pairedCard(record,code);
            axis=int(255.*texelFetch(t50,card,0).w+.5);
        }
        ivec2 q=ivec2(step(vec2(.5),cardUV(local+.5*leave*ray,axis)));
        for(int j=0;j<2;j++) {
            ivec2 tap=2*card+q;
            vec4 surface=texelFetch(t52,tap,0);
            float alpha=texelFetch(t51,tap,0).a;
            if(surface.b<=0.||alpha<=0.)break;
            vec3 normal=unpackNormal(surface.xy);
            float slope=dot(normal,ray);
            if(abs(slope)<.009)break;
            vec3 center=unpackAxes((vec2(q)+.5)*.5,(255.*alpha-1.)/254.,axis);
            float h=dot(normal,center-local)/slope;
            if(h<-.048||h>leave+.048||t+h<.16||t+h>end)break;
            ivec2 nextQ=ivec2(step(vec2(.5),cardUV(local+h*ray,axis)));
            if(j==0&&any(notEqual(q,nextQ))) {q=nextQ;continue;}
            if(record.z>=128&&surface.b<=.03)break;
            bool tie=abs(h-best.h)<.006&&slope*best.slope<0.;
            if(best.area==0.||(tie?slope<0.:h<best.h))best=CardPlane(tap,h,slope,surface.b);
            break;
        }
    }
    return best;
}
// Screen-space transfers must agree with the visible tangent plane.
// Diagnostics have only an eye direction and use that to break ties.
ivec3 pointCard(ivec4 record,vec3 local,vec3 direction,bool screenHit) {
    ivec2 card=gridCard(record);
    int code=int(255.*texelFetch(t50,card,0).w+.5);
    int axis=code&3;
    ivec3 best=ivec3(card,axis);
    if(record.z<128)return best;
    float error=1e6;
    for(int i=0;i<2;i++) {
        if(i>0) {
            card=pairedCard(record,code);
            axis=int(255.*texelFetch(t50,card,0).w+.5);
        }
        ivec2 q=ivec2(step(vec2(.5),cardUV(local,axis)));
        vec4 surface=texelFetch(t52,2*card+q,0);
        float alpha=texelFetch(t51,2*card+q,0).a;
        vec3 n=unpackNormal(surface.xy);
        float facing=dot(direction,n);
        if(alpha<=0.||surface.b<=0.||(screenHit&&facing<.65))continue;
        vec3 p=unpackAxes((vec2(q)+.5)*.5,(255.*alpha-1.)/254.,axis);
        float d=abs(dot(n,p-local))+(!screenHit&&facing<0.?.006:0.);
        if(d<error){best=ivec3(card,axis);error=d;}
    }
    return best;
}
// @end
