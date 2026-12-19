in vec2 st;
flat in float style;
// @if flora
uniform sampler2DArray t3;
// @end
void main(){
// @if flora
    if(style==-3. || style==-6.) {
        if(texture(t3,vec3(st,style==-3.?0.:1.),-0.8).a<0.31) discard;
    }
// @end
}
