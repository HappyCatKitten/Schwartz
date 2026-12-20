float cardShadow(vec3 at,vec3 ray,float distanceLimit) {
// @if card_occluders
    vec3 p0=at/uCardOrigin.w+uCardOrigin.xyz;
    if(firstBox(p0,ray,distanceLimit/uCardOrigin.w,true).index>=0)return 0.;
// @end
    vec3 inverse=1./max(abs(ray),vec3(.000001));
    float t=.05;
    for(int k=0;k<32;++k) {
        if(t>=distanceLimit)break;
        vec3 p=at+t*ray;
        if(!insideField(p))break;
        ivec4 record=gridRecord(ivec3(p));
        vec3 local=fract(p);
        float leave=cellExit(local,ray,inverse);
// @if layered_cards
        if(record.z>=128) {
            CardPlane plane=rayCard(record,local,ray,leave,t,distanceLimit);
            if(plane.area>.07)return 1.-smoothstep(.07,.77,plane.area);
        } else
// @end
        if(record.w==0) {
            ivec2 card=gridCard(record);
            int axis=int(texelFetch(t50,card,0).w*255.+.5);
            vec3 q=local+.5*min(distanceLimit-t,leave)*ray;
            ivec2 tap=2*card+ivec2(step(vec2(.5),cardUV(q,axis)));
            float height=texelFetch(t51,tap,0).a;
            if(height>0.) {
                float span=.5*abs(ray[axis])*min(leave,distanceLimit-t);
                float diff=abs((height*255.-1.)/254.-q[axis]);
                if(diff<span+.20 && t>.22)
                    return 1.-smoothstep(.07,.77,texelFetch(t52,tap,0).b);
            }
        }
        t+=fieldStep(record,leave);
    }
    return 1.;
}

vec3 cardIrradiance(vec3 grid,vec3 p,vec3 n) {
    vec3 start=grid+n*.28;
    float sun=sat(dot(n,uSun.xyz))*uSun.w;
    vec3 irradiance=vec3(0.);
    if(sun>0.)irradiance=uSunColor.rgb*sun*cardShadow(start,uSun.xyz,120.);
    for(int i=0;i<32;++i) {
        if(i>=int(uOptions.z))break;
        vec3 toLamp=lights[i].posRadius.xyz-p;
        float radius=lights[i].posRadius.w;
        float d2=dot(toLamp,toLamp);
        float facing=dot(n,toLamp);
        if(d2>=radius*radius || facing<=0.)continue;
        float distanceToLight=sqrt(d2);
        vec3 l=toLamp/distanceToLight;
        float falloff=sq(sat(1.-sq(d2/(radius*radius))))/(.18+d2);
// @if spotlights
        falloff*=coneGain(i,-toLamp);
// @end
        if(falloff<.00001)continue;
        float vis=cardShadow(start,l,distanceToLight*uCardOrigin.w-.3);
        irradiance+=lights[i].power.rgb*(facing/distanceToLight*falloff*vis);
    }
    // A weak hemispherical fill prevents grey daylight in the night volume.
    float daylight=smoothstep(-.2,.18,uSun.y);
    vec3 sky=mix(vec3(.019,.023,.042),vec3(.26,.35,.47),daylight)*skyLight();
    return irradiance/PI+sky*(.56+.42*n.y);
}
