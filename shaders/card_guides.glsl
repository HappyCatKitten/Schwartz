// Proposals only choose directions. Hit visibility and radiance still come
// from the actual screen or world trace. Integrate every overlapping guide.
struct EmitterGuide {
    vec4 center;
    vec4 shape;
};
layout(std140) uniform CardGuides {
    EmitterGuide uGuides[8];
};
struct GuideWeights {
    float score[8];
    int count;
    float total;
};
GuideWeights guideWeights(vec3 origin,vec3 n) {
    GuideWeights weights;
    weights.count=0;
    weights.total=0.;
    if(uCardLo.w<=0.)return weights;
    for(int i=0;i<8;i++) {
        EmitterGuide r=uGuides[i];
        if(r.center.w==0.)break;
        vec3 delta=r.center.xyz-origin;
        float offset=abs(delta[int(r.shape.z)]);
        float d2=dot(delta,delta);
        float span=length(r.shape.xy);
        weights.score[i]=0.;
        if(offset<.01 || d2>sq(26.+span))continue;
        float facing=max(0.,dot(delta,n)+.25*span);
        float reach=1.-smoothstep(23.+span,26.+span,sqrt(d2));
        float score=reach*r.center.w*offset*facing/sq(d2+.25*span*span);
        weights.score[i]=score;
        weights.total+=score;
        weights.count=i+1;
    }
    return weights;
}
vec3 guideSample(vec3 origin,GuideWeights weights,float selector,vec2 uv) {
    float threshold=selector*weights.total;
    int index=0;
    for(int i=0;i<8;i++) {
        if(i>=weights.count)break;
        if(weights.score[i]<=0.)continue;
        index=i;
        threshold-=weights.score[i];
        if(threshold<=0.)break;
    }
    EmitterGuide r=uGuides[index];
    vec3 offset=unpackAxes((2.*uv-1.)*r.shape.xy,0.,int(r.shape.z));
    return unit(r.center.xyz-origin+offset);
}
float guidePdf(vec3 origin,vec3 ray,GuideWeights weights) {
    float pdf=0.;
    for(int i=0;i<8;i++) {
        if(i>=weights.count)break;
        if(weights.score[i]<=0.)continue;
        EmitterGuide r=uGuides[i];
        int axis=int(r.shape.z);
        vec3 delta=r.center.xyz-origin;
        float cosine=ray[axis];
        if(delta[axis]*cosine<=0. || abs(cosine)<1e-6)continue;
        float t=delta[axis]/cosine;
        vec2 projected=cardUV(ray*t-delta,axis);
        if(all(lessThanEqual(abs(projected),r.shape.xy)))
            pdf+=weights.score[i]*t*t*r.shape.w/abs(cosine);
    }
    return pdf/weights.total;
}
