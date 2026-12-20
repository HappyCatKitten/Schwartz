in vec2 uv;
out vec4 fragColor;
uniform sampler2D t9;
// @if aerial
// Estimate the sunlit fraction of two separate air columns. Visibility
// uses the real shadow cascades. The scalar column lengths are evaluated
// later with full-resolution depth so silhouettes stay sharp.
vec4 marchAir(vec3 eye,vec3 ray,float distanceToSurface,bool sky) {
    float path=aerialPath(distanceToSurface,sky);
    int steps=uOptions.x>=2.?24:12;
    vec2 accum=vec2(0.),light=vec2(0.);
    float smoothDust=0.,dustMass=0.,through=1.;
    float phase=fract(grain(gl_FragCoord.xy)+uOptions.w*.618034);
    float stepLength=path/float(steps);
    vec2 shift=uAerialWind.xy*uEye.w;
    float invHeight=1./uAerial.w;
    float density=uAir.x*uAerial.x;
    for(int i=0;i<24;i++) {
        if(i>=steps)break;
        // Bias the interval widths toward the near cascade, where thin
        // occluders and individual shafts occupy most of the view.
        float s=(float(i)+phase)/float(steps);
        float t=path*s*(.42+.58*s);
        float width=stepLength*(.42+1.16*s);
        vec3 p=eye+t*ray;
        float altitude=airHeight(p.y);
        vec2 layer=exp(-altitude*invHeight*vec2(.16,1.));
        float vis=sunVisibility(p);
        vec2 q=(p.xz-shift+vec2(.39,-.65)*altitude)/max(4.,uAerial.w*.44);
        float eddy=noise(q)+.48*noise(q*2.9+.05*shift)+.23*noise(q*6.4);
        float dust=max(.07,1.+(eddy-.855)*uAerialWind.z*1.75);
        float mist=uAir.w*exp(-altitude*.43)*smoothstep(.80,1.32,eddy);
        dust+=mist*3.4;
        smoothDust+=layer.y*width;
        layer.y*=dust;
        dustMass+=layer.y*width;
        // Front-to-back attenuation gives close shafts priority. Use
        // the interval midpoint to reduce bias in long, dense columns.
        float loss=exp(-density*width*(.247*layer.x+.55*layer.y*uAerial.y));
        vec2 amount=layer*(width*through*sqrt(loss));
        accum+=amount;
        light+=amount*vis;
        through*=loss;
    }
    vec2 lit=light/max(accum,vec2(.0001));
    float turbulence=dustMass/max(.0001,smoothDust);
    return vec4(clamp(lit,0.,1.),sat(.5*turbulence),log2(1.+path)/13.);
}
// @end
void main() {
    vec3 eye=uEye.xyz;
    vec3 v=viewRay(uv);
    float depth=texture(t9,uv).r;
    float total=length(reconstruct(uv,depth)-eye);
    if(uLake.z>0.5 && v.y< -0.0001 && eye.y>uLake.x) total=min(total,(uLake.x-eye.y)/v.y);
// @if aerial
    if(uAerial.x>0.) {
        bool sky=depth>=.9999999;
// @if water
        if(uLake.z>.5&&v.y<-.0001&&eye.y>uLake.x&&total<4100.)sky=false;
// @end
        fragColor=marchAir(eye,v,total,sky);
        return;
    }
// @end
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
