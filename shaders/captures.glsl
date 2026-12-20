// RGB is logarithmic radiance. A is radial depth / 64 at the sharpest level.
// Each level has its own cross-face gutters and was integrated in direction
// space, so bilinear filtering never sees an unrelated tile.
uniform sampler2D t44;
vec2 captureCoord(vec3 d, int index, int level) {
    vec3 a=abs(d);
    int f;
    vec2 p;
    if(a.x>=max(a.y,a.z)) {
        f=d.x>0.?0:1;
        p=vec2(d.x>0.?d.z:-d.z,d.y)/max(1.e-6,a.x);
    } else if(a.y>=a.z) {
        f=d.y>0.?2:3;
        p=vec2(d.x,d.y>0.?d.z:-d.z)/a.y;
    } else {
        f=d.z>0.?4:5;
        p=vec2(d.z>0.?-d.x:d.x,d.y)/a.z;
    }
    int w=int(uCaptureInfo.y);
    int tile=w+4;
    int side=w>>level;
    ivec2 offset=ivec2(0,2*index*tile);
    if(level>0)offset.x+=3*tile;
    if(level==2||level==3)offset.y+=w+8;
    if(level==3)offset.y+=w/2+8;
    if(level>=4)offset.x+=3*(w/2+4);
    if(level==5)offset.y+=w/8+8;
    vec2 st=vec2(offset+ivec2(f%3,f/3)*(side+4))+2.+(.5+.5*p)*float(side);
    return st/vec2(textureSize(t44,0));
}
float captureLevel(float r) {
    if(r<=.16)return r/.16;
    if(r<=.29)return 1.+(r-.16)/.13;
    if(r<=.43)return 2.+(r-.29)/.14;
    if(r<=.59)return 3.+(r-.43)/.16;
    return min(5.,4.+(r-.59)/.19);
}
vec3 captureSample(int id, vec3 point, vec3 ray, float level) {
    vec3 delta=point-uCaptureBox[id].xyz;
    vec3 bounds=uCaptureExtent[id].xyz;
    // Slab exit against the proxy room. Clamp just inside the proxy for
    // shaded fragments in its transition band so the exit stays positive.
    vec3 local=clamp(delta,-bounds*.996,bounds*.996);
    vec3 t=(bounds-local*mix(vec3(-1.),vec3(1.),step(vec3(0.),ray)))/max(vec3(.00001),abs(ray));
    vec3 d=local+ray*min(t.x,min(t.y,t.z));
    if(level<2.6) {
        // Refine against the sphere through the captured hit. Trust depth
        // close to the proxy, not a cutout in front of a distant facade.
        float depth=64.*textureLod(t44,captureCoord(d,id,0),0.).a;
        float b=dot(local,ray);
        float h=depth*depth-dot(local,local)+b*b;
        float along=sqrt(max(h,0.))-b;
        float confidence=smoothstep(.15,1.,along)*(1.-smoothstep(1.4,2.6,level));
        confidence*=1.-smoothstep(.06,.48,abs(depth-length(d))/max(1.,depth));
        d=mix(d,local+ray*along,.8*confidence);
    }
    int mip=min(4,int(level));
    vec3 c0=textureLod(t44,captureCoord(d,id,mip),0.).rgb;
    vec3 c1=textureLod(t44,captureCoord(d,id,mip+1),0.).rgb;
    return (mix(exp2(c0*11.),exp2(c1*11.),level-float(mip))-1.)*(uCaptureInfo.z/32.);
}
vec3 captureReflection(vec3 fallback, vec3 point, vec3 ray, float rough) {
    if(uCaptureInfo.x<.5||rough>=.83)return fallback;
    // Keep at most two lookups. Subtract the third weight to fade out a
    // competing probe continuously when two choices change order.
    int first=0,second=0;
    vec3 top=vec3(0.);
    float coverage=0.;
    for(int i=0;i<8;i++) {
        if(float(i)>=uCaptureInfo.x)break;
        vec4 box=uCaptureBox[i];
        vec4 shape=uCaptureExtent[i];
        vec3 delta=point-box.xyz;
        float dr=length(delta)/box.w;
        vec3 edge=abs(delta)/shape.xyz;
        float db=max(edge.x,max(edge.y,edge.z));
        float w=1.-smoothstep(1.-clamp(shape.w,.01,.99),1.,dr);
        w*=1.-smoothstep(.96,1.34,db);
        coverage=max(coverage,w);
        w/=max(.1,dr*dr*box.w+.025*dot(delta,delta));
        if(w>top.x) {
            top=vec3(w,top.xy);
            second=first;
            first=i;
        } else if(w>top.y) {
            top.yz=vec2(w,top.y);
            second=i;
        } else top.z=max(top.z,w);
    }
    if(coverage<.001)return fallback;
    float level=captureLevel(rough);
    vec3 rgb=captureSample(first,point,ray,level);
    float blend=(top.y-top.z)/max(.000001,top.x+top.y-2.*top.z);
    if(blend>.005)rgb=mix(rgb,captureSample(second,point,ray,level),blend);
    return mix(fallback,rgb,coverage*(1.-smoothstep(.63,.83,rough)));
}
