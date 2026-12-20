// Inspect light before the film grade and particles. Pink marks visible
// surfaces missing from the static capture, including transparent geometry
// skipped by the cooker. Objects outside the volume are dark violet.
in vec2 uv;
out vec4 fragColor;
uniform sampler2D t9;
uniform sampler2D t30;
uniform sampler2D t54;
// @if reflections
uniform sampler2D t58;
// @end
vec3 displayLight(vec3 light) {
    return light/(.36+light);
}
void main() {
    float depth=texture(t9,uv).r;
    vec3 p=reconstruct(uv,depth);
    float path=length(p-uEye.xyz);
    fragColor=vec4(.002,.003,.006,log2(1.+path)/13.);
    if(depth>=.999999)return;
    if(uCardHi.w<1.5) {
        vec2 st=(uv*uSize.xy-.5)/(uCardFlags.z*vec2(textureSize(t30,0)));
// @if adaptive_probes
        if(uAdaptive.y>0.) {
            st.x=min(st.x,(uAdaptive.x-.5)/float(textureSize(t30,0).x));
            ivec2 cell=ivec2(floor(uv*uSize.xy/uCardFlags.z));
            ivec2 slot=extraSlot(cell);
            if(slot.x>=0) {
                vec4 info=texelFetch(t30,slot+ivec2(int(uAdaptive.y),0),0);
                if(info.x>0. && all(equal(ivec2(gl_FragCoord.xy),extraPixel(cell,info.x)))) {
                    fragColor.rgb=vec3(1.,.72,.1);return;
                }
            }
        }
// @end
        vec4 tap=texture(t30,st);
        fragColor.rgb=displayLight(exp2(tap.rgb*4.)-1.);
        return;
    }
// @if reflections
    if(uCardHi.w<2.5) {
        vec4 lit=texture(t58,uv);
        fragColor.rgb=displayLight((exp2(lit.rgb*6.)-1.)*lit.a);
        return;
    }
// @end
    vec3 grid=(p-uCardOrigin.xyz)*uCardOrigin.w;
    if(!insideField(grid)) {fragColor.rgb=vec3(.024,.014,.042);return;}
    ivec4 record=gridRecord(ivec3(grid));
    fragColor.rgb=uCardHi.w<3.5?vec3(.9,.008,.28):vec3(.001);
    if(record.w!=0)return;
    vec3 local=fract(grid);
// @if layered_cards
    ivec3 best=pointCard(record,local,normalize(uEye.xyz-p),false);
    ivec2 card=best.xy;
    int axis=best.z;
// @else
    ivec2 card=gridCard(record);
    int axis=int(texelFetch(t50,card,0).w*255.+.5);
// @end
    vec2 st=cardUV(local,axis);
    ivec2 quadrant=ivec2(step(vec2(.5),st));
    ivec2 texel=2*card+quadrant;
    vec4 lit=texelFetch(t54,texel,0);
    if(lit.a==0.)return;
    if(uCardHi.w>3.5) {
        fragColor.rgb=displayLight(decodeCardLight(lit));
        return;
    }
    vec4 surface=texelFetch(t52,texel,0);
    if(surface.b<=0.)return;
    vec3 normal=unpackNormal(surface.xy);
    float height=(255.*texelFetch(t51,texel,0).a-1.)/254.;
    vec3 centre=unpackAxes((vec2(quadrant)+.5)*.5,height,axis);
    if(abs(dot(normal,centre-local))>.17)return;
    vec3 axes=axis==0?vec3(.8,.33,.06):axis==1?vec3(.08,.74,.38):vec3(.04,.3,.85);
    float margin=min(min(st.x,st.y),min(1.-st.x,1.-st.y));
    fragColor.rgb=axes*(.38+.62*surface.b)*(.52+.48*smoothstep(.0,.04,margin));
}
