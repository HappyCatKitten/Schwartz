// Geometry surface detail is evaluated in the mesh's own space. The
// derivatives come from outside material branches and follow the moving car.
in vec3 coatPos;
in vec3 coatNormal;
vec2 coatPlane(vec3 v,int axis){
    if(axis==0) return v.zy;
    if(axis==1) return v.xz;
    return v.xy;
}
vec3 beadSlope(vec2 p,float size,float wet,bool glass) {
    vec2 grid=p*size;
    vec2 cell=floor(grid);
    float seed=hash(cell+7.61);
    vec2 q=fract(grid)-.5+.502*(vec2(hash(cell),hash(cell+31.7))-.5);
    float radius=.073+.17*sq(seed);
    q.y*=glass?.66+.33*seed:.94;
    float d=length(q)/radius;
    float weight=(1.-smoothstep(.64,1.18,d))*smoothstep(.33-wet*.25,.45-wet*.27,seed);
    // A longer film behind some beads on tilted glass.
    float tail=glass?smoothstep(.86,.99,seed)*(1.-smoothstep(.01,.048,abs(q.x)))*
        smoothstep(.015,.16,q.y)*(1.-smoothstep(.19,.35,q.y)):0.;
    return vec3(q*(weight/radius)+vec2(q.x*19.*tail,0.),max(tail,weight));
}
void coatSurface(bool glass,vec3 dx,vec3 dy,vec3 localX,vec3 localY,
                inout vec3 n,inout vec3 base,inout float rough,inout float metal){
    vec3 w=abs(coatNormal);
    int axis=w.x>max(w.y,w.z)?0:(w.y>w.z?1:2);
    vec2 p=coatPlane(coatPos,axis);
    vec2 du=coatPlane(localX,axis),dv=coatPlane(localY,axis);
    float pixel=max(length(du),length(dv));
    float detail=1.-smoothstep(.004,.038,pixel);
    float flake=(noise(p*337.)+noise(p*594.)-1.)*detail;
    float peel=noise(p*73.)-.5;
    float fine=glass?0.:flake;
    base*=1.+.087*fine;
    float wet=0.;
// @if weather
    wet=uWeather.y*(.69+.31*uWeather.x);
// @end
    vec3 drop=vec3(0.);
    if(wet>.01 && detail>.01){
        drop=beadSlope(p,glass?30.:34.,wet,glass);
        drop+=beadSlope(p+vec2(.31,7.23),67.,wet,glass)*.66;
        drop*=wet*detail*(glass?1.:.88);
    }
    vec2 slope=drop.xy*(glass?.247:.158);
    slope+=vec2(peel,fine)*(glass?.002:.014)*detail;
    float det=du.x*dv.y-du.y*dv.x;
    vec3 u=unit(dx*dv.y-dy*du.y)*sign(det);
    vec3 v=unit(dy*du.x-dx*dv.x)*sign(det);
    n=unit(n+u*slope.x+v*slope.y);
    rough=clamp(rough*(1.-.26*wet)+fine*.038-.03*drop.z,.065,.66);
    // Differing surface coverage changes dielectric highlights on droplets.
    metal=mix(metal,0.,min(.8,drop.z));
    if(glass)base*=.74+.13*noise(p*1.7);
}
