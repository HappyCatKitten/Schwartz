// Reproject the last frame. Limit its contribution at disocclusions, at
// inconsistent depths and outside the current frame's local color range.
in vec2 uv;
out vec4 fragColor;
uniform sampler2D t19;
uniform sampler2D t30;
void main(){
    vec4 now=texture(t19,uv);
    fragColor=now;
    if(uLens.z<0.01)return;
    float dist=exp2(now.a*13.)-1.;
    vec3 p=uEye.xyz+viewRay(uv)*dist;
    vec4 prev=uPrevious*vec4(p,1.);
    vec2 q=prev.xy/prev.w*0.5+0.5;
    if(prev.w<=0. || any(greaterThan(abs(q-0.5),vec2(0.5)))) return;
    vec4 old=texture(t30,q);
    float motion=length((uv-q)*uSize.xy);
    float reject=smoothstep(0.003,0.038,abs(now.a-old.a));
    vec3 lo=now.rgb,hi=now.rgb;
    for(int i=0;i<8;i++){
        vec2 shift=vec2(float((i+i/4)%3-1),float((i+i/4)/3-1));
        vec3 c=texture(t19,uv+shift*uSize.zw).rgb;
        lo=min(lo,c);hi=max(hi,c);
    }
    vec3 mid=(lo+hi)*0.5;
    vec3 halfRange=0.56*(hi-lo)+0.005;
    vec3 delta=old.rgb-mid;
    vec3 ratio=abs(delta)/halfRange;
    float clip=max(max(ratio.x,ratio.y),max(ratio.z,1.));
    vec3 history=mid+delta/clip;
    float weight=(1.-0.85*reject)*uLens.z*mix(1.,0.57,smoothstep(1.,29.,motion));
    fragColor.rgb=mix(now.rgb,history,weight);
}
