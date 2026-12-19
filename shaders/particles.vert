// Camera-relative pollen and ballistic water droplets are generated in the
// vertex stage. The CPU sends only water impacts, never individual sprites.
out vec2 vOffset;
flat out vec4 vEnergy;
flat out float vDepth;
void main(){
    int id=gl_VertexID/6;
    int k=gl_VertexID%6;
    vec2 corner=vec2(k==0||k==3||k==5?-1.:1.,k==0||k==1||k==3?-1.:1.);
    float seed=float(id)+0.33;
    vec3 rnd=vec3(hash(vec2(seed,1.)),hash(vec2(seed,4.)),hash(vec2(seed,9.)));
    float radius;
    vec3 p;
// @if weather
    if(uLake.z>1.5 && float(id)<uPass.y){
        // A camera-centred tile of drops. Each streak spans a 1/78 s
        // exposure, with near and far endpoints projected independently.
        vec3 span=vec3(19.,12.,19.);
        vec3 wind=vec3(.62*uSky.z,-7.3-rnd.z*3.,.18*uSky.z);
        vec3 off=mod(rnd*span+wind*uEye.w-uEye.xyz+span*.5,span)-span*.5;
        float fade=(1.-smoothstep(.31,.50,length(off/span)))*
            smoothstep(.44,2.4,length(off))*smoothstep(uLake.x,uLake.x+.16,off.y+uEye.y);
        vec4 head=uClip*vec4(uEye.xyz+off,1.);
        vec4 tail=uClip*vec4(uEye.xyz+off-wind*(.011+.008*rnd.y),1.);
        float intensity=fade*(.103+.58*pow(rnd.x,4.));
        vEnergy=vec4(vec3(.62,.86,1.)*intensity,0.);
        vDepth=length(off);
        vOffset=corner;
        if(head.w<.14||tail.w<.14||intensity<.001){
            gl_Position=vec4(3.,3.,1.,1.);
        }else{
            vec2 dir=(head.xy/head.w-tail.xy/tail.w)*uSize.xy;
            vec2 normal=vec2(-dir.y,dir.x)/max(.001,length(dir));
            vec4 endpoint=corner.y>0.?head:tail;
            endpoint.xy+=normal*corner.x*max(1.85,4./head.w)*endpoint.w*uSize.zw;
            gl_Position=endpoint;
        }
        return;
    }
// @end
    if(float(id)<uPass.y){
        // A periodic volume fixed in world coordinates with a faded boundary.
        vec3 span=vec3(19.,11.,19.);
        float t=uEye.w*0.52;
        vec3 drift=vec3(0.63*t+0.38*sin(seed+t),0.51*sin(seed*1.7+t),0.32*cos(seed+1.23*t));
        vec3 diff=mod(rnd*span+drift*uSky.z-uEye.xyz+span*0.5,span)-span*0.5;
        p=diff+uEye.xyz;
        float fade=1.-smoothstep(0.28,0.50,length(diff/span));
        float d=length(diff);
        float glint=pow(sat(dot(unit(diff),uSun.xyz)),4.);
        float visible=fade*smoothstep(0.7,1.6,d)*smoothstep(0.03,0.24,sat(uSun.y));
        if(uLake.z>0.5 && p.y<uLake.x)visible=0.;
        float lum=(0.16+1.2*glint)*visible*(0.29+0.69*rnd.z)*uWater.w;
        vEnergy=vec4((0.82*uSunColor.rgb+vec3(0.24,0.15,0.04))*lum,0.);
        radius=0.005+0.006*rnd.x;
    }else{
        int index=(id-int(uPass.y))/28;
        vec4 hit=uSplashes[index];
        float age=hit.z;
        float a=rnd.x*TAU;
        float speed=sqrt(hit.w);
        float travel=age*(0.32+1.72*rnd.y)*speed;
        float h=age*((1.5+3.4*rnd.z)*speed-6.5*age);
        p=vec3(hit.x+cos(a)*travel,uLake.x+0.029+h,hit.y+sin(a)*travel);
        radius=(0.019+0.025*rnd.z)*speed;
        vEnergy=vec4(vec3(0.59,0.84,1.)*smoothstep(-0.02,0.065,h)*(1.12+0.62*rnd.x),1.);
    }
    vec4 projected=uClip*vec4(p,1.);
    vDepth=length(p-uEye.xyz);
    if(projected.w<=0.01 || dot(vEnergy.rgb,vec3(1.))<0.005){
        gl_Position=vec4(3.,3.,1.,1.);
    } else {
        vec2 halfsize=vec2(radius)*uSize.y/max(0.6,projected.w);
        halfsize=clamp(halfsize,vec2(0.9),vec2(6.5,7.5));
        if(vEnergy.w>0.5)halfsize.y*=1.45;
        projected.xy+=corner*halfsize*2.*uSize.zw*projected.w;
        gl_Position=projected;
    }
    vOffset=corner;
}
