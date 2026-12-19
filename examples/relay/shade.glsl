// Shared benchmark material. Linear colour inputs, one directional light,
// a rough metallic lobe, a hemispherical fill and exponential height haze.
// The benchmark excludes all engine-specific material and atmosphere passes.
vec4 shade(vec4 posRough, vec4 normMetal, vec4 baseGlow) {
    vec3 eye = vec3(1.4,4.8283348,17.4);
    vec3 light = normalize(vec3(0.62,0.42,-0.73));
    vec3 p = posRough.xyz;
    vec3 delta = p-eye;
    vec3 view = -normalize(delta);
    float facing = clamp(dot(-view,light),0.0,1.0);
    vec3 sky = mix(vec3(1.28,1.32,1.38),vec3(0.13,0.33,0.65),smoothstep(0.0,0.70,-view.y));
    sky += vec3(1.0,0.68,0.35)*(pow(facing,14.0)*0.67+pow(facing,480.0)*4.0);
    vec3 result = sky;
    if (posRough.w >= 0.0) {
        vec3 n = normalize(normMetal.xyz);
        if(dot(n,view)<0.0) n = -n;
        vec3 albedo = baseGlow.rgb;
        float metal = normMetal.w;
        float roughness = clamp(posRough.w,0.06,1.0);
        if(baseGlow.w<0.0) {
            n = normalize(vec3(0.027*sin(3.1*p.z+1.5*p.x),1.0,0.039*cos(5.3*p.x+7.7*p.z)));
            float f = pow(1.0-clamp(dot(view,n),0.0,1.0),5.0);
            albedo = mix(albedo,sky*0.53,f);
        }
        vec3 h = normalize(view+light);
        float nv = max(dot(n,view),0.01);
        float nl = max(dot(n,light),0.0);
        float nh = max(dot(n,h),0.0);
        float vh = clamp(dot(view,h),0.0,1.0);
        float a = roughness*roughness;
        float d = 1.0 + nh*nh*(a*a-1.0);
        float ggx = (a*a)/(3.14159265*d*d+0.000001);
        float k = (roughness+1.0)*(roughness+1.0)*0.125;
        float g = 0.25/((nv*(1.0-k)+k)*(nl*(1.0-k)+k));
        vec3 f0 = mix(vec3(0.04),albedo,metal);
        vec3 f = f0+(1.0-f0)*pow(1.0-vh,5.0);
        vec3 diffuse = albedo*(1.0-metal);
        vec3 sun = vec3(4.5,3.55,2.44)*nl;
        vec3 hemisphere = mix(vec3(0.14,0.115,0.08),vec3(0.40,0.56,0.76),0.5+0.5*n.y);
        vec3 radiance = (diffuse*0.31830989*(1.0-f)+f*ggx*g)*sun;
        radiance += hemisphere*(diffuse+f0*(1.0-0.58*roughness));
        radiance += albedo*max(baseGlow.w,0.0);
        float haze = exp(-0.0051*length(delta)*exp(-0.002*max(p.y,0.0)));
        result = mix(sky,radiance,haze);
    }
    vec3 x = max(vec3(0.0),result*0.81);
    vec3 film = x*(2.51*x+0.03)/(x*(2.43*x+0.59)+0.14);
    return vec4(sqrt(clamp(film,0.0,1.0)),1.0);
}
