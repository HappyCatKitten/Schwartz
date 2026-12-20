// One probe per screen tile. Integrate stratified cosine-weighted rays
// over its hemisphere. Visible hits retain the full material resolution.
// Off-screen and disoccluded rays can still hit the lit world capture.
out vec4 fragColor;
uniform sampler2D t7;
uniform sampler2D t9;
uniform sampler2D t11;

// @if radiosity
// Use the full-resolution screen hit for direct light. Only add the
// transfer if the captured tangent plane agrees with the visible surface.
vec3 screenBounce(vec3 position,vec3 n) {
    vec3 grid=(position-uCardOrigin.xyz)*uCardOrigin.w;
    if(!insideField(grid))return vec3(0.);
    ivec4 record=gridRecord(ivec3(grid));
    if(record.w!=0)return vec3(0.);
    vec3 local=fract(grid);
// @if layered_cards
    ivec3 best=pointCard(record,local,n,true);
    ivec2 card=best.xy;
    int axis=best.z;
// @else
    ivec2 card=gridCard(record);
    int axis=int(texelFetch(t50,card,0).w*255.+.5);
// @end
    ivec2 q=ivec2(step(vec2(.5),cardUV(local,axis)));
    ivec2 tap=card*2+q;
    vec4 surface=texelFetch(t52,tap,0);
    vec3 normal=unpackNormal(surface.xy);
    float alpha=texelFetch(t51,tap,0).a;
    if(alpha<=0.||dot(n,normal)<.65)return vec3(0.);
    vec3 center=unpackAxes((vec2(q)+.5)*.5,(255.*alpha-1.)/254.,axis);
    if(abs(dot(normal,center-local))>.2)return vec3(0.);
    return cardIndirect(card)*surface.b;
}
// @end

vec4 screenLight(vec3 p,vec3 n,vec3 ray,float viewDepth,out float reach) {
    reach=0.;
    vec3 origin=p+n*max(.028,.0015*viewDepth);
    float t=clamp(.004*viewDepth,.03,.19);
    vec4 projected=uClip*vec4(origin,1.);
    vec4 along=uClip*vec4(ray,0.);
    for(int i=0;i<9;++i) {
        vec4 q=projected+t*along;
        if(q.w<=.01 || any(greaterThan(abs(q.xy),vec2(q.w))))break;
        vec2 st=q.xy*(.5/q.w)+.5;
        float z=textureLod(t9,st,0.).x;
        float delta=q.w-1./((2.*z-1.)*uWorld[2].w+uWorld[3].w);
        if(delta>0.) {
            if(delta>.052+.22*t)break;
            vec3 normal=unpackNormal(textureLod(t7,st,0.).xy);
            if(dot(normal,ray)>-.04)break;
            vec3 lit=textureLod(t11,st,0.).rgb;
// @if layered_cards
            // Long screen steps can skip a complete plate. Stop just
            // before the visible surface to avoid replacing its detail.
            if(t*uCardOrigin.w>2.2)
                reach=max(0.,dot(reconstruct(st,z)-p,ray)-.6/uCardOrigin.w);
// @end
// @if radiosity
            if(uCardBounce.x>.5){
                vec2 pixel=(floor(st*uSize.xy)+.5)*uSize.zw;
                lit+=screenBounce(reconstruct(pixel,z),normal);
            }
// @end
            return vec4(min(vec3(16.),lit),1.);
        }
        t=1.79*t+.035;
    }
    return vec4(0.);
}
// @if adaptive_probes
float chooseProbe(ivec2 cell) {
    int span=int(uCardFlags.z);
    ivec2 centre=min(cell*span+span/2,ivec2(uSize.xy)-1);
    float d0=texelFetch(t9,centre,0).x;
    vec3 p0=reconstruct(extraUV(centre),d0);
    vec3 n0=unpackNormal(texelFetch(t7,centre,0).xy);
    int stride=span==12?5:3;
    float score=0.,best=0.;
    // Every row and column is visited twice. Thin horizontal and vertical
    // features remain eligible even if all the regular centres miss them.
    for(int i=0;i<24;i++) {
        if(i>=span*2)break;
        int x=i%span;
        int y=(x*stride+(i/span)*(span/2))%span;
        ivec2 px=cell*span+ivec2(x,y);
        if(any(greaterThanEqual(px,ivec2(uSize.xy))))continue;
        float d=texelFetch(t9,px,0).x;
        if(d>=.999999)continue;
        vec3 p=reconstruct(extraUV(px),d);
        vec3 n=unpackNormal(texelFetch(t7,px,0).xy);
        float z=1./((2.*min(d,d0)-1.)*uWorld[2].w+uWorld[3].w);
        float agreement=probeAgreement(n,n0,p-p0,z);
        if(d0<.999999 && agreement>=.55)continue;
        if(!insideField((p-uCardOrigin.xyz)*uCardOrigin.w))continue;
        vec2 shift=vec2(px-centre)/uCardFlags.z;
        float rank=(1.-agreement)*(d<d0?1.65:1.)/(1.+dot(shift,shift));
        if(rank>score) {
            score=rank;
            best=float(1+x+16*y)/255.;
        }
    }
    if(best<=0.)return 0.;

    // Avoid tracing when the four regular donors already cover this face.
    ivec2 px=extraPixel(cell,best);
    vec3 p=reconstruct(extraUV(px),texelFetch(t9,px,0).x);
    vec3 n=unpackNormal(texelFetch(t7,px,0).xy);
    float z=distance(p,uEye.xyz);
    vec2 grid=vec2(px)/uCardFlags.z-.5;
    vec2 f=fract(grid);
    float support=0.;
    for(int i=0;i<4;i++) {
        ivec2 offset=ivec2(i&1,i>>1);
        ivec2 other=ivec2(floor(grid))+offset;
        if(any(lessThan(other,ivec2(0)))||any(greaterThanEqual(other,ivec2(uAdaptive.xw))))continue;
        ivec2 at=min(other*span+span/2,ivec2(uSize.xy)-1);
        vec3 m=unpackNormal(texelFetch(t7,at,0).xy);
        vec3 q=reconstruct(extraUV(at),texelFetch(t9,at,0).x);
        vec2 w=mix(1.-f,f,vec2(offset));
        support+=w.x*w.y*probeAgreement(n,m,q-p,z);
    }
    return support>=.48?0.:best;
}
// @end
void main() {
    vec2 st=min(floor(gl_FragCoord.xy*uCardFlags.z)+.5,uSize.xy-.5)*uSize.zw;
// @if adaptive_probes
    float address=0.;
    if(gl_FragCoord.x>=uAdaptive.x) {
        ivec2 cell=extraCell(ivec2(gl_FragCoord.xy));
        if(cell.x<0){fragColor=vec4(0.);return;}
        address=chooseProbe(cell);
        if(address<=0.){fragColor=vec4(0.);return;}
        st=extraUV(extraPixel(cell,address));
    }
// @end
    float depth=textureLod(t9,st,0.).r;
    vec3 p=reconstruct(st,depth);
    vec3 grid=(p-uCardOrigin.xyz)*uCardOrigin.w;
    if(depth>=.999999 || !insideField(grid)) {fragColor=vec4(0.);return;}

    vec3 n=unpackNormal(textureLod(t7,st,0.).xy);
    vec3 tangent=unit(cross(abs(n.y)<.96?vec3(0.,1.,0.):vec3(0.,0.,1.),n));
    vec3 bitangent=cross(n,tangent);
    float z=1./((2.*depth-1.)*uWorld[2].w+uWorld[3].w);
    float seed=grain(gl_FragCoord.xy);
    float phase=fract(seed+uOptions.w*.618033989);
    float offset=fract(.5+uOptions.w*.75487766+seed*.5);
    // Invest a full angular sample set on disoccluding cuts and when a
    // light changes. Once a stable history exists, interleave shorter
    // low-discrepancy sequences over successive frames.
    int rays=uOptions.x>=3.?8:(uOptions.x>=2.?6:4);
    if(uCardFlags.w<.5)rays*=2;
    int cosineRays=rays;
// @if card_guides
    vec3 origin=p+n*(.19/uCardOrigin.w);
    GuideWeights weights=guideWeights(origin,n);
    float threshold=.0001+.01*uSunColor.w+.001*uSun.w;
    float confidence=smoothstep(0.,threshold,weights.total*uCardLo.w);
    int aimed=confidence>fract(seed*13.217) ? max(1,rays/3) : 0;
    cosineRays-=aimed;
    float jitter=fract(seed*1.643+uOptions.w*.41421356);
// @end
    vec3 sum=vec3(0.);
    for(int i=0;i<16;++i) {
        if(i>=rays)break;
        vec3 ray;
// @if card_guides
        if(i>=cosineRays) {
            float j=float(i-cosineRays);
            vec2 uv=fract(vec2(phase,offset)+vec2(.75487766,.56984029)*j);
            ray=guideSample(origin,weights,(j+jitter)/float(aimed),uv);
            if(dot(n,ray)<=0.)continue;
        } else
// @end
        {
            float radius=(float(i)+offset)/float(cosineRays);
            float phi=TAU*fract(float(i)*.381966+phase);
            ray=n*sqrt(1.-radius)+(tangent*cos(phi)+bitangent*sin(phi))*sqrt(radius);
        }
        float reach;
        vec4 sampleLight=screenLight(p,n,ray,z,reach);
        if(sampleLight.a==0. || reach>0.) {
            float travel;
            vec4 field=traceSurface(p,n,ray,reach>0.?reach:26.,.18,false,travel);
            if(sampleLight.a==0. || field.a>=.5)sampleLight=field;
        }
        // Keep saturated signs from turning a single stratum into a firefly.
        float energy=max(.0001,max(sampleLight.r,max(sampleLight.g,sampleLight.b)));
        float weight=sampleLight.a;
// @if card_guides
        if(aimed>0 && weight>0.) {
            float cosine=max(0.,dot(n,ray))/PI;
            float density=float(cosineRays)*cosine+float(aimed)*guidePdf(origin,ray,weights);
            weight*=float(rays)*cosine/max(1e-8,density);
        }
// @end
        sum+=sampleLight.rgb*(min(1.,4./energy)*weight);
    }
    fragColor=vec4(log2(1.+sum/float(rays))*.25,log2(1.+z)/12.);
// @if adaptive_probes
    if(address>0.)fragColor.a=address;
// @end
}
