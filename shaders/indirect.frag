// Half resolution depth-aware diffuse gathering. Each visible sample is a
// small secondary emitter. Alpha stores horizon-weighted occlusion.
in vec2 uv;
out vec4 fragColor;
uniform sampler2D t7;
uniform sampler2D t9;
uniform sampler2D t11;
// @if surface_cache
uniform sampler2D t30;
// @if adaptive_probes
vec4 gatherExtra(vec3 p,vec3 n,float dist,ivec2 base) {
    vec4 sum=vec4(0.);
    vec3 field=(p-uCardOrigin.xyz)*uCardOrigin.w;
    if(any(lessThan(field,vec3(0.)))||any(greaterThanEqual(field,uCardShape.xyz)))return sum;
    for(int i=0;i<4;i++) {
        ivec2 cell=base+ivec2(i&1,i>>1);
        ivec2 slot=extraSlot(cell);
        if(slot.x<0)continue;
        vec4 info=texelFetch(t30,slot+ivec2(int(uAdaptive.y),0),0);
        if(info.x<=0.)continue;
        ivec2 at=extraPixel(cell,info.x);
        vec2 offset=(vec2(at)+.5-uv*uSize.xy)/uCardFlags.z;
        float radius=sat(1.-.62*dot(offset,offset));
        vec3 q=reconstruct(extraUV(at),texelFetch(t9,at,0).x);
        float weight=sq(radius)*probeAgreement(n,unpackNormal(info.yz),q-p,dist);
        if(weight<.01)continue;
        // A nearer silhouette can separate receivers on the same plane.
        ivec2 mid=ivec2(floor((vec2(at)+.5+uv*uSize.xy)*.5));
        vec3 halfway=reconstruct(extraUV(mid),texelFetch(t9,mid,0).x);
        if(abs(dot(n,halfway-p))>.025+.005*dist)continue;
        vec4 v=texelFetch(t30,slot,0);
        sum+=vec4(exp2(v.rgb*4.)-1.,1.)*weight;
    }
    return sum;
}
// @end
// Reconstruct from the probe plane with tangent-plane distance. A
// foreground railing must not inherit the light on the wall behind it.
vec3 probeIrradiance(vec3 p,vec3 n,float distanceToEye,vec3 fallback) {
    float spacing=uCardFlags.z;
    vec2 grid=(uv*uSize.xy-.5)/spacing-.5;
// @if adaptive_probes
    ivec2 size=ivec2(uAdaptive.xw);
// @else
    ivec2 size=textureSize(t30,0);
// @end
    vec2 f=fract(grid);
    vec3 sum=vec3(0.);
    float total=0.;
    for(int i=0;i<4;i++) {
        ivec2 delta=ivec2(i&1,i>>1);
        ivec2 cell=ivec2(floor(grid))+delta;
        if(any(lessThan(cell,ivec2(0)))||any(greaterThanEqual(cell,size)))continue;
        vec4 tap=texelFetch(t30,cell,0);
        if(tap.a<=0.)continue;
        vec2 st=min(floor((vec2(cell)+.5)*spacing)+.5,uSize.xy-.5)*uSize.zw;
        vec3 q=reconstruct(st,textureLod(t9,st,0.).x);
        vec3 m=unpackNormal(textureLod(t7,st,0.).xy);
        vec2 w=mix(1.-f,f,vec2(delta));
        float weight=w.x*w.y*sq(sat(dot(n,m)));
        weight/=1.+sq(dot(n,q-p)/(.03+.006*distanceToEye));
// @if adaptive_probes
        if(uAdaptive.y>0.) {
            float mismatch=max(abs(dot(n,q-p)),abs(dot(m,q-p)));
            weight*=1.-smoothstep(.025+.0075*distanceToEye,.090+.022*distanceToEye,mismatch);
        }
// @end
        sum+=(exp2(tap.rgb*4.)-1.)*weight;
        total+=weight;
    }
// @if adaptive_probes
    if(uAdaptive.y>0. && total<.62) {
        vec4 extra=gatherExtra(p,n,distanceToEye,ivec2(floor(grid)));
        float uncovered=1.-smoothstep(.20,.62,total);
        sum+=extra.rgb*uncovered;
        total+=extra.a*uncovered;
    }
// @end
    float weight=uCardFlags.x*smoothstep(.02,.48,total);
    return mix(fallback,sum/max(.0001,total),weight);
}
// @end
void main(){
    float d=texture(t9,uv).r;
    vec3 p=reconstruct(uv,d);
    float dist=length(p-uEye.xyz);
    if(d>=0.999999 || dist>370.) {fragColor=vec4(0.);return;}
    vec3 n=unpackNormal(texture(t7,uv).xy);
    float angle=TAU*fract(grain(gl_FragCoord.xy)+uOptions.w*0.618034);
    vec2 dir=vec2(cos(angle),sin(angle));
    const mat2 spiral=mat2(-0.73737,0.67549,-0.67549,-0.73737);
    float radius=clamp(dist*0.17,0.55,3.8);
    float pixels=clamp(uSize.y*radius/max(dist,0.4),6.,135.);
    float occ=0.;
    vec3 bounce=vec3(0);
    int taps=uOptions.x>=2.?16:(uOptions.x>0.?10:6);
    for(int i=0;i<16;i++){
        if(i>=taps)break;
        float r=(float(i)+0.4)/float(taps);
        vec2 q=uv+dir*(2.5+r*r*pixels)*uSize.zw;
        dir=spiral*dir;
        if(any(greaterThan(abs(q-0.5),vec2(0.5))))continue;
        float depth=texture(t9,q).r;
        vec3 delta=reconstruct(q,depth)-p;
        float d2=dot(delta,delta)+0.00002;
        vec3 toSample=delta*inversesqrt(d2);
        float horizon=max(dot(n,toSample)-0.115,0.);
        float falloff=sat(1.-d2/(radius*radius));
        occ+=horizon*falloff;
        if(uEffects.y>0. && horizon>0. && d2<radius*radius*3.) {
            vec3 other=unpackNormal(texture(t7,q).xy);
            float transfer=horizon*max(0.,dot(other,-toSample))*sat(1.-d2/(radius*radius*3.));
            bounce+=min(texture(t11,q).rgb,vec3(6.))*transfer;
        }
    }
    fragColor=vec4(bounce*5.2,occ*2.15)/float(taps);
// @if surface_cache
    if(uCardFlags.x>0.)
        fragColor.rgb=probeIrradiance(p,n,dist,fragColor.rgb);
// @end
}
