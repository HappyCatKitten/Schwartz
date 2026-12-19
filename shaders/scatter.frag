in vec2 uv;
out vec4 fragColor;
uniform sampler2D t9;
void main() {
    vec3 eye=uEye.xyz;
    vec3 v=viewRay(uv);
    float depth=texture(t9,uv).r;
    float total=length(reconstruct(uv,depth)-eye);
    if(uLake.z>0.5 && v.y< -0.0001 && eye.y>uLake.x) total=min(total,(uLake.x-eye.y)/v.y);
    total=min(145.,total);
    float r=fract(grain(gl_FragCoord.xy)+uOptions.w*0.75488);
    int steps=uOptions.x>=2.?18:10;
    float stepSize=total/float(steps);
    float illum=0.,mist=0.,attenuation=1.;
    for(int i=0;i<18;i++) {
        if(i>=steps)break;
        float t=stepSize*(float(i)+r);
        vec3 p=eye+v*t;
        float a=sunVisibility(p);
        float h=max(0.,p.y-uLake.x);
        float localFog=0.;
        if(uAir.w>0. && h<14.) {
            vec2 q=p.xz*0.066+vec2(-0.013,0.003)*uEye.w*uSky.z;
            float cloud=noise(q)+0.44*noise(q*3.8)+0.24*noise(q*9.1);
            localFog=exp(-0.39*h)*smoothstep(0.74,1.33,cloud)*uAir.w;
        }
        float rho=uAir.x*exp(-h/22.)+localFog*0.061;
        float amount=1.-exp(-rho*stepSize);
        illum+=a*amount*attenuation;
        mist+=localFog*0.067*stepSize*attenuation;
        attenuation*=1.-amount;
    }
    float mu=dot(v,uSun.xyz);
    float g=0.69;
    float phase=(1.-g*g)/(4.*PI*pow(1.+g*g-2.*g*mu,1.5));
    vec3 light=solar()*(phase+0.026)*illum*uEffects.z;
    fragColor=vec4(light,sat(mist));
}
