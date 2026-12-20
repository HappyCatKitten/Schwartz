// Half resolution depth-aware diffuse gathering. Each visible sample is a
// small secondary emitter. Alpha stores horizon-weighted occlusion.
in vec2 uv;
out vec4 fragColor;
uniform sampler2D t7;
uniform sampler2D t9;
uniform sampler2D t11;
// @if surface_cache
uniform sampler2D t30;
// Reconstruct from the probe plane with tangent-plane distance. A
// foreground railing must not inherit the light on the wall behind it.
vec3 probeIrradiance(vec3 p,vec3 n,float distanceToEye,vec3 fallback) {
    float spacing=uCardFlags.z;
    vec2 grid=(uv*uSize.xy-.5)/spacing-.5;
    ivec2 size=textureSize(t30,0);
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
        sum+=(exp2(tap.rgb*4.)-1.)*weight;
        total+=weight;
    }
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
