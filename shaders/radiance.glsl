// Camera-local world-space lighting. t26 is a single 288 x 336 RGBA8 atlas.
// Rows 0..191 hold 48 x 24 x 48 surface cells in six columns of XZ slices.
// Six 24-row bands follow, one for each face of a 24 x 12 x 24 probe grid.
uniform sampler2D t26;

vec4 fieldCell(ivec3 cell) {
    ivec2 tile = ivec2(cell.y%6,cell.y/6);
    return texelFetch(t26,cell.xz + tile*48,0);
}
float fieldCoverage(vec3 point) {
    vec3 edge=min(point,vec3(48.,24.,48.)-point);
    return smoothstep(2.5,6.5,min(edge.x,min(edge.y,edge.z)));
}
vec3 fieldDiffuse(vec3 point,vec3 n,vec3 hemisphere,int row,out float confidence) {
    float coverage=fieldCoverage(point);
    confidence=0.;
    if(coverage<=0.) return hemisphere;
    vec3 biased=point+n*1.03;
    vec3 grid=clamp((biased-1.5)*0.5,vec3(0.),vec3(22.999,10.999,22.999));
    ivec3 block=ivec3(grid);
    vec3 blend=fract(grid);
    vec3 axes=n*n;
    ivec3 faces=ivec3(0,2,4)+ivec3(lessThan(n,vec3(0.)));
    vec4 value=vec4(0.);
    float total=0.;
    for(int i=0;i<8;i++){
        ivec3 offset=ivec3(i&1,(i>>1)&1,i>>2);
        vec3 factors=mix(1.-blend,blend,vec3(offset));
        float w=factors.x*factors.y*factors.z;
        ivec3 index=block+offset;
        vec3 center=vec3(index)*2.+1.5;
        // A probe on the other side of a receiver or a thin intervening
        // surface must not illuminate it even when the probe is very close.
        w*=smoothstep(-0.15,0.65,dot(n,center-point));
        if(w<0.0001)continue;
        ivec2 texel=ivec2(index.x+index.y*24,row+192+index.z);
        vec4 x=texelFetch(t26,texel+ivec2(0,faces.x*24),0);
        if(x.a==0.)continue;
        vec4 y=texelFetch(t26,texel+ivec2(0,faces.y*24),0);
        vec4 z=texelFetch(t26,texel+ivec2(0,faces.z*24),0);
        ivec3 info=ivec3(vec3(x.a,y.a,z.a)*255.+0.5);
        // The two high bits describe adjacent walls. Reduce influence
        // continuously as the receiver crosses a probe's visibility limit.
        vec3 delta=biased-center;
        ivec3 side=ivec3(1)+ivec3(greaterThanEqual(delta,vec3(0.)));
        vec3 blocked=vec3(notEqual((info>>ivec3(6))&side,ivec3(0)));
        vec3 visibility=1.-blocked*smoothstep(vec3(0.35),vec3(1.08),abs(delta));
        w*=visibility.x*visibility.y*visibility.z;
        vec3 sky=(vec3(info&ivec3(63))-1.)*(1./62.);
        vec3 light=(x.rgb*x.rgb*axes.x+y.rgb*y.rgb*axes.y+z.rgb*z.rgb*axes.z)*8.;
        value+=vec4(light,dot(sky,axes))*w;
        total+=w;
    }
    value/=max(total,0.0001);
    // Preserve a small amount of fill in interiors. For an unresolved
    // sub-voxel cavity, prefer dim fill over leaking bright outside probes.
    float reliable=smoothstep(0.,0.17,total);
    confidence=coverage*reliable;
    float openSky=mix(0.28,sat(value.a),reliable);
    vec3 ambient=hemisphere*mix(0.14,1.,openSky);
    ambient+=value.rgb*clamp(uEffects.y,0.,2.)*reliable;
    return mix(hemisphere,ambient,coverage);
}
vec3 radianceDiffuse(vec3 p,vec3 n,vec3 hemisphere,out float confidence) {
    vec3 fine=(p-uRadiance.xyz)*uRadiance.w;
// @if radiance_stream
    if(textureSize(t26,0).y>336){
        vec4 meta=round(texelFetch(t26,ivec2(0,672),0)*255.);
        vec3 coarse=(fine+meta.xyz)*0.25;
        if(meta.w==2.)return fieldDiffuse(coarse,n,hemisphere,336,confidence);
        float coverage=fieldCoverage(fine);
        if(meta.w==3. && coverage<1.){
            float broadConfidence;
            vec3 broad=fieldDiffuse(coarse,n,hemisphere,336,broadConfidence);
            if(coverage<=0.){confidence=broadConfidence;return broad;}
            vec3 local=fieldDiffuse(fine,n,hemisphere,0,confidence);
            confidence+=broadConfidence*(1.-coverage);
            return local+(broad-hemisphere)*(1.-coverage);
        }
    }
// @end
    return fieldDiffuse(fine,n,hemisphere,0,confidence);
}
vec3 radianceDiffuse(vec3 p,vec3 n,vec3 hemisphere) {
    float confidence;
    return radianceDiffuse(p,n,hemisphere,confidence);
}
vec3 fieldNeighbor(ivec3 cell,vec3 center) {
    vec4 readout=fieldCell(clamp(cell,ivec3(0),ivec3(47,23,47)));
    return readout.a>0.?readout.rgb*readout.rgb*8.:center;
}
vec3 radianceSpecular(vec3 p,vec3 n,vec3 ray,float rough,vec3 environment) {
    if(rough>=0.58 || uOptions.x<0.5)return environment;
    vec3 point=(p-uRadiance.xyz)*uRadiance.w;
    // At metre-scale pitch the field resolves diffuse light, but individual
    // voxels would show up as hard boundaries on polished surfaces.
    float coverage=fieldCoverage(point)*smoothstep(1.,1.7,uRadiance.w);
    if(coverage<=0.)return environment;
    // Walk the world grid in ray order. This also sees geometry behind
    // the camera. Stop on the first occupied cell, including back faces.
    vec3 origin=point+n*0.83+ray*0.20;
    ivec3 cell=ivec3(floor(origin));
    ivec3 stepAxis=ivec3(sign(ray));
    vec3 interval=1./max(abs(ray),vec3(1.e-6));
    vec3 crossing=mix(fract(origin),1.-fract(origin),step(vec3(0.),ray))*interval;
    int steps=uOptions.x>=2.?25:14;
    for(int k=0;k<25;k++){
        if(k>=steps)break;
        float t=min(crossing.x,min(crossing.y,crossing.z));
        bvec3 change=lessThanEqual(crossing,vec3(t));
        cell+=ivec3(change)*stepAxis;
        crossing+=vec3(change)*interval;
        if(any(lessThan(cell,ivec3(0)))||any(greaterThanEqual(cell,ivec3(48,24,48))))break;
        vec4 hit=fieldCell(cell);
        if(hit.a<=0.)continue;
        vec3 light=hit.rgb*hit.rgb*8.;
        // A bilinear footprint in the hit plane softens coarse cell
        // boundaries. Empty neighbours keep the silhouette opaque.
        if(uOptions.x>=2.) {
            vec3 relative=origin+t*ray-vec3(cell)-0.5;
            ivec3 a=change.x?ivec3(0,1,0):ivec3(1,0,0);
            ivec3 b=change.z?ivec3(0,1,0):ivec3(0,0,1);
            vec2 f=vec2(dot(relative,vec3(a)),dot(relative,vec3(b)));
            ivec3 du=f.x<0.?-a:a;
            ivec3 dv=f.y<0.?-b:b;
            vec3 u=fieldNeighbor(cell+du,light);
            vec3 v=fieldNeighbor(cell+dv,light);
            vec3 d=fieldNeighbor(cell+du+dv,light);
            vec3 fine=mix(mix(light,u,abs(f.x)),mix(v,d,abs(f.x)),abs(f.y));
            float blur=smoothstep(0.13,0.93,t*rough*rough);
            vec3 broad=(light*2.+u+v+fieldNeighbor(cell-du,light)+fieldNeighbor(cell-dv,light))/6.;
            light=mix(fine,broad,blur);
        }
        float edge=fieldCoverage(vec3(cell)+0.5);
        float distanceFade=1.-smoothstep(0.61,1.,float(k+1)/float(steps));
        float strength=(1.-smoothstep(0.14,0.58,rough))*0.84;
        return mix(environment,light,coverage*edge*distanceFade*strength);
    }
    return environment;
}
