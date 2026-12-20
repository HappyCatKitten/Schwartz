// Reusable view-independent outgoing radiance. Only the light's affected
// portion is recomputed after an edit, with no camera-dependent depth maps.
uniform sampler2D t53;
out vec4 fragColor;

void main() {
    ivec2 tap=ivec2(gl_FragCoord.xy);
    ivec2 card=tap>>1;
    if(card.x+512*card.y>=int(uCardShape.w)) {fragColor=vec4(0.);return;}
    vec4 albedo=texelFetch(t51,tap,0);
    if(albedo.a==0.) {fragColor=vec4(0.);return;}
    ivec4 meta=ivec4(texelFetch(t50,card,0)*255.+.5);
    vec3 local=unpackAxes((vec2(tap&ivec2(1))+.5)*.5,(albedo.a*255.-1.)/254.,meta.w);
    vec3 grid=vec3(meta.xyz)+local;
    vec3 p=grid/uCardOrigin.w+uCardOrigin.xyz;
    if(any(lessThan(p,uCardLo.xyz)) || any(greaterThan(p,uCardHi.xyz)))discard;
    vec4 normal=texelFetch(t52,tap,0);
    vec3 n=unpackNormal(normal.xy);
    vec3 reflected=(albedo.rgb*albedo.rgb)*cardIrradiance(grid,p,n);
    vec3 emission=(exp2(8.*texelFetch(t53,tap,0).rgb)-1.)*uCardLo.w;
    fragColor=vec4(log2(1.+min(emission+reflected,vec3(255.)))*.125,normal.b);
}
