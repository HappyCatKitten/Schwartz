in vec2 uv;
out vec4 fragColor;
uniform sampler2D t30;
void main() {
    vec2 texel=1./vec2(textureSize(t30,0));
    vec3 result=vec3(0.);
    if(uPass.y<0.5) {
        for(int i=0;i<4;i++){
            vec2 q=vec2(float(i&1),float(i>>1))*2.-1.;
            vec3 c=texture(t30,uv+q*texel).rgb;
            float peak=max(max(c.x,c.y),c.z);
            result+=c*(max(0.,peak-1.11)/max(peak,0.0001))*0.25;
        }
    } else {
        vec2 d=(uPass.y<1.5?vec2(1.,0.):vec2(0.,1.))*texel*1.72;
        result=texture(t30,uv).rgb*0.227027;
        result+=(texture(t30,uv+d*1.3846).rgb+texture(t30,uv-d*1.3846).rgb)*0.316216;
        result+=(texture(t30,uv+d*3.23077).rgb+texture(t30,uv-d*3.23077).rgb)*0.070270;
    }
    fragColor=vec4(result,1.);
}
