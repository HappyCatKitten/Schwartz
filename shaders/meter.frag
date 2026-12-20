in vec2 uv;
out vec4 fragColor;
uniform sampler2D t30;

void main() {
    // Stratify the HDR image into 32 by 18 tiles. A fixed sub-cell phase
    // breaks up repeating scenery without temporal noise in a still shot.
    ivec2 size=textureSize(t30,0);
    float index=dot(floor(gl_FragCoord.xy),vec2(1.,32.));
    vec2 phase=fract(vec2(.75487767,.56984029)*index+.5)-.5;
    float sum=0.,count=0.,lo=16.,hi=-16.;
    for(int i=0;i<16;++i) {
        vec2 cell=vec2(float(i&3),float(i>>2))-1.5;
        vec2 p=uv+(cell+phase)/vec2(128.,72.);
        float y=luminance(texelFetch(t30,ivec2(p*vec2(size)),0).rgb);
        // Keep true black borders out of the log sum. A blank tile
        // contributes zero weight to the second pass.
        if(y>=1./65536.) {
            float l=log2(min(y,65536.));
            lo=min(lo,l);
            hi=max(hi,l);
            count+=1.;
            sum+=l;
        }
    }
    // Reject a single specular spike or an unusually dark texel even
    // when the same pattern repeats across the entire frame.
    float mean=count>2.?(sum-lo-hi)/(count-2.):sum/max(1.,count);
    fragColor=vec4(packEV(mean*.5),count/16.,1.);
}
