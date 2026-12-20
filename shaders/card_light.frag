// Reusable view-independent outgoing radiance. Only the light's affected
// portion is recomputed after an edit, with no camera-dependent depth maps.
uniform sampler2D t53;
out vec4 fragColor;

// Optional SCCARDS1 residual, matched by radiance/card_energy.rs.
// Alpha 0 uses the original RGB. Codes 251–255 remain reserved.
vec3 cardEmission(vec4 v) {
    int n=int(v.a*255.+.5)-1;
    if(n<0||n>=250)return exp2(8.*v.rgb)-1.;
    vec3 code=floor(255.*v.rgb+.5);
    vec3 digit=vec3((ivec3(n)/ivec3(1,5,25))%5);
    vec3 d=digit-2.;
    vec3 bias=n>=125?clamp(d,-1.,1.):vec3(0.);
    vec3 low=digit*digit*digit*(n>=125?.0015625:.00625);
    vec3 fine=mix(low,code+.1*(2.*d-bias),greaterThan(code,vec3(0.)));
    return exp2(min(fine,vec3(255.))*(8./255.))-1.;
}

void main() {
    ivec2 tap=ivec2(gl_FragCoord.xy);
    ivec2 card=tap>>1;
    if(card.x+512*card.y>=int(uCardShape.w)) {fragColor=vec4(0.);return;}
    vec4 albedo=texelFetch(t51,tap,0);
    if(albedo.a==0.) {fragColor=vec4(0.);return;}
    ivec4 meta=ivec4(texelFetch(t50,card,0)*255.+.5);
// @if layered_cards
    meta.w&=3;
// @end
    vec3 local=unpackAxes((vec2(tap&ivec2(1))+.5)*.5,(albedo.a*255.-1.)/254.,meta.w);
    vec3 grid=vec3(meta.xyz)+local;
    vec3 p=grid/uCardOrigin.w+uCardOrigin.xyz;
    if(any(lessThan(p,uCardLo.xyz)) || any(greaterThan(p,uCardHi.xyz)))discard;
    vec4 normal=texelFetch(t52,tap,0);
    vec3 n=unpackNormal(normal.xy);
    vec3 reflected=(albedo.rgb*albedo.rgb)*cardIrradiance(grid,p,n);
    vec3 emission=cardEmission(texelFetch(t53,tap,0))*uCardLo.w;
    fragColor=encodeCardLight(clamp(emission+reflected,vec3(0.),vec3(255.)));
}
