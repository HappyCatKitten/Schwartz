// A small set of moving opaque solids, tested analytically so thin shutters
// can block rays that skip many empty cells of the static distance field.
struct CardBox {
    vec4 center;
    vec4 extent;
    vec4 rotation;
    vec4 base;
};
layout(std140) uniform CardBoxes {
    vec4 uBoxLo;
    vec4 uBoxHi;
    CardBox uBoxes[8];
};
struct BoxHit {
    float distanceHit;
    int index;
    vec3 n;
};
vec3 boxRotate(vec4 q,vec3 p) {
    return p+2.*cross(q.xyz,cross(q.xyz,p)+q.w*p);
}
// Return the entry face and ray parameter in world metres. For an origin
// inside a solid, the surface has already been reached at distance zero.
float boxEntry(vec3 origin,vec3 ray,vec3 extent,float limit,out vec3 normal) {
    vec3 signRay=mix(vec3(-1.),vec3(1.),greaterThanEqual(ray,vec3(0.)));
    vec3 inv=signRay/max(abs(ray),vec3(1e-8));
    vec3 nearSide=(-origin-signRay*extent)*inv;
    vec3 farSide=(-origin+signRay*extent)*inv;
    float entry=max(nearSide.x,max(nearSide.y,nearSide.z));
    float leave=min(farSide.x,min(farSide.y,farSide.z));
    normal=vec3(0.);
    if(entry>leave || leave<=.00001 || entry>=limit)return limit;
    int axis=nearSide.x==entry ? 0 : (nearSide.y==entry ? 1 : 2);
    normal[axis]=-signRay[axis];
    return max(0.,entry);
}
BoxHit firstBox(vec3 origin,vec3 ray,float limit,bool shadow) {
    BoxHit hit=BoxHit(limit,-1,vec3(0.));
    if((shadow ? uBoxHi.w : uBoxLo.w)<.5 || limit<=0.)return hit;
    vec3 n;
    if(uBoxLo.w>1.5) {
        vec3 center=.5*(uBoxLo.xyz+uBoxHi.xyz);
        if(boxEntry(origin-center,ray,.5*(uBoxHi.xyz-uBoxLo.xyz),limit,n)>=limit)return hit;
    }
    for(int i=0;i<8;i++) {
        if(i>=int(uBoxLo.w))break;
        CardBox item=uBoxes[i];
        if(shadow && item.extent.w<.5)continue;
        vec4 q=vec4(-item.rotation.xyz,item.rotation.w);
        vec3 p=boxRotate(q,origin-item.center.xyz);
        float t=boxEntry(p,boxRotate(q,ray),item.extent.xyz,hit.distanceHit,n);
        if(t<hit.distanceHit) {
            hit=BoxHit(t,i,boxRotate(item.rotation,n));
            if(shadow)break;
        }
    }
    return hit;
}
