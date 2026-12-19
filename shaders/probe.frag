in vec3 localPosition;
in vec3 localNormal;
in vec3 color;
flat in float glow;
out vec4 fragColor;
void main(){
    vec3 n=unit(localNormal);
    vec3 diffuse=toLinear(clamp(color,0.,1.));
    float day=smoothstep(-.2,.18,uSun.y);
    vec3 sky=mix(vec3(.029,.05,.118),vec3(.39,.5,.75),day)*uSunColor.w;
    vec3 lit=diffuse*(sky*(.78+.45*n.y)+uSunColor.rgb*uSun.w*sat(dot(n,uSun.xyz))/PI+glow*1.52);
    float dist=length(localPosition);
    lit*=1./(1.+.0011*dist*dist);
    // Log encoding retains emissive headroom even without float render targets.
    fragColor=vec4(log2(1.+lit)*.25,clamp(dist/64.,1./255.,1.));
}
