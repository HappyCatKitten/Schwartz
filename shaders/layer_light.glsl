struct OpticalLayer {
    float coverage; float width; float stretch; vec3 tangent;
    vec3 f0; GGXEnergy film; float throughput;
};
OpticalLayer optical;
vec4 readLayer(vec4 data,vec3 n,float nv) {
    optical.coverage=0.;
    optical.stretch=0.;
    optical.width=0.;
    optical.throughput=1.;
    optical.film.spec=vec3(0.);
    if(abs(data.a*255.-1.)>=.5)return data;
    uvec3 rgb=uvec3(data.rgb*255.+.5);
    uint code=rgb.x|(rgb.y<<8u)|(rgb.z<<16u);
    optical.coverage=float(code&31u)/31.;
    optical.width=float((code>>5u)&31u)/31.;
    optical.stretch=float((code>>10u)&31u)/31.;
    if(optical.stretch>0.) {
        float angle=float(code>>17u)*(PI/128.);
        vec3 x=unit(cross(abs(n.z)>.92?vec3(0,1,0):vec3(0,0,1),n));
        optical.tangent=x*cos(angle)+cross(n,x)*sin(angle);
    }
    if(optical.coverage>0.) {
        float wet=float((code>>15u)&3u)/3.;
        optical.f0=vec3(mix(.04,.0204,wet));
        optical.film=ggxEnergy(optical.f0,optical.width,clamp(nv,.001,1.));
        float through=(1.-optical.film.spec.x)/optical.film.invEscape.x;
        optical.throughput=mix(1.,through,optical.coverage);
    }
    return vec4(0.);
}
vec3 layerEnvironment(vec3 specular) {
    return specular*optical.throughput+optical.coverage*optical.film.spec;
}
float layerFilter(float rough,float metal) {
    return mix(rough,min(rough,optical.width),optical.coverage*mix(.85,.2,metal));
}
float stretchDG(vec3 n,vec3 view,vec3 light,vec3 h,float nh,float nl,float nv,float a2) {
    float a=sqrt(a2);
    float ratio=max(sqrt(1.-.90*optical.stretch),max(a,.0064/a));
    vec2 axes=vec2(a/ratio,a*ratio);
    vec3 x=optical.tangent,y=cross(n,x);
    vec2 v=axes*vec2(dot(x,view),dot(y,view));
    vec2 l=axes*vec2(dot(x,light),dot(y,light));
    vec2 q=vec2(dot(x,h),dot(y,h))/axes;
    float d=1./(PI*a2*sq(max(1.e-6,dot(q,q)+nh*nh)));
    return .5*d/max(1.e-6,nl*length(vec3(v,nv))+nv*length(vec3(l,nl)));
}
// Reciprocal entry/exit attenuation. The upper lobe includes the return
// from light scattered more than once in the film.
vec3 filmDirect(vec3 lower,float nv,float nl,float nh,float vh,float sin2) {
    GGXEnergy e=optical.film;
    float a2=e.alpha*e.alpha;
    float d=a2/(PI*sq(max(a2,sin2+a2*nh*nh)));
    float g=.5/max(1.e-6,nl*sqrt(nv*nv*(1.-a2)+a2)+nv*sqrt(nl*nl*(1.-a2)+a2));
    vec3 f=mix(optical.f0,vec3(1),pow5(1.-vh));
    vec2 terms=ggxDirectional(e.alpha,nl);
    vec3 trans=vec3(1)-ggxReflectance(optical.f0,e.scatter,terms);
    vec3 upper=(d*g*f+e.multiple*terms.x/PI)*nl;
    return mix(lower,lower*(vec3(1)-e.spec)*trans+upper,optical.coverage);
}
