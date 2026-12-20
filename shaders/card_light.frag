// Reusable view-independent outgoing radiance. Only the light's affected
// portion is recomputed after an edit, with no camera-dependent depth maps.
uniform sampler2D t53;
out vec4 fragColor;

float cardShadow(vec3 at,vec3 ray,float distanceLimit) {
    vec3 inverse=1./max(abs(ray),vec3(.000001));
    float t=.05;
    for(int k=0;k<32;++k) {
        if(t>=distanceLimit)break;
        vec3 p=at+t*ray;
        if(!insideField(p))break;
        ivec4 record=gridRecord(ivec3(p));
        vec3 local=fract(p);
        float leave=cellExit(local,ray,inverse);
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
void main() {
    ivec2 tap=ivec2(gl_FragCoord.xy);
    ivec2 card=tap>>1;
    if(card.x+512*card.y>=int(uCardShape.w)) {fragColor=vec4(0.);return;}
    vec4 albedo=texelFetch(t51,tap,0);
    if(albedo.a==0.) {fragColor=vec4(0.);return;}
    ivec4 meta=ivec4(texelFetch(t50,card,0)*255.+.5);
    vec3 local=unpackAxes((vec2(tap&ivec2(1))+.5)*.5,(albedo.a*255.-1.)/254.,meta.w);
    vec3 grid=vec3(meta.xyz)+local;
    vec3 p=grid/uCardOrigin.w+uCardOrigin.xyz;
    if(any(lessThan(p,uCardLo.xyz)) || any(greaterThan(p,uCardHi.xyz)))discard;
    vec4 normal=texelFetch(t52,tap,0);
    vec3 n=unpackNormal(normal.xy);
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
    vec3 reflected=(albedo.rgb*albedo.rgb)*(irradiance/PI+sky*(.56+.42*n.y));
    vec3 emission=(exp2(8.*texelFetch(t53,tap,0).rgb)-1.)*uCardLo.w;
    fragColor=vec4(log2(1.+min(emission+reflected,vec3(255.)))*.125,normal.b);
}
