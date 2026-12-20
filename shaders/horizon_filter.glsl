uniform sampler2D t62;

// Reject neighbours across silhouettes by their distance from the local
// plane. A slanted floor can have a large depth slope but no plane error.
vec4 horizonFilter(vec2 uv,vec3 p,vec3 n,sampler2D depths,sampler2D normals) {
    int stepPx=int(uHorizon.w);
    vec2 grid=(uv*uSize.xy-vec2(float(stepPx/2)+.5))/float(stepPx);
    ivec2 origin=ivec2(floor(grid+.0001));
    vec2 f=fract(grid+.0001);
    float tolerance=.0025+.0018*length(p-uEye.xyz);
    float sum=0.;
    vec4 result=vec4(0.);
    for(int i=0;i<5;i++) {
        ivec2 d=ivec2(i&1,(i>>1)&1);
        vec2 blend=mix(1.-f,f,vec2(d));
        float w=blend.x*blend.y;
        if(stepPx==1) {
            d=ivec2(i==1?1:(i==2?-1:0),i==3?1:(i==4?-1:0));
            w=i==0?.42:.145;
        }else if(i==4)break;
        ivec2 cell=origin+d;
        if(any(lessThan(cell,ivec2(0)))||any(greaterThanEqual(cell,textureSize(t62,0))))continue;
        vec4 tap=texelFetch(t62,cell,0);
        if(tap.w==0.)continue;
        ivec2 at=cell*stepPx+stepPx/2;
        vec3 q=reconstruct((vec2(at)+.5)*uSize.zw,texelFetch(depths,at,0).r);
        vec3 m=unpackNormal(texelFetch(normals,at,0).rg);
        w*=smoothstep(.65,.97,dot(n,m))/(1.+sq(dot(n,q-p)/tolerance));
        float amount=tap.z+(255.*tap.w-1.)/(254.*255.);
        result+=vec4(unpackNormal(tap.xy),amount)*w;
        sum+=w;
    }
    if(sum<=.001)return vec4(n,0.);
    return vec4(unit(result.xyz),result.w/max(sum,.24));
}

vec2 horizonTerms(vec4 field,vec3 n,vec3 view,float rough,float material) {
    float amount=sat(field.w*uHorizon.y);
    // Material and baked sky occlusion already account for part of the
    // missing light. Narrow glossy lobes see the visible cone direction.
    float diffuse=1.-amount*material;
    float alignment=dot(reflect(-view,n),field.xyz);
    float blur=.08+.64*rough;
    float cone=smoothstep(sqrt(field.w)-blur,sqrt(field.w)+blur,alignment);
    float specular=1.-(1.-cone)*smoothstep(0.,.42,amount)*material;
    return vec2(diffuse,mix(specular,diffuse,smoothstep(.20,.80,rough)));
}
