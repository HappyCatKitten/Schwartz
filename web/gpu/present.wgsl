@group(0) @binding(1) var image: texture_2d<f32>;
@group(0) @binding(2) var linearFilter: sampler;
@group(0) @binding(3) var ids: texture_2d<f32>;
@group(0) @binding(4) var depths: texture_depth_2d;
// @if bloom
@group(0) @binding(5) var highlights: texture_2d<f32>;
@group(0) @binding(6) var halo: texture_2d<f32>;
// @end

fn filmic(color: vec3f) -> vec3f {
    let x = max(color,vec3f(0))*0.79;
    let f = (x*(2.51*x+0.03))/(x*(2.43*x+0.59)+0.14);
    let l = max(0.0001,luminance(x));
    let lum = (l*(2.51*l+0.03))/(l*(2.43*l+0.59)+0.14);
    return mix(f,x*(lum/l),0.19/(1.0+0.18*l));
}
fn at(uv: vec2f) -> vec4f {
    return textureSampleLevel(image,linearFilter,uv,0);
}
fn pixel(uv: vec2f) -> vec2i {
    return clamp(vec2i(uv*g.size.xy),vec2i(0),vec2i(g.size.xy)-1);
}
fn actor(uv: vec2f) -> f32 {
    return dot(round(textureLoad(ids,pixel(uv),0).rg*255.0),vec2f(1,256));
}
fn selected(uv: vec2f) -> f32 {
    return select(0.0,1.0,abs(actor(uv)-g.debug.y)<0.5);
}
fn grid(p:vec2f,scale:f32,width:vec2f)->f32{
    let line = abs(fract(p/scale - 0.5) - 0.5)/max(width/scale,vec2f(1.e-6));
    return 1.0 - min(1.0,min(line.x,line.y));
}
// @if cinematic
// @if stellar
// @if satellite
// The last point on the visible horizon along the moon-to-star great circle.
// Sample the resolved bloom here so an intervening wing can eclipse the flare.
fn eclipseGlint(st:vec2f) -> vec3f {
    let a=g.satellite.xyz-g.eye.xyz;
    let b=g.star.xyz-g.eye.xyz;
    let d=length(a);
    let r=length(b);
    if g.satellite.w<=0.||d<=g.satellite.w||d>=r||r<=g.star.w {return vec3f(0.0);}
    let moon=a/d;
    let sun=b/r;
    let sine=g.satellite.w/d;
    let cosine=sqrt(max(0.,1.-sine*sine));
    let tangent=safeUnit(sun-moon*dot(sun,moon));
    let ray=moon*cosine+tangent*sine;
    let separation=length(ray-sun)*r/g.star.w;
    var weight=(1.-smoothstep(.50,1.08,separation))*smoothstep(.4,1.36,sine*r/g.star.w);
    let projected=g.clip*vec4f(ray,0.);
    if weight<=0.||projected.w<=0. {return vec3f(0.0);}
    let spot=0.5+vec2f(1,-1)*(0.5*projected.xy/projected.w+g.outputGrid.zw);
    weight*=1.-smoothstep(.45,.5,max(abs(spot.x-.5),abs(spot.y-.5)));
    let energy=textureSampleLevel(halo,linearFilter,spot,0).rgb;
    let power=smoothstep(.014,.56,luminance(energy));
    let aspect=vec2f(g.outputGrid.y/g.outputGrid.x,1.);
    let q=(st-spot)*aspect;
    let h=max(.002,1.3*g.outputGrid.y);
    let radius=length(q);
    let blade=exp(-abs(q.y)/h-abs(q.x)*5.7);
    let streak=exp(-abs(q.y)*78.-abs(q.x)*5.1);
    let glow=exp(-radius*9.5)+3.*exp(-radius*42.);
    let ghost=(st-.5+.76*(spot-.5))*aspect;
    let ghostRing=exp(-abs(length(ghost)-.065)*77.);
    let warm=vec3f(1.,.452,.155)*(.71*glow+3.7*blade+.56*streak);
    return weight*power*(warm+vec3f(.039,.071,.104)*ghostRing);
}
// @end
// The same stratified scatter and internal lens reflection as present.frag.
fn stellarGlare(st:vec2f,frag:vec2f) -> vec3f {
    let clip=g.clip*vec4f(g.star.xyz,1);
    if clip.w<=0.0 {return vec3f(0);}
    let axis=clip.xy*vec2f(0.5,-0.5)/clip.w;
    let delta=axis+0.5-st;
    let gate=1.0-smoothstep(0.48,0.84,max(abs(axis.x),abs(axis.y)));
    if gate<=0.0 {return vec3f(0);}
    var shaft=vec3f(0);
    let phase=fract(52.982*fract(dot(frag,vec2f(0.06711056,0.00583715))));
    for(var i=0;i<16;i++){
        let f=(f32(i)+phase)/16.0;
        let tap=st+delta*(f*0.52);
        let radiance=textureSampleLevel(halo,linearFilter,tap,0).rgb;
        let border=max(abs(tap.x-0.5),abs(tap.y-0.5));
        shaft+=min(radiance,vec3f(6))*(1.0-f)*(1.0-smoothstep(0.48,0.5,border));
    }
    let ghost=0.5-(st-0.5)*vec2f(0.73,0.85);
    let shift=vec2f(0.004,-0.006);
    let flare=textureSampleLevel(halo,linearFilter,ghost+shift,0).rgb+
        textureSampleLevel(halo,linearFilter,ghost-shift,0).rgb;
    let vignette=1.0-smoothstep(0.27,0.58,length(st-0.5));
    return gate*(shaft*vec3f(0.034,0.026,0.018)+min(flare,vec3f(7))*vec3f(0.006,0.009,0.012)*vignette);
}
// @end
// @else
fn focusBlur(uv: vec2f, center: vec4f, dist: f32) -> vec3f {
    let radius = min(13.0,g.focus.y*abs(1.0-g.focus.x/max(0.35,dist)));
    if radius<0.65 {return center.rgb;}
    let stepSize = 1.0/vec2f(textureDimensions(image));
    var total = center.rgb;
    var weight = 1.0;
    var dir = vec2f(1,0);
    for(var i=0;i<14;i++){
        let tap = at(uv+dir*radius*sqrt((f32(i)+1.0)/14.0)*stepSize);
        let w = 0.05+0.95*smoothstep(-0.02,0.0,tap.a-center.a);
        total += tap.rgb*w;
        weight += w;
        dir = mat2x2f(vec2f(-0.73737,0.67549),vec2f(-0.67549,-0.73737))*dir;
    }
    return total/weight;
}
// @end
@fragment fn present(s: Screen) -> @location(0) vec4f {
    let uv = s.uv;
    let src = at(uv);
    let dist = exp2(src.a*13.0)-1.0;
    var color = src.rgb;
// @if upscale
    let px = g.outputGrid.xy;
// @else
    let px = g.size.zw;
// @end
    if g.debug.x < 0.5 {
// @if cinematic
        color=shutter(s,src,dist,px);
        if g.lens.x>0.0 {color+=streak(uv)*g.lens.x;}
// @if stellar
        if g.star.w>0.0 && g.lens.x>0.0 {
            color+=stellarGlare(uv,vec2f(s.pos.x,f32(textureDimensions(image).y)-s.pos.y))*g.lens.x;
// @if satellite
            color+=eclipseGlint(uv)*g.lens.x;
// @end
        }
// @end
// @else
        if g.focus.y > 0.01 {color = focusBlur(uv,src,dist);}
        else if g.lens.y > 0.0 {
            let dx = vec2f(px.x,0);
            let dy = vec2f(0,px.y);
            let blur = 0.25*(at(uv+dx).rgb+at(uv-dx).rgb+at(uv+dy).rgb+at(uv-dy).rgb);
            color = max(vec3f(0),color+clamp(color-blur,-0.37*color,0.48*color)*g.lens.y);
        }
// @end
// @if bloom
        if g.lens.x > 0.0 {
            color += g.lens.x*(0.86*textureSampleLevel(halo,linearFilter,uv,0).rgb
                + 0.14*textureSampleLevel(highlights,linearFilter,uv,0).rgb);
        }
// @end
        let v = uv-0.5;
        let vignette = 1.0-g.grade.w*smoothstep(0.042,0.48,dot(v,v));
// @if exposure
        let scene = color*exp2(displayEV())*vignette;
        let grade = saturate(g.film.x);
        if grade<1.0 {
// @else
        let scene = color*exp2(g.grade.x)*vignette;
// @end
            color=filmic(scene);
            color=mix(vec3f(luminance(color)),color,g.grade.z);
            color=pow(max(color,vec3f(0)),vec3f(g.grade.y));
// @if cinematic
            let l=smoothstep(0.03,0.78,luminance(color));
            color*=mix(vec3f(0.82,0.99,1.075),vec3f(1.068,1.013,0.938),l);
            color+=vec3f(0.0013,0.0018,0.0038)*(1.0-l);
// @else
            color*=vec3f(1.015,1.005,0.987);
// @end
// @if exposure
        }
        if grade>0.0 {color=mix(color,filmGrade(scene),grade);}
// @end
    }
    color = pow(saturate(color),vec3f(1.0/2.2));
    if g.debug.z > 0.0 || g.cursor.w > 0.0 {
        let depth = textureLoad(depths,pixel(uv),0);
        let p = reconstruct(uv,depth);
        let width = fwidth(p.xz);
        if g.debug.z > 0.0 && actor(uv) < 0.5 {
            let line = 0.37*grid(p.xz,1.0,width)+0.42*grid(p.xz,5.0,width);
            let fade = (1.0-smoothstep(20.0,100.0,dist))*step(0.5,depth);
            color = mix(color,vec3f(0.71,0.78,0.86),line*fade);
        }
        if g.cursor.w > 0.0 {
            let d = distance(p.xz,g.cursor.xz);
            let edge = 1.0-smoothstep(0.012,0.035+0.0015*dist,abs(d-g.cursor.w));
            color = mix(color,vec3f(1,0.63,0.18),edge*0.91+0.094*step(d,g.cursor.w));
        }
    }
    if g.debug.y > 0.5 {
        let dx = vec2f(1.48*px.x,0);
        let dy = vec2f(0,1.48*px.y);
        let near = selected(uv+dx)+selected(uv-dx)+selected(uv+dy)+selected(uv-dy);
        if abs(near-4.0*selected(uv)) > 0.1 {color = mix(color,vec3f(1,0.637,0.187),0.92);}
    }
    let noise = fract(52.982*fract(dot(vec2f(s.pos.x,f32(textureDimensions(image).y)-s.pos.y),vec2f(0.06711056,0.00583715))));
    return vec4f(color+(noise-0.5)/255.0,1);
}
