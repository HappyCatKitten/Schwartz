// Depth and normal rejection uses the same primary sample that generated
// each probe. History is reprojected in world space onto the previous grid.
out vec4 fragColor;
uniform sampler2D t55;
uniform sampler2D t30;
uniform sampler2D t7;
uniform sampler2D t9;
vec2 probeCentre(ivec2 pos) {
    return min(floor((vec2(pos)+.5)*uCardFlags.z)+.5,uSize.xy-.5)*uSize.zw;
}
void main() {
    ivec2 pos=ivec2(gl_FragCoord.xy);
    vec4 raw=texelFetch(t55,pos,0);
    if(raw.a==0.) {fragColor=raw;return;}
    ivec2 size=textureSize(t55,0);
    vec2 st=probeCentre(pos);
    vec3 n=unpackNormal(textureLod(t7,st,0.).xy);
    vec3 p=reconstruct(st,textureLod(t9,st,0.).r);
    float z=exp2(12.*raw.a)-1.;
    vec3 sum=raw.rgb,lo=sum,hi=sum;
    float total=1.;
    for(int j=0;j<25;++j) {
        if(j==12)continue;
        ivec2 d=ivec2(j%5,j/5)-2;
        ivec2 q=pos+d;
        if(any(lessThan(q,ivec2(0)))||any(greaterThanEqual(q,size)))continue;
        vec4 v=texelFetch(t55,q,0);
        if(v.a<=0.)continue;
        vec2 t=probeCentre(q);
        vec3 m=unpackNormal(textureLod(t7,t,0.).xy);
        vec3 delta=reconstruct(t,textureLod(t9,t,0.).r)-p;
        float weight=sq(sat(dot(n,m)));
        weight*=weight/(1.+sq(dot(n,delta)/(.046+.008*z)));
        weight*=.84/(1.+.55*dot(vec2(d),vec2(d)));
        if(weight<.019)continue;
        sum+=v.rgb*weight;
        total+=weight;
        lo=min(lo,v.rgb);hi=max(hi,v.rgb);
    }
    vec3 color=sum/total;
    vec4 old=uPrevious*vec4(p,1.);
    if(uCardFlags.w>0. && old.w>.01 && all(lessThan(abs(old.xy),vec2(old.w)))) {
        vec2 pixel=(old.xy*(.5/old.w)+.5)*uSize.xy;
        vec2 grid=(pixel-.5)/uCardFlags.z-.5;
        vec2 f=fract(grid);
        vec3 prev=vec3(0.);
        float accepted=0.;
        for(int i=0;i<4;i++) {
            ivec2 d=ivec2(i&1,i>>1);
            ivec2 q=ivec2(floor(grid))+d;
            if(any(lessThan(q,ivec2(0)))||any(greaterThanEqual(q,size)))continue;
            vec4 value=texelFetch(t30,q,0);
            float dz=abs(exp2(12.*value.a)-1.-old.w);
            if(value.a<=0.||dz>.06+.035*old.w)continue;
            vec2 w=mix(1.-f,f,vec2(d));
            prev+=value.rgb*(w.x*w.y);
            accepted+=w.x*w.y;
        }
        if(accepted>.025) {
            vec3 prior=clamp(prev/accepted,lo-.012,hi+.012);
            color=mix(color,prior,uCardFlags.w*smoothstep(.025,.75,accepted));
        }
    }
    fragColor=vec4(color,raw.a);
}
