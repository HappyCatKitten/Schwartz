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
// Separable cubic reconstruction. Fold the two central weights into one
// linear fetch on each axis, omit the four small corner lobes and normalize.
vec4 sampleHistory(vec2 q){
    vec2 p=q/uResolve.xy-.5;
    vec2 f=fract(p);
    vec2 w0=-.5*f*(1.-f)*(1.-f);
    vec2 w3=-.5*f*f*(1.-f);
    vec2 w2=f*(.5+f*(2.-1.5*f));
    vec2 w=1.-w0-w3;
    vec2 p0=(floor(p)-.5)*uResolve.xy,p3=p0+3.*uResolve.xy;
    vec2 mid=p0+(1.+w2/w)*uResolve.xy;
    vec4 c=texture(t30,mid);
    vec4 left=texture(t30,vec2(p0.x,mid.y));
    vec4 right=texture(t30,vec2(p3.x,mid.y));
    vec4 down=texture(t30,vec2(mid.x,p0.y));
    vec4 up=texture(t30,vec2(mid.x,p3.y));
    vec3 rgb=w.x*w.y*c.rgb;
    rgb+=w.y*(w0.x*left.rgb+w3.x*right.rgb);
    rgb+=w.x*(w0.y*down.rgb+w3.y*up.rgb);
    // Bias the depth toward the closest of the four neighbours to catch
    // disocclusions. No extra sample is needed for this conservative test.
    float closest=min(min(left.a,right.a),min(up.a,down.a));
    float previousDepth=mix(c.a,min(closest,c.a),.7);
    return vec4(max(rgb/(w.x+w.y-w.x*w.y),vec3(0.)),previousDepth);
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
    vec3 foreground=vec3(nearest,center.a);
    // Edge-aware reconstruction and a local variance envelope. Logarithmic
    // distance permits one threshold for nearby faces and far silhouettes.
    for(int y=-1;y<=1;y++) for(int x=-1;x<=1;x++){
        vec2 shift=vec2(float(x),float(y));
        vec4 tap=texture(t19,(nearest+shift)*uSize.zw);
        vec3 cc=compressYCoCg(tap.rgb);
        vec2 d=shift-delta;
        float w=sq(max(0.,1.-(uLens.z>0.?.96:.87)*dot(d,d)));
        w*=1.-.24*smoothstep(.002,.06,abs(tap.a-center.a));
        if(dot(d,d)<.85 && tap.a<foreground.z-.002){foreground=vec3(nearest+shift,tap.a);}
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
    // At a silhouette take motion from the nearby foreground, even if a
    // jittered centre tap just missed it. Keep the centre's actual depth
    // in the output so the next frame still sees the newly exposed layer.
    float distanceNow=exp2(13.*foreground.z)-1.;
    vec3 p=uEye.xyz+viewRay(lookup)*distanceNow;
    int record=int(texture(t8,foreground.xy*uSize.zw).a*255.+.5);
    if(record>=3 && (uLake.z<.5||abs(p.y-uLake.x)>.02)){
        if(record>194)return;
        int idx=3*(record-3);
        vec4 surface=vec4(p,1.);
        p=vec3(dot(uMotion[idx],surface),dot(uMotion[idx+1],surface),dot(uMotion[idx+2],surface));
    }
    vec4 prev=uPrevious*vec4(p,1.);
    vec2 q=prev.xy/prev.w*.5+.5;
    if(prev.w<=0.||any(greaterThan(abs(q-.5),vec2(.5)-.5*uResolve.xy)))return;
    vec4 old=sampleHistory(q);
    float motion=length((uv-q)/uResolve.xy);
    // Compare the reprojected distance to the prior depth at this pixel.
    // Reconstruct Z along the previous view ray using the vertical FOV.
    vec2 slope=(q*2.-1.)*vec2(uResolve.y/uResolve.x,1.);
    float invFov=length(vec3(uPrevious[0].y,uPrevious[1].y,uPrevious[2].y));
    float expected=log2(1.+prev.w*sqrt(1.+dot(slope,slope)/max(.001,invFov*invFov)))/13.;
    // A previous surface closer to the camera may conceal the new pixel.
    // In the other direction, a thin object may be reacquiring coverage.
    // Rely more on colour clipping for that case to retain edge stability.
    float reject=smoothstep(.001,.009,max(expected-old.a,.009*(old.a-expected)));
    vec3 history=compressYCoCg(old.rgb);
    vec3 mean=total*(1./9.);
    vec3 sigma=sqrt(abs(square*(1./9.)-mean*mean));
    vec3 radius=sigma*mix(1.93,1.68,smoothstep(.5,24.,motion))+.002;
    vec3 lower=max(lo-.001,mean-radius);
    vec3 upper=min(hi+.001,mean+radius);
    vec3 mid=.5*(upper+lower);
    vec3 diff=history-mid;
    vec3 extent=max(.5*(upper-lower),vec3(.001));
    vec3 k=abs(diff)/extent;
    float clip=max(max(k.x,k.y),max(k.z,1.));
    float reactive=smoothstep(.022,.23,abs(history.x-now.x)-sigma.x);
    history=mid+diff/clip;
    float confidence=(1.-reject)*(1.-.74*reactive);
    confidence*=mix(1.,.51,smoothstep(.35,14.,motion));
    // A jitter sample near the output pixel's centre carries more information.
    float keep=clamp(uLens.z+.72*(dot(delta,delta)-.146),.55,.96)*confidence;
    fragColor.rgb=expandYCoCg(mix(now,history,keep));
}
