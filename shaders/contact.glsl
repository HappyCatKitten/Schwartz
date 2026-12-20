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

// Estimate the blocked sky close to a physical support. Use the strongest
// obstruction at a point so duplicate or overlapping feet cannot blacken it.
vec4 contactProfile(vec3 p, vec3 n) {
    if (uContacts[0].y<.5 || uContacts[0].x<=0. || n.y<=.25) return vec4(0.);
    vec4 best=vec4(0.);
    for(int i=0;i<int(uContacts[0].x);i++) {
        int base=1+3*i;
        vec4 shape=uContacts[base], axes=uContacts[base+1], falloff=uContacts[base+2];
        vec3 delta=p-shape.xyz;
        float halfWidth=min(axes.z,axes.w);
        float reach=clamp(.65*halfWidth,.035,.19);
        float tolerance=clamp(.18*halfWidth,.008,.035);
        // Compare with the local receiver plane, never its screen-space
        // depth. Reject vertical walls and surfaces above the support.
        float lift=-dot(delta,n);
        if (lift < -tolerance || lift >= reach) continue;
        vec2 forward=vec2(-axes.y,axes.x);
        vec2 local=vec2(dot(delta.xz,axes.xy),dot(delta.xz,forward));
        vec2 d=abs(local);
        float radius=halfWidth*mix(.21,.57,falloff.w);
        vec2 q=d-axes.zw+radius;
        float gap=length(max(q,0.))+min(0.,max(q.x,q.y))-radius;
        float height=max(0.,lift);
        float blur=min(.32,falloff.x)+.40*height;
        // Projected solid angle of a small horizontal disk, tapered where
        // the support separates from the surface and a cast shadow takes over.
        float angle=halfWidth*halfWidth/(halfWidth*halfWidth+height*height);
        float fade=smoothstep(-tolerance,-.2*tolerance,lift)*(1.-smoothstep(0.,reach,height));
        float coverage=1.-smoothstep(-.8*blur,blur,gap);
        float occlusion=coverage*fade*angle*falloff.y*falloff.z;
        if(occlusion>best.w) {
            vec2 outer=max(q,0.);
            vec2 axis=q.x>=q.y?vec2(1.,0.):vec2(0.,1.);
            vec2 grad=(any(greaterThan(outer,vec2(0.)))?outer/max(length(outer),.00001):axis)*sign(local);
            vec2 inward=-axes.xy*grad.x-forward*grad.y;
            best=vec4(inward,gap/halfWidth,occlusion);
        }
    }
    best.w=min(.966,best.w*smoothstep(.25,.78,n.y));
    return best;
}
float contactOpen(vec3 p,vec3 n) {
    return 1.-contactProfile(p,n).w;
}
float contactRay(vec4 supportProfile,vec3 light) {
    float travel=dot(supportProfile.xy,light.xz)-supportProfile.z*max(.16,light.y);
    return 1.-supportProfile.w*smoothstep(-.09,.12,travel);
}

// Horizon visibility includes the bent reflection cone. Apply only the
// remaining deficit beyond that and the material's stored occlusion.
vec2 contactTerms(vec2 gains,float openLight,float rough,vec2 material) {
    float spec=mix(sqrt(openLight),openLight,smoothstep(.18,.8,rough));
    return min(gains,vec2(openLight,spec)/max(material,vec2(.001)));
}
