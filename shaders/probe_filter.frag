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
// @if adaptive_probes
// A receiver can switch between regular and extra probes as it moves.
// Reproject both, with a coarse octahedral normal guarding regular samples.
vec3 adaptiveHistory(vec3 p,vec3 n,vec3 color,vec3 lo,vec3 hi) {
    vec4 old=uPrevious*vec4(p,1.);
    if(uCardFlags.w<=0.||old.w<=.01||any(greaterThanEqual(abs(old.xy),vec2(old.w))))return color;
    vec2 projected=(old.xy*(.5/old.w)+.5)*uSize.xy;
    vec2 grid=(projected-.5)/uCardFlags.z-.5;
    vec2 f=fract(grid);
    float limit=.034+.015*old.w;
    vec3 prev=vec3(0.);
    float accepted=0.;
    for(int i=0;i<4;i++) {
        ivec2 d=ivec2(i&1,i>>1);
        ivec2 q=ivec2(floor(grid))+d;
        if(any(lessThan(q,ivec2(0)))||any(greaterThanEqual(q,ivec2(uAdaptive.xw))))continue;
        vec4 value=texelFetch(t30,q,0);
        float dz=abs(exp2(12.*value.a)-1.-old.w);
        if(value.a<=0.||dz>limit)continue;
        ivec2 slot=extraSlot(q);
        if(slot.x>=0) {
            int code=int(round(texelFetch(t30,slot+ivec2(int(uAdaptive.y),0),0).w*255.));
            vec3 m=unpackNormal(vec2(code%16,code/16)/15.);
            if(dot(n,m)<.80)continue;
        }
        vec2 w=mix(1.-f,f,vec2(d));
        prev+=value.rgb*(w.x*w.y);
        accepted+=w.x*w.y;
    }
    if(accepted<.85) {
        ivec2 tile=ivec2(floor(projected/uCardFlags.z));
        ivec2 slot=extraSlot(tile);
        if(slot.x>=0) {
            vec4 info=texelFetch(t30,slot+ivec2(int(uAdaptive.y),0),0);
            vec4 tap=texelFetch(t30,slot,0);
            float dz=abs(exp2(12.*tap.a)-1.-old.w);
            if(info.x>0. && dz<limit && dot(n,unpackNormal(info.yz))>.86) {
                vec2 centre=vec2(extraPixel(tile,info.x))+.5;
                float drift=distance(projected,centre)/uCardFlags.z;
                float weight=1.-smoothstep(.5,1.,drift);
                prev+=tap.rgb*weight;
                accepted+=weight;
            }
        }
    }
    if(accepted<.025)return color;
    vec3 prior=clamp(prev/accepted,lo-.024,hi+.024);
    return mix(color,prior,uCardFlags.w*smoothstep(.025,.6,accepted));
}

vec4 filterExtra(ivec2 pos) {
    bool isMeta=pos.x>=int(uAdaptive.x+uAdaptive.y);
    ivec2 slot=pos-ivec2(isMeta?int(uAdaptive.y):0,0);
    vec4 raw=texelFetch(t55,slot,0);
    ivec2 cell=extraCell(slot);
    if(cell.x<0)return vec4(0.);
    if(isMeta) {
        vec2 mid=round(texelFetch(t7,min(cell*int(uCardFlags.z)+int(uCardFlags.z)/2,
                                     ivec2(uSize.xy)-1),0).xy*15.);
        float code=dot(mid,vec2(1.,16.))/255.;
        vec2 normal=vec2(0.);
        if(raw.a>0.)normal=texelFetch(t7,extraPixel(cell,raw.a),0).xy;
        return vec4(raw.a,normal,code);
    }
    if(raw.a<=0.)return vec4(0.);
    ivec2 at=extraPixel(cell,raw.a);
    vec3 n=unpackNormal(texelFetch(t7,at,0).xy);
    float depth=texelFetch(t9,at,0).x;
    vec3 p=reconstruct(extraUV(at),depth);
    float z=1./((2.*depth-1.)*uWorld[2].w+uWorld[3].w);
    vec3 sum=raw.rgb,lo=sum,hi=sum;
    float total=1.;
    for(int i=0;i<9;i++) {
        if(i==4)continue;
        ivec2 neighbor=cell+ivec2(i%3,i/3)-1;
        ivec2 tap=extraSlot(neighbor);
        if(tap.x<0)continue;
        vec4 v=texelFetch(t55,tap,0);
        if(v.a<=0.)continue;
        ivec2 pixel=extraPixel(neighbor,v.a);
        vec3 m=unpackNormal(texelFetch(t7,pixel,0).xy);
        vec3 delta=reconstruct(extraUV(pixel),texelFetch(t9,pixel,0).x)-p;
        vec2 radius=vec2(pixel-at)/uCardFlags.z;
        float weight=probeAgreement(n,m,delta,z)*.84/(1.+.55*dot(radius,radius));
        if(weight<.019)continue;
        sum+=v.rgb*weight;
        total+=weight;
        lo=min(lo,v.rgb);hi=max(hi,v.rgb);
    }
    vec3 color=adaptiveHistory(p,n,sum/total,lo,hi);
    return vec4(color,log2(1.+z)/12.);
}
// @end
void main() {
    ivec2 pos=ivec2(gl_FragCoord.xy);
// @if adaptive_probes
    if(pos.x>=int(uAdaptive.x)){fragColor=filterExtra(pos);return;}
    ivec2 size=ivec2(uAdaptive.xw);
// @else
    ivec2 size=textureSize(t55,0);
// @end
    vec4 raw=texelFetch(t55,pos,0);
    if(raw.a==0.) {fragColor=raw;return;}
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
// @if adaptive_probes
        if(uAdaptive.y>0.) {
            float mismatch=max(abs(dot(n,delta)),abs(dot(m,delta)));
            weight*=1.-smoothstep(.026+.008*z,.11+.024*z,mismatch);
        }
// @end
        weight*=.84/(1.+.55*dot(vec2(d),vec2(d)));
        if(weight<.019)continue;
        sum+=v.rgb*weight;
        total+=weight;
        lo=min(lo,v.rgb);hi=max(hi,v.rgb);
    }
    vec3 color=sum/total;
// @if adaptive_probes
    if(uAdaptive.y>0.){fragColor=vec4(adaptiveHistory(p,n,color,lo,hi),raw.a);return;}
// @end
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
