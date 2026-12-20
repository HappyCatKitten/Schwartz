// Temporal reconstruction from a jittered scene-linear HDR image.
// uResolve.xy is the output texel size, zw is the input jitter in UV.
// History and the previous projection are both in stable display coordinates.
in vec2 uv;
out vec4 fragColor;
// @if upscale
uniform sampler2D t8;
// @end
uniform sampler2D t19;
uniform sampler2D t30;

// A gentle shoulder limits outliers without throwing away subpixel LED energy.
vec3 compressYCoCg(vec3 rgb) {
    vec3 c=rgb/(1.+.36*dot(rgb,vec3(.25,.5,.25)));
    return vec3(dot(c,vec3(.25,.5,.25)),.5*(c.r-c.b),.25*(2.*c.g-c.r-c.b));
}
vec3 expandYCoCg(vec3 v) {
    float x=v.x-v.z;
    vec3 c=vec3(x+v.y,v.x+v.z,x-v.y);
    return max(vec3(0.),c)/max(1.-.36*v.x,.0001);
}
// Separable cubic reconstruction. Fold the two central weights into one
// linear fetch on each axis, omit the four small corner lobes and normalize.
vec4 sampleHistory(vec2 q){
    vec2 p=q/uResolve.xy-.5;
    vec2 f=fract(p);
    vec2 w0=-.67*f*(1.-f)*(1.-f);
    vec2 w3=-.67*f*f*(1.-f);
    vec2 w2=f*(.67+f*(1.66-1.33*f));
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
    // The negative lobes contribute color only. Their depths can belong
    // to unrelated objects even with zero phase (zero weight).
    return vec4(max(rgb/(w.x+w.y-w.x*w.y),vec3(0.)),c.a);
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
    vec3 lo=vec3(16.),hi=-lo;
    // Estimate both a narrow and a wider reconstruction from the same
    // taps. A moving footprint needs more spatial coverage than a still one.
    vec3 wide=vec3(0.);
    float wideWeight=0.;
    float nearZ=center.a,farZ=center.a;
    float weight=0.;
// @if upscale
    vec2 nearestLayer=nearest;
// @end
    vec3 foreground=vec3(nearest,center.a);
    // Edge-aware reconstruction and a local variance envelope. Logarithmic
    // distance permits one threshold for nearby faces and far silhouettes.
// @if supersample
    // At higher shading densities integrate in display pixels. The
    // four closest rows and columns track the actual jittered centre.
    vec2 density=uSize.xy*uResolve.xy;
    bool dense=density.x>1.001;
    int extra=dense?1:0;
    ivec2 first=ivec2(-1)-ivec2(lessThan(delta,vec2(0.)))*extra;
    ivec2 last=first+ivec2(2+extra);
    float samples=float((3+extra)*(3+extra));
    for(int y=first.y;y<=last.y;y++) for(int x=first.x;x<=last.x;x++){
// @else
    for(int y=-1;y<=1;y++) for(int x=-1;x<=1;x++){
// @end
        vec2 shift=vec2(float(x),float(y));
        vec4 tap=texture(t19,(nearest+shift)*uSize.zw);
// @if upscale
        if(tap.a<nearZ)nearestLayer=nearest+shift;
// @end
        nearZ=min(nearZ,tap.a);
        farZ=max(farZ,tap.a);
        vec3 cc=compressYCoCg(tap.rgb);
        vec2 d=shift-delta;
        float w=sq(max(0.,1.-(uLens.z>0.?1.34:.87)*dot(d,d)));
        w*=1.-.12*smoothstep(.002,.06,abs(tap.a-center.a));
        if(dot(d,d)<.85 && tap.a<foreground.z-.002){foreground=vec3(nearest+shift,tap.a);}
        float broad=sq(max(0.,1.-.92*dot(d,d)));
// @if stellar
        // At high contrast, a near-centre jitter phase must still cover
        // neighbouring samples. A positive Gaussian gives the light a
        // continuous footprint as it crosses a pixel boundary.
        if(uStar.w>0.)broad=exp2(-2.61*dot(d,d));
// @end
// @if supersample
        if(dense){
            vec2 sub=d/density;
            broad=exp2(-1.91*dot(sub,sub));
        }
// @end
        wide+=cc*broad;
        wideWeight+=broad;
        sum+=cc*w;
        weight+=w;
        total+=cc;
        square+=cc*cc;
        lo=min(lo,cc);
        hi=max(hi,cc);
    }
    vec3 now=sum/max(weight,1.e-5);
// @if stellar
    // Keep dark lattice silhouettes and tiny overhead lamps on a stable
    // grid. Use more of the footprint where the surrounding contrast is high.
    float coverage=uStar.w>0.?.42+.58*smoothstep(.04,.40,hi.x-lo.x):0.;
    now=mix(now,wide/wideWeight,coverage);
// @end
// @if supersample
    if(dense)now=wide/wideWeight;
// @end
    fragColor=vec4(expandYCoCg(now),center.a);
    if(uLens.z<=0.)return;
    // At a silhouette take motion from the nearby foreground, even if a
    // jittered centre tap just missed it. Keep the centre's actual depth
    // in the output so the next frame still sees the newly exposed layer.
    float distanceNow=exp2(13.*foreground.z)-1.;
    vec3 p=uEye.xyz+viewRay(lookup)*distanceNow;
    float reactive=0.;
    bool rigid=false;
// @if upscale
    vec4 label=texture(t8,foreground.xy*uSize.zw);
    int record=int(label.a*255.+.5);
    reactive=smoothstep(.04,.40,label.b);
    // A moving object just beyond the footprint may have covered this
    // pixel last frame. Stable foliage instead benefits from its history.
    int nearRecord=int(textureLod(t8,nearestLayer*uSize.zw,0.).a*255.+.5);
    if(nearZ<foreground.z-.004&&((nearRecord>=3&&nearRecord<=194)||nearRecord==255))return;
    if(((record>=3&&record<=194)||record==255) && (uLake.z<.5||abs(p.y-uLake.x)>.02)){
        // Do not drag a moving silhouette onto newly exposed background.
        if(record>194||center.a>foreground.z+.002)return;
        rigid=true;
        int idx=3*(record-3);
        vec4 surface=vec4(p,1.);
        p=vec3(dot(uMotion[idx],surface),dot(uMotion[idx+1],surface),dot(uMotion[idx+2],surface));
    }
// @end
    vec4 prev=uPrevious*vec4(p,1.);
    vec2 q=prev.xy/prev.w*.5+.5;
    if(prev.w<=0.||any(greaterThan(abs(q-.5),vec2(.5)-.5*uResolve.xy)))return;
    float motion=length((uv-q)/uResolve.xy);
    vec4 old=motion<.025 ? texelFetch(t30,ivec2(gl_FragCoord.xy),0) : sampleHistory(q);
    // Compare the reprojected distance to the prior depth at this pixel.
    // Reconstruct Z along the previous view ray using the vertical FOV.
    vec2 slope=(q*2.-1.)*vec2(uResolve.y/uResolve.x,1.);
    float invFov=length(vec3(uPrevious[0].y,uPrevious[1].y,uPrevious[2].y));
    float expected=log2(1.+prev.w*sqrt(1.+dot(slope,slope)/max(.001,invFov*invFov)))/13.;
    // Opposite phases can sample different layers of a thin object. A
    // layer that is still in the footprint remains valid at low velocity.
    // A wide depth interval is typical of interleaved branches or railings.
    // Avoid rejecting valid phase changes there on a slow pan.
    float layered=smoothstep(.008,.04,farZ-nearZ);
    float speed=mix(smoothstep(.05,1.4,motion),smoothstep(.15,4.,motion),layered);
    float gap=max(nearZ-old.a,old.a-farZ);
    float absent=smoothstep(.001,.007,gap);
    float reject=smoothstep(.0015,.008,abs(expected-old.a));
    if(!rigid)reject*=mix(absent,1.,speed);
    now=mix(now,wide/wideWeight,.60*smoothstep(.16,1.3,motion));
// @if stellar
    if(coverage>0.){
        // A thin collector covers a different fraction of the pixel on
        // each phase. A bilinear depth between those layers is expected.
        // Retain history only while its depth still lies in the footprint.
        if(!rigid)reject*=1.-.86*layered*(1.-absent)*(1.-smoothstep(1.,5.,motion));
        // Negative cubic lobes can carve a dark outline into a bright
        // glint. Blend toward a positive kernel on very bright edges.
        float impulse=smoothstep(.5,1.8,hi.x-lo.x);
        if(impulse>0. && motion>=.025)
            old.rgb=mix(old.rgb,textureLod(t30,q,0.).rgb,.78*impulse);
    }
// @end
    vec3 history=compressYCoCg(old.rgb);
// @if supersample
    vec3 mean=total/samples;
    vec3 sigma=sqrt(abs(square/samples-mean*mean));
// @else
    vec3 mean=total*(1./9.);
    vec3 sigma=sqrt(abs(square*(1./9.)-mean*mean));
// @end
    vec3 radius=sigma*mix(2.42,1.55,speed)+.002;
    vec3 lower=max(lo-.001,mean-radius);
    vec3 upper=min(hi+.001,mean+radius);
    vec3 mid=.5*(upper+lower);
    vec3 diff=history-mid;
    vec3 extent=max(.5*(upper-lower),vec3(.001));
    vec3 k=abs(diff)/extent;
    float clip=max(max(k.x,k.y),max(k.z,1.));
    float change=smoothstep(.024,.23,abs(history.x-now.x)-sigma.x*mix(2.32,1.23,speed));
    // A subpixel bar can miss an entire 3x3 between phases. Consult
    // four more taps only for outliers, and only on a continuous layer.
    // Uniform changes (e.g. a lamp switching off) still clip immediately.
    float support=0.;
    if(clip>1. && motion<1.6 && reject<.95 && gap<.005){
        vec2 tx=vec2(2.,0.);
        vec4 a=texture(t19,(nearest+tx)*uSize.zw);
        vec4 b=texture(t19,(nearest-tx)*uSize.zw);
        vec4 c=texture(t19,(nearest+tx.yx)*uSize.zw);
        vec4 d=texture(t19,(nearest-tx.yx)*uSize.zw);
        vec3 l=compressYCoCg(min(min(a,b),min(c,d)).rgb);
        vec3 h=compressYCoCg(max(max(a,b),max(c,d)).rgb);
        float spread=max(h.x-lo.x,hi.x-l.x);
        support=smoothstep(.04,.25,spread/(.025+abs(history.x-now.x)))*(1.-smoothstep(.15,1.6,motion));
        float outside=max(center.a-min(min(a.a,b.a),min(c.a,d.a)),max(max(a.a,b.a),max(c.a,d.a))-center.a);
        support*=1.-smoothstep(.004,.007,outside);
    }
    history=mix(mid+diff/clip,history,support);
    change*=1.-support;
    float confidence=(1.-reject)*(1.-(.60+.25*reactive)*change);
    float surfaceKeep=mix(1.,.65,smoothstep(.05,.95,motion));
    float layeredKeep=mix(1.,.91,smoothstep(.3,5.,motion));
    confidence*=mix(surfaceKeep,layeredKeep,layered)*mix(1.,.65,smoothstep(3.,16.,motion));
    // At low resolution an off-centre sample can lie almost a whole
    // display pixel away. Accumulate it more slowly than a direct hit.
    float scale=min(1.,uResolve.x*uSize.x);
    float phase=dot(delta,delta)-.155;
    float keep=clamp(uLens.z+.053+mix(.51,.19,scale)*phase,.6,.974)*confidence;
// @if stellar
    // Damp isolated peaks, but never let an outlier keep a trail on a
    // disocclusion. History stays inside the neighbourhood colour bounds.
    if(coverage>0.){
        float stable=(1.-reject)*(1.-change)*smoothstep(.10,.65,hi.x-lo.x);
        keep=mix(keep,max(keep,uLens.z*.93),stable*(1.-smoothstep(1.,5.,motion)));
    }
// @end
    fragColor.rgb=expandYCoCg(mix(now,history,keep));
}
