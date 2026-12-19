// Fine directional shadow tiles for the near static layer. Missing tiles
// and their exposed edges smoothly fall back to the existing cascades.
uniform sampler2DShadow t27;
float pageShadow(vec3 p, vec3 n, float fallback) {
    if (uPageParams.x <= 0.) return fallback;
    float slope = 1. - sat(dot(n, uSun.xyz));
    float pitch = uPageParams.y;
    float normalBias = 0.002 + (0.50 + slope * 1.15) * pitch;
    vec3 address = (uPageClip * vec4(p + n * normalBias, 1.)).xyz;
    if (min(address.x, address.y) < 0. || max(address.x, address.y) >= 16.
            || abs(address.z) > 0.985) return fallback;
    ivec2 tile = ivec2(address.xy);
    int index = tile.y * 16 + tile.x;
    uint entry = uPageTable[index >> 2][index & 3];
    if (entry == 0u) return fallback;
    uint slot = (entry & 255u) - 1u;
    vec2 cell = fract(address.xy);
    vec2 center = vec2(float(slot & 7u), float(slot >> 3u)) + 0.5;
    vec2 uv = (center + (cell - 0.5) * uPageParams.x) * 0.125;
    float z = address.z * 0.5 + 0.5
        - (0.002 + (0.21 + 0.60 * slope) * pitch) * uPageParams.w;
    // The four-pixel overlap allows the bilinear footprint of every tap
    // to stay entirely inside the allocation, even on a virtual tile edge.
    vec2 a = vec2(0.93, 0.39) * uPageParams.z;
    vec2 b = vec2(-a.y, a.x);
    float v = texture(t27, vec3(uv+a, z)) + texture(t27, vec3(uv-a, z))
            + texture(t27, vec3(uv+b, z)) + texture(t27, vec3(uv-b, z));
    float weight = float((entry >> 8u) & 255u) * (1. / 255.);
    if ((entry >> 16u) != 65535u) {
        vec4 corners = vec4((uvec4(entry) >> uvec4(16, 20, 24, 28)) & 15u) * (1./15.);
        vec2 s = mix(corners.xz, corners.yw, cell.x);
        vec2 edge = min(cell, vec2(1.) - cell);
        weight = mix(mix(s.x, s.y, cell.y), weight, smoothstep(0., 0.16, min(edge.x,edge.y)));
    }
    return mix(fallback, 0.25 * v, weight);
}
// Inspector view. Teal cells are resident physical pages, with dark
// boundaries at 3 m intervals. Amber identifies cascade fallback.
vec3 pageDebug(vec3 p,float shade) {
    vec3 address=(uPageClip*vec4(p,1.)).xyz;
    vec3 fallback=vec3(0.82,0.31,0.056);
    float v=0.16+shade*0.84;
    if(uPageParams.x<=0.||min(address.x,address.y)<0.||
       max(address.x,address.y)>=16.||abs(address.z)>.985)return fallback*v;
    ivec2 tile=ivec2(address.xy);
    int index=tile.y*16+tile.x;
    uint entry=uPageTable[index>>2][index&3];
    vec2 cell=fract(address.xy);
    vec2 edge=min(cell,1.-cell);
    float grate=smoothstep(.001,.009,min(edge.x,edge.y));
    float layer=float((entry>>8u)&255u)/255.;
    float ide=float(entry&255u);
    vec3 tint=mix(vec3(.026,.38,.55),vec3(.21,.89,.64),fract(ide*.618));
    return mix(fallback,tint,layer)*mix(.25,1.,grate)*v;
}
