// Temporal reconstruction from a jittered low-resolution linear HDR image.
// uResolve.xy is the output texel size, zw is the input jitter in UV.
// History and the previous projection are both in stable display coordinates.
in vec2 uv;
out vec4 fragColor;
uniform sampler2D t8;
uniform sampler2D t19;
uniform sampler2D t30;

vec3 compressYCoCg(vec3 rgb) {
    vec3 c=rgb/(1.+dot(rgb,vec3(.25,.5,.25)));
    return vec3(dot(c,vec3(.25,.5,.25)),.5*(c.r-c.b),.25*(2.*c.g-c.r-c.b));
}
vec3 expandYCoCg(vec3 v) {
    float x=v.x-v.z;
    vec3 c=vec3(x+v.y,v.x+v.z,x-v.y);
    return max(vec3(0.),c)/max(1.-v.x,.004);
}
void main() {
    vec2 lookup=uv-uResolve.zw;
    vec2 samplePos=lookup*uSize.xy;
    vec2 nearest=floor(samplePos)+.5;
    vec2 delta=samplePos-nearest;
    vec4 center=texture(t19,nearest*uSize.zw);
    if(uLens.z<=0.&&dot(uResolve.zw,uResolve.zw)==0.&&
       all(lessThan(abs(uSize.xy*uResolve.xy-1.),vec2(.0001)))){
        fragColor=center;return;
    }
    vec3 total=vec3(0.),square=vec3(0.),sum=vec3(0.);
    vec3 lo=vec3(2.),hi=-lo;
    float weight=0.;
    // Edge-aware reconstruction and a local variance envelope. Logarithmic
    // distance permits one threshold for nearby faces and far silhouettes.
    for(int y=-1;y<=1;y++) for(int x=-1;x<=1;x++){
        vec2 shift=vec2(float(x),float(y));
        vec4 tap=texture(t19,(nearest+shift)*uSize.zw);
        vec3 cc=compressYCoCg(tap.rgb);
        vec2 d=shift-delta;
        float w=sq(max(0.,1.-0.93*dot(d,d)));
        w*=1.-.86*smoothstep(.002,.019,abs(tap.a-center.a));
        sum+=cc*w;
        weight+=w;
        total+=cc;
        square+=cc*cc;
        lo=min(lo,cc);
        hi=max(hi,cc);
    }
    vec3 now=sum/max(weight,1.e-5);
    fragColor=vec4(expandYCoCg(now),center.a);
    if(uLens.z<=0.)return;
    float distanceNow=exp2(13.*center.a)-1.;
    vec3 p=uEye.xyz+viewRay(lookup)*distanceNow;
    int record=int(texture(t8,nearest*uSize.zw).a*255.+.5);
    if(record>=3 && (uLake.z<.5||abs(p.y-uLake.x)>.02)){
        if(record>194)return;
        int idx=3*(record-3);
        vec4 surface=vec4(p,1.);
        p=vec3(dot(uMotion[idx],surface),dot(uMotion[idx+1],surface),dot(uMotion[idx+2],surface));
    }
    vec4 prev=uPrevious*vec4(p,1.);
    vec2 q=prev.xy/prev.w*.5+.5;
    if(prev.w<=0.||any(greaterThan(abs(q-.5),vec2(.5)-.5*uResolve.xy)))return;
    vec4 old=texture(t30,q);
    float motion=length((uv-q)/uResolve.xy);
    // Compare the reprojected distance to the prior depth at this pixel.
    // Reconstruct Z along the previous view ray using the vertical FOV.
    vec2 slope=(q*2.-1.)*vec2(uResolve.y/uResolve.x,1.);
    float invFov=length(vec3(uPrevious[0].y,uPrevious[1].y,uPrevious[2].y));
    float expected=log2(1.+prev.w*sqrt(1.+dot(slope,slope)/max(.001,invFov*invFov)))/13.;
    float reject=smoothstep(.0018,.018,abs(expected-old.a));
    vec3 history=compressYCoCg(old.rgb);
    vec3 mean=total*(1./9.);
    vec3 sigma=sqrt(abs(square*(1./9.)-mean*mean));
    vec3 radius=sigma*mix(1.7,1.05,smoothstep(.5,24.,motion))+.002;
    vec3 lower=max(lo-.001,mean-radius);
    vec3 upper=min(hi+.001,mean+radius);
    vec3 mid=.5*(upper+lower);
    vec3 diff=history-mid;
    vec3 extent=max(.5*(upper-lower),vec3(.001));
    vec3 k=abs(diff)/extent;
    float clip=max(max(k.x,k.y),max(k.z,1.));
    float reactive=smoothstep(.022,.23,abs(history.x-now.x)-sigma.x);
    history=mid+diff/clip;
    float confidence=(1.-.95*reject)*(1.-.74*reactive);
    confidence*=mix(1.,.62,smoothstep(1.,46.,motion));
    // A jitter sample near the output pixel's centre carries more information.
    float keep=clamp(uLens.z+.18*(dot(delta,delta)-.16),.55,.94)*confidence;
    fragColor.rgb=expandYCoCg(mix(now,history,keep));
}
