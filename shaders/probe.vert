layout(location=0) in vec3 position;
layout(location=1) in vec3 normal;
layout(location=3) in vec4 tintStyle;
layout(location=4) in vec4 row0;
layout(location=5) in vec4 row1;
layout(location=6) in vec4 row2;
layout(location=7) in vec4 tintId;
layout(location=8) in vec4 params;
out vec3 localPosition;
out vec3 localNormal;
out vec3 color;
flat out float glow;
void main(){
    vec4 p=vec4(position,1.);
    vec3 wp=vec3(dot(row0,p),dot(row1,p),dot(row2,p));
    mat3 co=mat3(cross(row1.xyz,row2.xyz),cross(row2.xyz,row0.xyz),cross(row0.xyz,row1.xyz));
    localNormal=unit(normal*co);
    float style=tintStyle.w;
    color=tintStyle.rgb*((style==0.||style==4.||style==6.||style==8.)?tintId.rgb:vec3(1));
    glow=(style==0.||style==3.||style==4.)?params.z:0.;
    int face=int(uPass.x);
    vec4 eye=uProbeFaces[face];
    vec3 d=wp-eye.xyz;
    localPosition=d;
    vec3 q;
    if(face<2) q=face==0?d.zyx:vec3(-d.z,d.y,-d.x);
    else if(face<4) q=face==2?d.xzy:vec3(d.x,-d.z,-d.y);
    else q=face==4?vec3(-d.x,d.y,d.z):vec3(d.xy,-d.z);
    // Matches the overscanned perspective in face_matrix, near .05 far 64.
    gl_Position=vec4(eye.w*q.xy,(64.05*q.z-6.4)/63.95,q.z);
}
