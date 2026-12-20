in vec2 uv;
out vec4 fragColor;
uniform sampler2D t46;
uniform sampler2D t30;

void main() {
    // One pixel reads the tile summaries. Each bin stores weight and
    // weighted log luminance. Split samples across adjacent stops so
    // crossing a bin boundary cannot cause a jump in exposure.
    vec4 weights[6],sums[6];
    for(int i=0;i<6;++i)weights[i]=sums[i]=vec4(0.);
    float total=0.;
    for(int i=0;i<576;i+=4) {
        // Fetch four neighbours together. Fixed vector lanes avoid
        // dynamically indexed histogram writes in the inner loop.
        ivec2 origin=ivec2(i&31,i>>5);
        vec4 row[4];
        for(int x=0;x<4;++x)row[x]=texelFetch(t46,origin+ivec2(x,0),0);
        for(int x=0;x<4;++x) {
            ivec2 p=origin+ivec2(x,0);
            vec4 tile=row[x];
            vec2 d=(vec2(p)+.5)/vec2(16.,9.)-1.;
            float weight=tile.b*(1.-.30*dot(d,d));
            float l=2.*unpackEV(tile);
            float index=clamp(l+15.,0.,23.);
            for(int j=0;j<6;++j) {
                vec4 stops=vec4(0.,1.,2.,3.)+float(4*j);
                vec4 w=weight*max(1.-abs(index-stops),0.);
                weights[j]+=w;
                sums[j]+=w*l;
            }
            total+=weight;
        }
    }
    // Average only the central 84% of the weighted distribution.
    float first=.08*total,last=.92*total;
    float cdf=0.,sum=0.;
    for(int i=0;i<24;++i) {
        float w=weights[i/4][i%4];
        float end=cdf+w;
        float keep=max(0.,min(last,end)-max(first,cdf));
        sum+=keep*sums[i/4][i%4]/max(w,1.e-6);
        cdf=end;
    }
    float key=log2(max(uMeter.x,1./65536.));
    float mean=total>=1.?sum/(last-first):key;
    float target=clamp(key-mean,uMeter.y,uMeter.z)*uMeter.w;
    float adapted=target;
    if(uAdapt.w<.5) {
        float previous=unpackEV(texelFetch(t30,ivec2(0),0));
        float rate=target>previous?uAdapt.x:uAdapt.y;
        adapted=mix(previous,target,1.-exp(-rate*uAdapt.z));
    }
    fragColor=vec4(packEV(adapted),packEV(target));
}
