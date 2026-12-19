// Soft occlusion on surfaces below a marked caster. Shadows are evaluated
// after the wet film so a mirror cannot erase tyre and chassis contact.
float contactVisibility(vec3 p) {
    float vis=1.;
    for(int i=0;i<int(uContacts[0].x);i++) {
        int base=1+i*3;
        vec4 shape=uContacts[base];
        vec4 axes=uContacts[base+1];
        vec4 falloff=uContacts[base+2];
        float rise=shape.y-shape.w-p.y;
        float reach=falloff.x*2.7+.035;
        if(rise<-.036||rise>reach) continue;
        vec2 d=p.xz-shape.xz;
        vec2 local=abs(vec2(dot(d,axes.xy),dot(d,vec2(-axes.y,axes.x))));
        float radius=min(axes.z,axes.w)*mix(.21,.57,falloff.w);
        vec2 q=local-axes.zw+radius;
        float gap=length(max(q,0.))+min(0.,max(q.x,q.y))-radius;
        float feather=falloff.x+.58*max(rise,0.);
        float softness=1.-smoothstep(-.8*feather,feather,gap);
        float altitude=smoothstep(-.036,-.006,rise)*(1.-smoothstep(0.,reach,rise));
        vis*=1.-falloff.y*falloff.z*altitude*softness;
    }
    return max(.034,vis);
}
