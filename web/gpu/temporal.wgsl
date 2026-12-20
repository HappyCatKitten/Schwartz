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
// @end
// Gentle HDR compression keeps the energy of subpixel emitters.
fn compressColor(rgb: vec3f) -> vec3f {
    let c = rgb/(1.0+0.36*dot(rgb,vec3f(0.25,0.5,0.25)));
    return vec3f(dot(c,vec3f(0.25,0.5,0.25)),0.5*(c.r-c.b),0.25*(2.0*c.g-c.r-c.b));
}
fn expandColor(v: vec3f) -> vec3f {
    let x = v.x-v.z;
    return max(vec3f(0),vec3f(x+v.y,v.x+v.z,x-v.y))/max(1.0-0.36*v.x,0.0001);
}
// Cubic history color with five bilinear taps. Negative lobes never vote for depth.
fn sampleHistory(uv: vec2f) -> vec4f {
    let px = g.outputGrid.xy;
    let p = uv/px-0.5;
    let f = fract(p);
    let w0 = -0.67*f*(1.0-f)*(1.0-f);
    let w3 = -0.67*f*f*(1.0-f);
    let w2 = f*(0.67+f*(1.66-1.33*f));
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
    return vec4f(max(rgb/(w.x+w.y-w.x*w.y),vec3f(0)),c.a);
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
    var lo=vec3f(16);
    var hi=vec3f(-16);
    var nearZ=center.a;
    var farZ=center.a;
    var weight=0.0;
    var wide=vec3f(0);
    var wideWeight=0.0;
// @if upscale
    var nearestLayer=nearest;
// @end
    var front=vec3f(nearest,center.a);
    // Walk rows in bottom-up order to preserve previous-frame motion
    // references when equally distant foreground samples are available.
// @if supersample
    // Integrate in display pixels. The extra row and column sit on
    // the side nearest the subpixel centre for each jitter phase.
    let density=g.size.xy*texel;
    let dense=density.x>1.001;
    let extra=select(0,1,dense);
    let first=vec2i(-1)-select(vec2i(0),vec2i(extra),delta<vec2f(0));
    let last=first+vec2i(2+extra);
    let samples=f32((3+extra)*(3+extra));
    for(var y=last.y;y>=first.y;y--){
        for(var x=first.x;x<=last.x;x++){
// @else
    for(var y=1;y>=-1;y--){
        for(var x=-1;x<=1;x++){
// @end
            let shift=vec2f(f32(x),f32(y));
            let tap=sceneSample((nearest+shift)*g.size.zw);
// @if upscale
            if tap.a<nearZ {nearestLayer=nearest+shift;}
// @end
            nearZ=min(nearZ,tap.a);
            farZ=max(farZ,tap.a);
            let cc=compressColor(tap.rgb);
            let d=shift-delta;
            let r=max(0.0,1.0-select(0.87,1.34,g.lens.z>0.0)*dot(d,d));
            let w=r*r*(1.0-0.12*smoothstep(0.002,0.06,abs(tap.a-center.a)));
            if dot(d,d)<0.85 && tap.a<front.z-0.002 {front=vec3f(nearest+shift,tap.a);}
            let cone=max(0.0,1.0-0.92*dot(d,d));
            var broad=cone*cone;
// @if stellar
            // Positive pixel footprint, including near-centre jitter phases.
            if g.star.w>0.0 {broad=exp2(-2.61*dot(d,d));}
// @end
// @if supersample
            if dense {
                let sub=d/density;
                broad=exp2(-1.91*dot(sub,sub));
            }
// @end
            wide+=cc*broad;
            wideWeight+=broad;
            sum+=cc*w;
            weight+=w;
            total+=cc;
            moment+=cc*cc;
            lo=min(lo,cc);
            hi=max(hi,cc);
        }
    }
    var now=sum/max(weight,1.e-5);
// @if stellar
    let coverage=select(0.0,0.42+0.58*smoothstep(0.04,0.40,hi.x-lo.x),g.star.w>0.0);
    now=mix(now,wide/wideWeight,coverage);
// @end
// @if supersample
    if dense {now=wide/wideWeight;}
// @end
    let spatial=vec4f(expandColor(now),center.a);
    if g.lens.z<=0.0 {return spatial;}
    var point=cameraPoint(lookup,front.z);
    var reactive=0.0;
    var rigid=false;
// @if upscale
    let coord=clamp(vec2i(front.xy),vec2i(0),vec2i(g.size.xy)-1);
    let label=textureLoad(labels,coord,0);
    let record=u32(label.a*255.0+0.5);
    reactive=smoothstep(0.04,0.40,label.b);
    // Reject newly uncovered pixels near a moving silhouette.
    let layer=clamp(vec2i(nearestLayer),vec2i(0),vec2i(g.size.xy)-1);
    let nearRecord=u32(textureLoad(labels,layer,0).a*255.0+0.5);
    if nearZ<front.z-0.004 && ((nearRecord>=3u && nearRecord<=194u) || nearRecord==255u) {return spatial;}
    if ((record>=3u && record<=194u) || record==255u) && (g.lake.z<0.5 || abs(point.y-g.lake.x)>0.02) {
        if record>194u || center.a>front.z+0.002 {return spatial;}
        rigid=true;
        let idx=3u*(record-3u);
        let p=vec4f(point,1);
        point=vec3f(dot(g.motion[idx],p),dot(g.motion[idx+1u],p),dot(g.motion[idx+2u],p));
    }
// @end
    let prev=g.previous*vec4f(point,1);
    if prev.w<=0.0 {return spatial;}
    let q=previousUV(prev);
    if any(abs(q-0.5)>vec2f(0.5)-0.5*texel) {return spatial;}
    let motion=length((s.uv-q)/texel);
    var old: vec4f;
    if motion<0.025 {
        old=textureLoad(history,vec2i(s.uv/texel),0);
    } else {
        old=sampleHistory(q);
    }
    let slope=(q*2.0-1.0)*vec2f(texel.y/texel.x,1);
    let invFov=length(vec3f(g.previous[0].y,g.previous[1].y,g.previous[2].y));
    let expected=log2(1.0+prev.w*sqrt(1.0+dot(slope,slope)/max(0.001,invFov*invFov)))/13.0;
    // A jittering silhouette can alternate between two valid layers.
    let layered=smoothstep(0.008,0.04,farZ-nearZ);
    let speed=mix(smoothstep(0.05,1.4,motion),smoothstep(0.15,4.0,motion),layered);
    let gap=max(nearZ-old.a,old.a-farZ);
    let absent=smoothstep(0.001,0.007,gap);
    var reject=smoothstep(0.0015,0.008,abs(expected-old.a))*select(mix(absent,1.0,speed),1.0,rigid);
    now=mix(now,wide/wideWeight,0.60*smoothstep(0.16,1.3,motion));
// @if stellar
    if coverage>0.0 {
        // A thin collector alternates between two valid depth layers.
        if !rigid {reject*=1.0-0.86*layered*(1.0-absent)*(1.0-smoothstep(1.0,5.0,motion));}
        // Suppress negative lobes next to very bright lights.
        let impulse=smoothstep(0.5,1.8,hi.x-lo.x);
        if impulse>0.0 && motion>=0.025 {
            old=vec4f(mix(old.rgb,oldSample(q).rgb,0.78*impulse),old.a);
        }
    }
// @end
    let prior=compressColor(old.rgb);
// @if supersample
    let mean=total/samples;
    let sigma=sqrt(abs(moment/samples-mean*mean));
// @else
    let mean=total/9.0;
    let sigma=sqrt(abs(moment/9.0-mean*mean));
// @end
    let radius=sigma*mix(2.42,1.55,speed)+0.002;
    let lower=max(lo-0.001,mean-radius);
    let upper=min(hi+0.001,mean+radius);
    let mid=0.5*(upper+lower);
    var clipped=clipToBox(mid,prior-mid,0.5*(upper-lower));
    var change=smoothstep(0.024,0.23,abs(prior.x-now.x)-sigma.x*mix(2.32,1.23,speed));
    // A subpixel bar can miss an entire 3x3 between phases. Consult
    // four more taps only for outliers on a continuous layer.
    if any(abs(prior-mid)>max(0.5*(upper-lower),vec3f(0.001))) && motion<1.6 && reject<0.95 && gap<0.005 {
        let tx=vec2f(2,0);
        let a=sceneSample((nearest+tx)*g.size.zw);
        let b=sceneSample((nearest-tx)*g.size.zw);
        let c=sceneSample((nearest+tx.yx)*g.size.zw);
        let d=sceneSample((nearest-tx.yx)*g.size.zw);
        let l=compressColor(min(min(a,b),min(c,d)).rgb);
        let h=compressColor(max(max(a,b),max(c,d)).rgb);
        let spread=max(h.x-lo.x,hi.x-l.x);
        let outside=max(center.a-min(min(a.a,b.a),min(c.a,d.a)),max(max(a.a,b.a),max(c.a,d.a))-center.a);
        let support=smoothstep(0.04,0.25,spread/(0.025+abs(prior.x-now.x)))*
            (1.0-smoothstep(0.15,1.6,motion))*(1.0-smoothstep(0.004,0.007,outside));
        clipped=mix(clipped,prior,support);
        change*=1.0-support;
    }
    var confidence=(1.0-reject)*(1.0-(0.60+0.25*reactive)*change);
    let surfaceKeep=mix(1.0,0.65,smoothstep(0.05,0.95,motion));
    let layeredKeep=mix(1.0,0.91,smoothstep(0.3,5.0,motion));
    confidence*=mix(surfaceKeep,layeredKeep,layered)*mix(1.0,0.65,smoothstep(3.0,16.0,motion));
    let scale=min(1.0,texel.x*g.size.x);
    let phase=dot(delta,delta)-0.155;
    var keep=clamp(g.lens.z+0.053+mix(0.51,0.19,scale)*phase,0.6,0.974)*confidence;
// @if stellar
    if coverage>0.0 {
        let stable=(1.0-reject)*(1.0-change)*smoothstep(0.10,0.65,hi.x-lo.x);
        keep=mix(keep,max(keep,g.lens.z*0.93),stable*(1.0-smoothstep(1.0,5.0,motion)));
    }
// @end
    return vec4f(expandColor(mix(now,clipped,keep)),center.a);
}
