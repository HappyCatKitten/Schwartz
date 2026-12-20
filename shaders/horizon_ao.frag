// Cosine-weighted visibility on paired half-circles through the view vector.
uniform sampler2D t7;
uniform sampler2D t9;
out vec4 fragColor;

// The receiver tangent defines the unobstructed horizon. An isolated sample
// can only close part of the arc unless adjacent samples support its depth.
float traceArc(ivec2 pixel,vec2 dir,vec3 p,vec3 n,vec3 v,float edge,
               float footprint,float seed,int taps) {
    float radius=uHorizon.x;
    float span=clamp(radius/footprint,1.,144.);
    float peak=0.,run=0.,lastDepth=0.,lastSize=0.,first=0.;
    ivec2 previous=pixel;
    for(int j=0;j<6;j++) {
        if(j>=taps)break;
        float t=(float(j)+seed)/float(taps);
        float offset=1.+(span-1.)*t*t*(0.45+0.55*t);
        ivec2 q=pixel+ivec2(round(dir*offset));
        if(any(lessThan(q,ivec2(0)))||any(greaterThanEqual(q,ivec2(uSize.xy))))break;
        if(all(equal(q,previous)))continue;
        previous=q;
        float z=texelFetch(t9,q,0).r;
        vec3 delta=reconstruct((vec2(q)+.5)*uSize.zw,z)-p;
        // An abrupt rise crosses somewhere between taps. Use the
        // midpoint in the projected plane to avoid widening the gap.
        float depth=dot(v,delta);
        float tEdge=depth>lastDepth+uHorizon.z*.5?.5+.5*lastSize/offset:1.;
        float d2=max(mix(depth*depth,dot(delta,delta),tEdge*tEdge),1.e-9);
        float inv=inversesqrt(d2);
        float rise=dot(n,delta)*inv;
        float cosine=clamp(depth*inv,-1.,1.);
        float falloff=sqrt(sat(1.-d2/(radius*radius)));
        float weight=smoothstep(.018,.09,rise)*falloff;
        float candidate=max(0.,cosine-edge)*weight;
        float support=sat(uHorizon.z/max(uHorizon.z,depth));
        // Confirm a short but coherent span before promoting a silhouette.
        // Two adjacent hits on a thin handrail are weak evidence at grazing angles.
        if(candidate<=0. || run<=0. || abs(lastDepth-depth)>uHorizon.z+1.6*footprint*(offset-lastSize)) {
            first=offset;
            run=candidate;
        }else run=max(run,candidate);
        float extent=footprint*(offset-first)/max(depth,uHorizon.z);
        peak=max(peak,run*mix(support,1.,smoothstep(.04,.18,extent)));
        lastDepth=depth;
        lastSize=offset;
    }
    return min(1.,edge+peak);
}

void main(){
    ivec2 pixel=ivec2(gl_FragCoord.xy*uHorizon.w);
    float z=texelFetch(t9,pixel,0).r;
    if(z>=.9999999) {fragColor=vec4(0.);return;}
    vec3 n=unpackNormal(texelFetch(t7,pixel,0).rg);
    vec3 p=reconstruct((vec2(pixel)+.5)*uSize.zw,z);
    vec3 v=unit(uEye.xyz-p);
    float nv=max(.0001,dot(n,v));
    float clipW=(uClip*vec4(p,1.)).w;
    // A fixed screen sequence avoids a boiling pattern without TAA.
    float phase=float((pixel.x*773+pixel.y*583)&1023)/1024.;
    float seed=.19+.56*fract(phase*4.137);
    int slices=uOptions.x>=3.?5:(uOptions.x>=2.?4:2);
    int taps=uOptions.x>=3.?6:(uOptions.x>=2.?5:4);
    vec3 blockedMoment=vec3(0.);
    float total=0.,blocked=0.;
    for(int i=0;i<5;i++) {
        if(i>=slices)break;
        float angle=PI*(float(i)+phase)/float(slices);
        vec2 dir=vec2(cos(angle),sin(angle));
        vec3 plane=(uWorld[0].xyz*dir.x*uSize.z+uWorld[1].xyz*dir.y*uSize.w)*(2.*clipW);
        plane-=v*dot(plane,v);
        float footprint=max(1.e-6,length(plane));
        vec3 tangent=plane/footprint;
        float nt=dot(tangent,n);
        float lengthN=sqrt(nv*nv+nt*nt);
        float s0=nv/lengthN;
        for(int side=0;side<2;side++) {
            float signT=side==0?1.:-1.;
            float along=nt*signT;
            float c0=clamp(-along/lengthN,-1.,1.);
            float a0=acos(c0);
            total+=.5*(nv+along*a0);
            float c=traceArc(pixel,dir*signT,p,n,v,c0,footprint,seed,taps);
            if(c<=c0)continue;
            float s=sqrt(max(0.,1.-c*c));
            // Integrate (nv*cos(a)+along*sin(a))*sin(a) over the
            // blocked arc. Its first moment bends the environment lobe.
            blocked+=.5*(nv*c*c+along*(a0-acos(c)+s*c));
            float dc=c*c*c-c0*c0*c0,ds=s0*s0*s0-s*s*s;
            blockedMoment+=v*(nv*dc+along*ds)+
                tangent*signT*(nv*ds+along*(3.*(c-c0)-dc));
        }
    }
    total=max(total,.001);
    float occlusion=sat(blocked/total);
    vec3 bent=unit(n*(2.*total+.001)-blockedMoment);
    // RGBA8 stores the bent normal and two digits of occlusion.
    // Reserve alpha zero for empty sky texels.
    float hi=occlusion*255.;
    fragColor=vec4(packNormal(bent),floor(hi)/255.,(1.+254.*fract(hi))/255.);
}
