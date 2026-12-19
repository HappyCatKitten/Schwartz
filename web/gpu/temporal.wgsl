// The previous pass wrote scene-linear RGBA16F and log2(1 + distance)/13.
// Public camera transforms are shared with OpenGL. Here screen UV starts
// at the upper left and the history texture is in upper-left coordinates.
@group(0) @binding(1) var currentFrame: texture_2d<f32>;
@group(0) @binding(2) var linearFilter: sampler;
@group(0) @binding(3) var history: texture_2d<f32>;
fn previousUV(clip: vec4f) -> vec2f {
    return clip.xy / clip.w * vec2f(0.5,-0.5) + 0.5;
}
fn sceneSample(uv: vec2f) -> vec4f {
    return textureSampleLevel(currentFrame,linearFilter,uv,0);
}
fn oldSample(uv: vec2f) -> vec4f {
    return textureSampleLevel(history,linearFilter,uv,0);
}
fn cameraPoint(uv: vec2f, alpha: f32) -> vec3f {
    let dir = safeUnit(reconstruct(uv,0.98)-g.eye.xyz);
    return g.eye.xyz + dir*(exp2(13.0*alpha)-1.0);
}
fn clipToBox(center: vec3f, diff: vec3f, radius: vec3f) -> vec3f {
    let ratio = abs(diff)/max(radius,vec3f(0.001));
    return center + diff/max(1.0,max(ratio.x,max(ratio.y,ratio.z)));
}
// @if upscale
@group(0) @binding(4) var labels: texture_2d<f32>;
fn compressColor(rgb: vec3f) -> vec3f {
    let c = rgb/(1.0+dot(rgb,vec3f(0.25,0.5,0.25)));
    return vec3f(dot(c,vec3f(0.25,0.5,0.25)),0.5*(c.r-c.b),0.25*(2.0*c.g-c.r-c.b));
}
fn expandColor(v: vec3f) -> vec3f {
    let x = v.x-v.z;
    return max(vec3f(0),vec3f(x+v.y,v.x+v.z,x-v.y))/max(1.0-v.x,0.004);
}
// Approximate a cubic history lookup with five bilinear taps. Use the
// nearest neighbour depth at disocclusions to avoid dragging silhouettes.
fn sampleHistory(uv: vec2f) -> vec4f {
    let px = g.outputGrid.xy;
    let p = uv/px-0.5;
    let f = fract(p);
    let w0 = -0.5*f*(1.0-f)*(1.0-f);
    let w3 = -0.5*f*f*(1.0-f);
    let w2 = f*(0.5+f*(2.0-1.5*f));
    let w = 1.0-w0-w3;
    let p0 = (floor(p)-0.5)*px;
    let p3 = p0+3.0*px;
    let pivot = p0+(1.0+w2/w)*px;
    let c = oldSample(pivot);
    let a = oldSample(vec2f(p0.x,pivot.y));
    let b = oldSample(vec2f(p3.x,pivot.y));
    let d = oldSample(vec2f(pivot.x,p0.y));
    let e = oldSample(vec2f(pivot.x,p3.y));
    let rgb = w.x*w.y*c.rgb + w.y*(w0.x*a.rgb+w3.x*b.rgb) + w.x*(w0.y*d.rgb+w3.y*e.rgb);
    let depth = min(c.a,min(min(a.a,b.a),min(d.a,e.a)));
    return vec4f(max(rgb/(w.x+w.y-w.x*w.y),vec3f(0)),mix(c.a,depth,0.7));
}
@fragment fn temporal(s: Screen) -> @location(0) vec4f {
    let texel = g.outputGrid.xy;
    let jitter = g.outputGrid.zw * vec2f(1,-1);
    let lookup = s.uv-jitter;
    let sampleAt = lookup*g.size.xy;
    let nearest = floor(sampleAt)+0.5;
    let delta = sampleAt-nearest;
    let center = sceneSample(nearest*g.size.zw);
    if g.lens.z<=0.0 && dot(jitter,jitter)==0.0 && all(abs(g.size.xy*texel-1.0)<vec2f(0.0001)) {
        return center;
    }
    var total=vec3f(0);
    var moment=vec3f(0);
    var sum=vec3f(0);
    var lo=vec3f(2);
    var hi=vec3f(-2);
    var weight=0.0;
    var front=vec3f(nearest,center.a);
    // Walk rows in bottom-up order to preserve previous-frame motion
    // references when equally distant foreground samples are available.
    for(var y=1;y>=-1;y--){
        for(var x=-1;x<=1;x++){
            let shift=vec2f(f32(x),f32(y));
            let tap=sceneSample((nearest+shift)*g.size.zw);
            let cc=compressColor(tap.rgb);
            let d=shift-delta;
            let r=max(0.0,1.0-select(0.87,0.96,g.lens.z>0.0)*dot(d,d));
            let w=r*r*(1.0-0.24*smoothstep(0.002,0.06,abs(tap.a-center.a)));
            if dot(d,d)<0.85 && tap.a<front.z-0.002 {front=vec3f(nearest+shift,tap.a);}
            sum+=cc*w;
            weight+=w;
            total+=cc;
            moment+=cc*cc;
            lo=min(lo,cc);
            hi=max(hi,cc);
        }
    }
    let now=sum/max(weight,1.e-5);
    let spatial=vec4f(expandColor(now),center.a);
    if g.lens.z<=0.0 {return spatial;}
    var point=cameraPoint(lookup,front.z);
    let coord=clamp(vec2i(front.xy),vec2i(0),vec2i(g.size.xy)-1);
    let record=u32(textureLoad(labels,coord,0).a*255.0+0.5);
    if record>=3u && (g.lake.z<0.5 || abs(point.y-g.lake.x)>0.02) {
        if record>194u {return spatial;}
        let idx=3u*(record-3u);
        let p=vec4f(point,1);
        point=vec3f(dot(g.motion[idx],p),dot(g.motion[idx+1u],p),dot(g.motion[idx+2u],p));
    }
    let prev=g.previous*vec4f(point,1);
    if prev.w<=0.0 {return spatial;}
    let q=previousUV(prev);
    if any(abs(q-0.5)>vec2f(0.5)-0.5*texel) {return spatial;}
    let old=sampleHistory(q);
    let motion=length((s.uv-q)/texel);
    let slope=(q*2.0-1.0)*vec2f(texel.y/texel.x,1);
    let invFov=length(vec3f(g.previous[0].y,g.previous[1].y,g.previous[2].y));
    let expected=log2(1.0+prev.w*sqrt(1.0+dot(slope,slope)/max(0.001,invFov*invFov)))/13.0;
    let reject=smoothstep(0.001,0.009,max(expected-old.a,0.009*(old.a-expected)));
    let prior=compressColor(old.rgb);
    let mean=total/9.0;
    let sigma=sqrt(abs(moment/9.0-mean*mean));
    let radius=sigma*mix(1.93,1.68,smoothstep(0.5,24.0,motion))+0.002;
    let lower=max(lo-0.001,mean-radius);
    let upper=min(hi+0.001,mean+radius);
    let mid=0.5*(upper+lower);
    let clipped=clipToBox(mid,prior-mid,0.5*(upper-lower));
    let reactive=smoothstep(0.022,0.23,abs(prior.x-now.x)-sigma.x);
    let confidence=(1.0-reject)*(1.0-0.74*reactive)*mix(1.0,0.51,smoothstep(0.35,14.0,motion));
    let keep=clamp(g.lens.z+0.72*(dot(delta,delta)-0.146),0.55,0.96)*confidence;
    return vec4f(expandColor(mix(now,clipped,keep)),center.a);
}
// @else
@fragment fn temporal(s: Screen) -> @location(0) vec4f {
    let now=sceneSample(s.uv);
    if g.lens.z<0.01 {return now;}
    let prev=g.previous*vec4f(cameraPoint(s.uv,now.a),1);
    if prev.w<=0.0 {return now;}
    let q=previousUV(prev);
    if any(abs(q-0.5)>vec2f(0.5)) {return now;}
    let old=oldSample(q);
    let motion=length((s.uv-q)*g.size.xy);
    let reject=smoothstep(0.003,0.038,abs(now.a-old.a));
    var lo=now.rgb;
    var hi=now.rgb;
    for(var i=0;i<8;i++){
        let k=i+i/4;
        let delta=vec2f(f32(k%3-1),f32(k/3-1));
        let color=sceneSample(s.uv+delta*g.size.zw).rgb;
        lo=min(lo,color);
        hi=max(hi,color);
    }
    let mid=(lo+hi)*0.5;
    let clipped=clipToBox(mid,old.rgb-mid,0.56*(hi-lo)+0.005);
    let keep=(1.0-0.85*reject)*g.lens.z*mix(1.0,0.57,smoothstep(1.0,29.0,motion));
    return vec4f(mix(now.rgb,clipped,keep),now.a);
}
// @end
