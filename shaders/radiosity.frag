// Jacobi update at one sample per card. L[n+1] is the hemispherical
// integral of reflected direct light plus reflected L[n]. The fixed
// cosine distribution already accounts for cos(theta) / pi.
out vec4 fragColor;
void main(){
    ivec2 card=ivec2(gl_FragCoord.xy);
    int id=card.x+512*card.y;
    fragColor=vec4(0.);
    if(id>=int(uCardShape.w))return;
    ivec4 meta=ivec4(texelFetch(t50,card,0)*255.+.5);
// @if layered_cards
    meta.w&=3;
// @end
    vec3 n=vec3(0.),center=vec3(0.),color=vec3(0.);
    float weight=0.;
    for(int i=0;i<4;i++){
        ivec2 q=ivec2(i&1,i>>1);
        vec4 albedo=texelFetch(t51,card*2+q,0);
        if(albedo.a<=0.)continue;
        vec4 normal=texelFetch(t52,card*2+q,0);
        n+=unpackNormal(normal.xy)*normal.b;
        center+=unpackAxes((vec2(q)+.5)*.5,(255.*albedo.a-1.)/254.,meta.w)*normal.b;
        color+=albedo.rgb*albedo.rgb*normal.b;
        weight+=normal.b;
    }
    if(weight<=0.||dot(n,n)<.0625*weight*weight)return;
    vec3 reflectance=min(color/weight,vec3(.98));
    if(max(reflectance.r,max(reflectance.g,reflectance.b))<.001)return;
    vec3 p=uCardOrigin.xyz+(vec3(meta.xyz)+center/weight)/uCardOrigin.w;
    n=normalize(n);
    vec3 t=normalize(cross(abs(n.y)>.94?vec3(1,0,0):vec3(0,1,0),n));
    vec3 b=cross(n,t);
    // Keep sample directions stable on camera cuts and across iterations.
    uint seed=uint(id)*747796405u+2891336453u;
    float turn=float((seed^(seed>>16))&65535u)*(1./65536.);
    int rays=int(uCardBounce.y);
    int broad=rays;
// @if card_guides
    vec3 origin=p+n*(.19/uCardOrigin.w);
    GuideWeights weights=guideWeights(origin,n);
    float threshold=.0001+.01*uSunColor.w+.001*uSun.w;
    float confidence=smoothstep(0.,threshold,weights.total*uCardLo.w);
    int aimed=confidence>fract(turn*13.217)?rays/3:0;
    broad-=aimed;
    float jitter=float(seed>>16)*(1./65536.);
// @end
    vec3 sum=vec3(0.);
    for(int i=0;i<20;i++){
        if(i>=rays)break;
        vec3 ray;
// @if card_guides
        if(i>=broad){
            float j=float(i-broad);
            vec2 uv=fract(vec2(turn,jitter)+vec2(.75487766,.56984029)*j);
            ray=guideSample(origin,weights,(j+jitter)/float(aimed),uv);
            if(dot(n,ray)<=0.)continue;
        }else
// @end
        {
            float r=(float(i)+.5)/float(broad);
            float a=TAU*fract(turn+float(i)*.61803398875);
            ray=n*sqrt(1.-r)+(t*cos(a)+b*sin(a))*sqrt(r);
        }
        float distanceHit;
        vec4 hit=traceSurface(p,n,ray,26.,0.,true,distanceHit);
        float w=hit.a;
// @if card_guides
        if(aimed>0 && w>0.){
            float cosine=max(0.,dot(n,ray))/PI;
            float density=float(broad)*cosine+float(aimed)*guidePdf(origin,ray,weights);
            w*=float(rays)*cosine/max(1e-8,density);
        }
// @end
        sum+=hit.rgb*w;
    }
    // Shared-exponent RGB avoids clipping radiance or losing dim bounces
    // on devices with only renderable RGBA8 textures.
    vec3 L=reflectance*(sum/float(rays));
    float e=ceil(log2(max(.0000152587890625,max(L.r,max(L.g,L.b)))));
    fragColor=vec4(L*exp2(-e),(e+32.)/255.);
}
