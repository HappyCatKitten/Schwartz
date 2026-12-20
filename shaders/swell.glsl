// Match src/swell.rs. Each component of a vec2 is one wave train.
struct Trains {
    vec2 dx,dz,k,a,h,phase;
    float alignment,strain;
};
Trains swellTrains(){
    Trains w;
    vec2 angles=vec2(uSwell.xy&65535u)*(2.*PI/65536.);
    w.phase=vec2(uSwell.xy>>16u)*(2.*PI/65536.);
    w.dx=cos(angles);
    w.dz=sin(angles);
    w.k=(2.*PI*50.)/max(vec2(1.),vec2(uSwell.zw&8191u));
    w.a=vec2((uSwell.zw>>13u)&4095u)*.001;
    w.h=w.a*vec2(uSwell.zw>>25u)*.01;
    w.alignment=w.dx.x*w.dx.y+w.dz.x*w.dz.y;
    w.strain=dot(w.h,w.k);
    return w;
}
vec2 trainPhase(Trains w,vec2 p){
    vec2 local=p-uEye.xz;
    return w.phase+w.k*(w.dx*local.x+w.dz*local.y);
}
// Horizontal inversion in phase space. For mild swell, one fixed-point
// correction recovers submillimetre vertical accuracy. Steeper waves use
// Newton's method on the coupled phases to retain the sharp crest.
vec2 particlePhase(Trains w,vec2 theta) {
    vec2 run=w.h*cos(theta);
    vec2 x=theta-w.k*(run+w.alignment*run.yx);
    if(w.strain>.066){
        for(int i=0;i<2;++i){
            run=w.h*cos(x);
            vec2 e=x-theta+w.k*(run+w.alignment*run.yx);
            vec2 factor=w.h*sin(x);
            vec2 diag=1.-w.k*factor;
            vec2 off=w.alignment*w.k*factor.yx;
            x-=(diag.yx*e+off*e.yx)/(diag.x*diag.y-off.x*off.y);
            if(w.strain<.21)break;
        }
    }
    return x;
}

// Trace the nearest visible fold, even when a trough is below sea level
// or a crest rises above the camera. March from the amplitude envelope
// with a curvature-limited step, then bracket the hit before refinement.
float swellHit(vec3 ray,float bed){
    if(uLake.w<-.5)return bed;
    Trains w=swellTrains();
    float y=uEye.y-uLake.x;
    float peak=w.a.x+w.a.y;
    if(ray.y>=0.&&y>=peak)return bed;
    float waterline=ray.y<-.00001&&y>0.?min(bed,y/-ray.y):bed;
    if(peak<=.00001)return waterline;
    float start=y>peak?(y-peak)/-ray.y:0.;
    if(start>=bed)return bed;
    if(start>=980.)return waterline;
    float limit=min(980.,bed);
    if(ray.y>.00001)limit=min(limit,(peak-y)/ray.y);
    vec2 rate=w.k*(w.dx*ray.x+w.dz*ray.z);
    vec2 phase=w.phase;
    float accel=dot(w.a,rate*rate)*(1.+2.*w.strain)+.00003;
    float floorStep=.022/max(max(abs(rate.x),abs(rate.y)),.08);
    float t=start;
    float last=t,error=0.;
    for(int i=0;i<20;++i){
        vec2 angle=particlePhase(w,phase+rate*t);
        float fade=1.-smoothstep(230.,980.,t);
        float above=y+t*ray.y-dot(w.a,sin(angle))*fade;
        if(above<=.00016){
            if(above>=0.||i==0)return min(bed,max(t,.002));
            float lo=last,hi=t;
            for(int j=0;j<3;++j){
                float at=mix(lo,hi,clamp(error/(error-above),.05,.95));
                vec2 theta=particlePhase(w,phase+rate*at);
                float diff=y+at*ray.y-dot(w.a,sin(theta))*(1.-smoothstep(230.,980.,at));
                if(diff>=0.){lo=at;error=diff;}
                else {hi=at;above=diff;}
            }
            return min(bed,max(.002,mix(lo,hi,error/(error-above))));
        }
        if(t>=limit)return waterline;
        last=t;
        error=above;
        float v=ray.y-dot(w.a*cos(angle),rate)*fade;
        float root=sqrt(v*v+2.*accel*above);
        float stepSize=v<0.?2.*above/(root-v):(root+v)/accel;
        t=min(limit,t+max(floorStep,1.08*stepSize));
    }
    return waterline;
}
