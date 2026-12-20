in vec2 st;
flat in float style;
// @if flora
uniform sampler2DArray t3;
// @end
// @if surfaces
#ifdef SC_SURFACES
uniform sampler2DArray t35;
uniform sampler2D t38;
vec4 recordAt(int i){return texelFetch(t38,ivec2(i&255,i>>8),0);}
#endif
// @end
void main(){
// @if surfaces
#ifdef SC_SURFACES
    if(style>=32.) {
        int i=1+3*(int(style)-32);
        vec4 info=recordAt(i+2);
        if((int(info.x)&1)!=0) {
            vec3 coord=vec3(st*info.zw,recordAt(i).w);
// @if canopy
#ifdef SC_LANDSCAPES
            if((int(info.x)&384)!=0 && uCanopy.w>0.) {
                float a=texture(t35,coord,-.25).a;
                if(canopyCutout(a,info.y,fwidth(a),gl_FragCoord.xy,0.))discard;
            } else
#endif
// @end
            if(texture(t35,coord).a<info.y)discard;
        }
    }
#endif
// @end
// @if flora
    if(style==-3. || style==-6.) {
        if(texture(t3,vec3(st,style==-3.?0.:1.),-0.8).a<0.31) discard;
    }
// @end
}
