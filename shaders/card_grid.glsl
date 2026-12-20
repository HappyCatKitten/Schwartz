// The volume is a tiled linear buffer. Solid cells point to a 2×2 patch
// projected along its dominant world axis. Empty cells store unsigned distance
// to the nearest occupied centre in eighths of a voxel.
uniform sampler2D t49;
uniform sampler2D t50;
uniform sampler2D t51;
uniform sampler2D t52;

// Direct HDR without another texture. Subdivide each stop so the brightest
// mantissa uses almost all eight bits. Square-root mantissas preserve weaker
// channels in coloured lights. Zero alpha remains a missing texel.
vec4 encodeCardLight(vec3 light) {
    float peak=max(light.r,max(light.g,light.b));
    float e=ceil(8.*log2(max(.0000152587890625,peak)));
    float scale=e>=64.?1./255.:exp2(-e*.125);
    return vec4(sqrt(light*scale),(e+160.)/255.);
}
vec3 decodeCardLight(vec4 v) {
    return v.rgb*v.rgb*min(255.,exp2((floor(255.*v.a+.5)-160.)*.125));
}

bool insideField(vec3 point) {
    return all(greaterThanEqual(point,vec3(0.))) && all(lessThan(point,uCardShape.xyz));
}
ivec4 gridRecord(ivec3 cell) {
    int index=cell.x+int(uCardShape.x)*(cell.z+int(uCardShape.z)*cell.y);
    return ivec4(255.*texelFetch(t49,ivec2(index&2047,index>>11),0)+.5);
}
ivec2 gridCard(ivec4 record) {
    int id=record.x+256*record.y+65536*record.z-1;
    return ivec2(id&511,id>>9);
}
vec3 unpackAxes(vec2 st,float height,int axis) {
    return axis==0 ? vec3(height,st) : (axis==1 ? vec3(st.y,height,st.x) : vec3(st,height));
}
vec2 cardUV(vec3 local,int axis) {
    return axis==0 ? local.yz : (axis==1 ? local.zx : local.xy);
}
float cellExit(vec3 local,vec3 ray,vec3 inverse) {
    vec3 sides=mix(local,1.-local,greaterThan(ray,vec3(0.)))*inverse;
    return min(sides.x,min(sides.y,sides.z));
}
float fieldStep(ivec4 record,float leave) {
    // At most half a voxel diagonal from point to sample and from obstacle
    // centre to its nearest corner. Distance was rounded down, never up.
    return max(leave+.001,float(record.w)*.125-1.733);
}
