// Alpha byte 1 is reserved between unbaked and lightmap records.
vec3 layerBasis(vec3 n) {
    return unit(cross(abs(n.z)>.92?vec3(0,1,0):vec3(0,0,1),n));
}
vec3 layerTangent(vec3 n,vec3 candidate) {
    vec3 t=candidate-n*dot(n,candidate);
    if(dot(t,t)<1.e-14) return layerBasis(n);
    return normalize(t);
}
vec4 encodeLayer(vec3 n,vec3 tangent,vec4 optics,float water,float variance) {
    float wet=sat(water);
    float coat=wet+(1.-wet)*sat(optics.x);
    uint amount=uint(31.*coat+.5);
    uint stretch=uint(31.*sat(abs(optics.z))+.5);
    if(amount+stretch==0u)return vec4(0.);
    float ratio=wet/max(coat,1.e-6);
    float r=clamp(optics.y,.10,1.);
    float width=sqrt(sqrt(min(1.,mix(r*r*r*r,.00020736,ratio)+variance)));
    uint code=amount|(uint(width*31.+.5)<<5u)|(stretch<<10u)|(uint(ratio*3.+.5)<<15u);
    if(stretch>0u) {
        // Quantize before the axis switch so lighting selects the same basis.
        vec3 q=unpackNormal(floor(packNormal(n)*255.+.5)/255.);
        vec3 x=layerBasis(q),t=layerTangent(q,tangent);
        float turn=atan(dot(t,cross(q,x)),dot(t,x))/PI+fract(optics.w)+(optics.z<0.?.5:0.);
        code|=(uint(fract(turn)*128.+.5)&127u)<<17u;
    }
    return vec4(vec3(uvec3(code,code>>8u,code>>16u)&uvec3(255u)),1.)/255.;
}
// @if material_graph
vec4 graphLayer(vec4 optics,float water,float dirt,vec3 pigment,vec2 detail,float spread,
        vec3 dx,vec3 dy,vec2 ux,vec2 uy,inout vec3 n,inout vec3 base,
        inout float rough,inout float metal) {
    if(optics.x<=0.&&optics.z==0.&&water<=0.&&dirt<=0.&&spread==0.&&all(equal(detail,vec2(0.))))
        return vec4(0.);
    float mask=sat(dirt),wet=sat(water);
    base=mix(base,clamp(pigment,0.,1.),mask);
    metal*=1.-mask;
    base*=1.-.16*wet*(1.-metal);
    float r=mix(rough,.82,mask);
    rough=sqrt(sqrt(min(1.,r*r*r*r+spread)));
    float det=sign(ux.x*uy.y-uy.x*ux.y);
    vec3 t=layerTangent(n,(dx*uy.y-dy*ux.y)*det);
    vec3 b=cross(n,t);
    float handed=dot(b,(dy*ux.x-dx*uy.x)*det)<0.?-1.:1.;
    vec2 d=clamp(detail,-1.,1.);
    n=unit(n+t*d.x+b*(handed*d.y));
    return encodeLayer(n,t,optics*vec4(1.-mask,1.,1.-mask,1.),wet,spread);
}
// @end
