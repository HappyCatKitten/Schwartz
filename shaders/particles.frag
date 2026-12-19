in vec2 vOffset;
flat in vec4 vEnergy;
flat in float vDepth;
uniform sampler2D t9;
out vec4 fragColor;
void main(){
    float r2=dot(vOffset,vOffset);
    if(r2>=1.)discard;
    vec2 uv=gl_FragCoord.xy*uSize.zw;
    vec3 p=reconstruct(uv,texture(t9,uv).r);
    float fade=smoothstep(0.,0.19,length(p-uEye.xyz)-vDepth);
    float energy=(1.-r2)*mix(1.-r2,0.7,vEnergy.w);
    fragColor=vec4(vEnergy.xyz*energy*fade,0.);
}
