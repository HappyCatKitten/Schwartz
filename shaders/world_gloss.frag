// Trace glossy fallback at half resolution. The final pass prefers the
// higher-frequency screen ray when it finds a reliable visible hit.
in vec2 uv;
out vec4 fragColor;
uniform sampler2D t7;
uniform sampler2D t9;
void main(){
    fragColor=vec4(0.);
    vec4 m=textureLod(t7,uv,0.);
    float limit=mix(.37,.54,sat(m.a*1.4));
    if(m.b>=limit)return;
    float depth=textureLod(t9,uv,0.).r;
    if(depth>=.999999)return;
    vec3 p=reconstruct(uv,depth);
    vec3 n=unpackNormal(m.xy);
    vec3 sight=unit(p-uEye.xyz);
    if(dot(sight,n)>-.025)return;
    float distanceHit;
    vec3 reflected=reflect(sight,n);
    vec4 hit=traceSurface(p,n,reflected,42.,m.b*m.b,false,distanceHit);
    if(hit.a<=0.)return;
    // A broad cone subtends more than one low-resolution patch. Hand the
    // unresolved portion back to the prefiltered environment.
    float coneSize=(m.b*m.b)*uCardOrigin.w*distanceHit;
    float weight=hit.a*(1.-smoothstep(.16,limit,m.b))*(1.-smoothstep(24.,42.,distanceHit));
    weight*=1.-.86*smoothstep(.35,2.4,coneSize);
    fragColor=vec4(log2(1.+min(hit.rgb,vec3(63.)))/6.,weight);
}
