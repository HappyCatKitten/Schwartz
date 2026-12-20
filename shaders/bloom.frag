in vec2 uv;
out vec4 fragColor;
uniform sampler2D t30;
void main() {
    vec2 texel=1./vec2(textureSize(t30,0));
    vec3 result=vec3(0.);
    if(uPass.y<.5) {
        for(int i=0;i<4;i++) {
            vec2 q=vec2(float(i&1),float(i>>1))*2.-1.;
            vec3 c=max(vec3(0.),texture(t30,uv+q*texel).rgb);
            float peak=max(max(c.x,c.y),c.z);
            // Quadratic knee around the scene-linear glare threshold.
            // One common gain preserves the source's colour.
            float knee=clamp(peak-1.11+.42,0.,.84);
            float energy=max(peak-1.11,knee*knee/1.68);
            result+=c*(.25*energy/max(peak,.0001));
        }
    } else {
        vec2 d=(uPass.y<1.5?vec2(1.,0.):vec2(0.,1.))*texel;
        // Exact adjacent pairs from a normalized 17-tap Gaussian at
        // quarter resolution. Hardware linear filtering supplies each
        // pair with one lookup, leaving no holes in the kernel.
        const vec2 pairs[4]=vec2[4](
            vec2(1.451629,.245817),vec2(3.388677,.131413),
            vec2(5.329232,.042538),vec2(7.274791,.008328));
        result=texture(t30,uv).rgb*.143808;
        for(int i=0;i<4;i++) {
            vec2 offset=d*pairs[i].x;
            result+=(texture(t30,uv+offset).rgb+texture(t30,uv-offset).rgb)*pairs[i].y;
        }
    }
    fragColor=vec4(result,1.);
}
