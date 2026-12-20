// World-space maps use explicit gradients on both sides of material boundaries.
fn singlePlane(p:vec3f,dx:vec3f,dy:vec3f,n:vec3f,layer:i32,scale:f32,bump:f32,u:vec3f,v:vec3f) -> Material {
    let uv=vec2f(dot(p,u),dot(p,v))*scale;
    let du=vec2f(dot(dx,u),dot(dx,v))*scale;
    let dv=vec2f(dot(dy,u),dot(dy,v))*scale;
    let base=textureSampleGrad(diffuseMaps,materialSampler,uv,layer,du,dv).rgb;
    let data=textureSampleGrad(normalMaps,materialSampler,uv,layer,du,dv).rgb;
    let slope=data.rg*2.0-1.0;
    let grad=u*slope.x+v*slope.y;
    return Material(base,safeUnit(n+bump*(grad-n*dot(n,grad))),data.b);
}
fn blendGround(a:Material,b:Material,t:f32) -> Material {
    return Material(mix(a.base,b.base,t),safeUnit(mix(a.n,b.n,t)),mix(a.roughness,b.roughness,t));
}
fn groundMaterial(p:vec3f,dx:vec3f,dy:vec3f,n:vec3f,st:vec2f) -> Material {
    let stage=g.options.y>=1.5;
    let u=vec3f(1,0,0);
    let v=vec3f(0,0,1);
    if stage && st.y< -0.5 {
        let tile=2.0*fract(0.5*(floor(p.x)+floor(p.z)));
        return Material(mix(vec3f(0.365,0.385,0.4),vec3f(0.399,0.42,0.44),tile),n,0.62);
    }
    if stage && max(abs(p.x),abs(p.z-6.0))<13.7 {
        let slab=singlePlane(p,dx,dy,n,2,0.47,0.19,u,v);
        let grit=slab.base.g;
        let stain=0.66*valueNoise(p.xz*0.28)+0.34*valueNoise(p.xz*1.7);
        let scuff=textureSampleGrad(diffuseMaps,materialSampler,p.xz*0.184,3,dx.xz*0.184,dy.xz*0.184).r;
        let dust=0.48+0.67*scuff+0.52*grit+0.18*stain;
        let concrete=mix(vec3f(0.34,0.38,0.415),vec3f(0.465,0.459,0.44),stain);
        return Material(concrete*dust,slab.n,0.57+0.12*stain+0.15*grit);
    }
    let desert=!stage && g.options.y>0.5;
    let large=valueNoise(p.xz*0.073+19.12);
    let micro=valueNoise((p.xz+0.38*p.y)*0.82);
    let variation=0.56*large+0.44*micro;
    let grass=smoothstep(0.56,0.89,n.y+0.28*(variation-0.52));
    let broad=smoothstep(37.0,94.0,length(p.xz));
    let stone=select(0,5,desert);
    var a=Material(vec3f(0),n,0.88);
    if broad<1.0 {
        if grass<0.999 {
            a=triplanar(p,dx,dy,n,stone,select(0.146,0.091,desert),1.08);
            a.base*=select(vec3f(1.41,1.5,1.61),vec3f(1.34,1.21,1.09),desert);
        }
        if grass>0.001 {
            let wet=select(0.0,1.0-smoothstep(-0.2,0.7,p.y-g.lake.x-0.3*variation),g.lake.z>0.5);
            var path=select(max(st.x,wet),0.0,desert);
            if path>0.005 && path<0.98 {path=smoothstep(0.0,1.0,path+(micro-0.5)*0.59);}
            var b=Material(vec3f(0),n,0.88);
            if path<0.999 {
                b=singlePlane(p,dx,dy,n,select(1,6,desert),select(0.244,0.235,desert),1.26,u,v);
                let soil=mix(vec3f(0.72,0.92,1.08),vec3f(1.34,1.38,1.59),variation);
                b.base*=select(soil,vec3f(1.52,1.27,0.97),desert);
            }
            if path>0.001 {
                var gravel=singlePlane(p,dx,dy,n,2,0.38,1.3,u,v);
                gravel.base*=mix(vec3f(0.91,0.84,0.74),vec3f(0.59,0.61,0.65),wet);
                gravel.roughness=mix(gravel.roughness,0.17,wet*0.91);
                b=blendGround(b,gravel,path);
            }
            a=blendGround(a,b,grass);
        }
    }
    // A folded oblique projection keeps distant slopes detailed without
    // carrying the full near material stack to every distant pixel.
    if broad>0.0 {
        let side=2.0*step(vec2f(0),p.xz)-1.0;
        let faceU=select(vec3f(0.89*side.x,0.51,0.09),vec3f(0.84*side.x,0,-0.54*side.y),desert);
        let faceV=select(vec3f(0.1,0.58,0.91*side.y),vec3f(0,1,0.075),desert);
        var rock=singlePlane(p,dx,dy,n,stone,select(0.026,0.039,desert),1.94,faceU,faceV);
        rock.base*=select(vec3f(1.26,1.43,1.67),vec3f(1.21,1.14,1.03),desert);
        let turf=mix(vec3f(0.16,0.22,0.15),vec3f(0.42,0.40,0.22),variation);
        let cover=select(turf,vec3f(0.59,0.37,0.23),desert);
        rock.base=mix(rock.base,cover,grass*select(0.28,0.1,desert));
        a=blendGround(a,rock,broad);
    }
    if desert {
        let bed=p.y+0.078*p.x+0.82*large+0.13*micro;
        let bands=valueNoise(vec2f(0.023*p.z,0.37*bed));
        let seam=smoothstep(0.44,0.47,abs(fract(bed*0.26)-0.5));
        let pigment=mix(vec3f(0.85,0.65,0.54),vec3f(1.11,1.11,1.12),bands);
        a.base*=mix(pigment*(1.0-0.19*seam),vec3f(1),grass*(1.0-0.9*broad));
    } else if broad>0.0 || p.y>g.effects.w-80.0 {
        let fault=p.xz*vec2f(0.206,0.101)+p.y*vec2f(0.037,0.016);
        let crag=valueNoise(fault+large*0.63);
        let crease=clamp(st.y,-0.23,0.29);
        a.base*=mix(1.0,0.68+0.53*crag+0.31*micro-0.45*crease,broad);
        let drift=56.0*crease+(large-0.5)*47.0+(crag-0.5)*22.0;
        let line=p.y-g.effects.w+drift+59.0*(n.y-0.72);
        let slope=mix(n.y,a.n.y,0.52)+0.29*crease+(variation-0.5)*0.31;
        let snow=smoothstep(-19.0,6.0,line)*smoothstep(0.51,0.76,slope);
        a.base=mix(a.base,vec3f(0.86,0.92,0.99),snow);
        a.n=safeUnit(mix(a.n,n,snow*0.55));
        a.roughness=mix(a.roughness,0.72,snow);
    }
    a.base*=0.85+0.27*large;
    return a;
}
