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
// The cinematic lens handles defocus in the shutter pass.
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
