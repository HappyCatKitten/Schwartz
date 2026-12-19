// Six HDR faces in one ordinary texture. The 2-pixel overscan keeps the
// bilinear footprint inside the current face across every cube edge.
uniform sampler2D t31;
int probeFace(vec3 d){
    vec3 a=abs(d);
    if(a.x>=max(a.y,a.z))return d.x>0.?0:1;
    if(a.y>=a.z)return d.y>0.?2:3;
    return d.z>0.?4:5;
}
vec2 probeUv(vec3 d,int face){
    vec2 p;
    if(face<2)p=vec2(face==0?d.z:-d.z,d.y)/abs(d.x);
    else if(face<4)p=vec2(d.x,face==2?d.z:-d.z)/abs(d.y);
    else p=vec2(face==4?-d.x:d.x,d.y)/abs(d.z);
    vec2 cell=vec2(float(face%3),float(face/3));
    return (cell+.5+.5*p*uProbeFaces[face].w)/vec2(3,2);
}
vec3 unpackProbe(vec4 a,vec3 sky){
    return mix(sky,exp2(4.*a.rgb)-1.,smoothstep(.0,.012,a.a));
}
vec3 localReflection(vec3 sky,vec3 p,vec3 ray,float roughness){
    float influence=(1.-smoothstep(3.,7.,distance(uProbe.xyz,p)))*(1.-smoothstep(.32,.54,roughness));
    if(influence<.001)return sky;
    // Refine a first intersection with the measured radial hit distance.
    // Avoid pulling a near-ground hit onto the opposite side of the cube.
    vec3 d=ray*10.+(p-uProbe.xyz);
    int f=probeFace(d);
    vec4 read0=textureLod(t31,probeUv(d,f),0.);
    float radius=read0.a>.005?max(3.,64.*read0.a):36.;
    vec3 delta=p-uProbeFaces[f].xyz;
    float along=dot(delta,ray);
    float t=max(1.,sqrt(max(1.,radius*radius-dot(delta,delta)+along*along))-along);
    d=delta+ray*t;
    f=probeFace(d);
    vec2 uv=probeUv(d,f);
    vec2 stepSize=(.38+min(1.05,roughness*roughness*19.))/(vec2(3,2)*uProbe.w);
    vec3 c=.40*unpackProbe(textureLod(t31,uv,0.),sky);
    c+=.15*unpackProbe(textureLod(t31,uv+vec2(stepSize.x,0),0.),sky);
    c+=.15*unpackProbe(textureLod(t31,uv-vec2(stepSize.x,0),0.),sky);
    c+=.15*unpackProbe(textureLod(t31,uv+vec2(0,stepSize.y),0.),sky);
    c+=.15*unpackProbe(textureLod(t31,uv-vec2(0,stepSize.y),0.),sky);
    return mix(sky,c*1.18+sky*.12,influence);
}
