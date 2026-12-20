// Match src/swell.rs. Each component of a vec2 is one wave train.
struct Trains {
    dx:vec2f, dz:vec2f, k:vec2f, a:vec2f, h:vec2f, phase:vec2f,
    alignment:f32, strain:f32,
}
fn swellTrains() -> Trains {
    var w: Trains;
    let angles=vec2f(g.swell.xy&vec2u(65535u))*(2.0*PI/65536.0);
    w.phase=vec2f(g.swell.xy>>vec2u(16u))*(2.0*PI/65536.0);
    w.dx=cos(angles);
    w.dz=sin(angles);
    w.k=(2.0*PI*50.0)/max(vec2f(1.0),vec2f(g.swell.zw&vec2u(8191u)));
    w.a=vec2f((g.swell.zw>>vec2u(13u))&vec2u(4095u))*0.001;
    w.h=w.a*vec2f(g.swell.zw>>vec2u(25u))*0.01;
    w.alignment=w.dx.x*w.dx.y+w.dz.x*w.dz.y;
    w.strain=dot(w.h,w.k);
    return w;
}
fn trainPhase(w: Trains,p: vec2f) -> vec2f {
    let local=p-g.eye.xz;
    return w.phase+w.k*(w.dx*local.x+w.dz*local.y);
}
// Horizontal inversion in phase space, with coupled Newton iterations
// for steep crests. See the same horizontal Jacobian in shaders/swell.glsl.
fn particlePhase(w: Trains,theta: vec2f) -> vec2f {
    var run=w.h*cos(theta);
    var x=theta-w.k*(run+w.alignment*run.yx);
    if w.strain>0.066 {
        for(var i=0;i<2;i++){
            run=w.h*cos(x);
            let e=x-theta+w.k*(run+w.alignment*run.yx);
            let factor=w.h*sin(x);
            let diag=1.0-w.k*factor;
            let off=w.alignment*w.k*factor.yx;
            x-=(diag.yx*e+off*e.yx)/(diag.x*diag.y-off.x*off.y);
            if w.strain<0.21 {break;}
        }
    }
    return x;
}

// Trace the nearest visible fold, even when a trough is below sea level
// or a crest rises above the camera. March from the amplitude envelope
// with a curvature-limited step, then bracket the hit before refinement.
fn swellHit(ray: vec3f,bed: f32) -> f32 {
    if g.lake.w < -0.5 {return bed;}
    let w=swellTrains();
    let y=g.eye.y-g.lake.x;
    let peak=w.a.x+w.a.y;
    if ray.y>=0.0 && y>=peak {return bed;}
    var waterline=bed;
    if ray.y < -0.00001 && y>0.0 {waterline=min(bed,y/-ray.y);}
    if peak<=0.00001 {return waterline;}
    var start=0.0;
    if y>peak {start=(y-peak)/-ray.y;}
    if start>=bed {return bed;}
    if start>=980.0 {return waterline;}
    var limit=min(980.0,bed);
    if ray.y>0.00001 {limit=min(limit,(peak-y)/ray.y);}
    let rate=w.k*(w.dx*ray.x+w.dz*ray.z);
    let phase=w.phase;
    let accel=dot(w.a,rate*rate)*(1.0+2.0*w.strain)+0.00003;
    let floorStep=0.022/max(max(abs(rate.x),abs(rate.y)),0.08);
    var t=start;
    var last=t;
    var error=0.0;
    for(var i=0;i<20;i++){
        let angle=particlePhase(w,phase+rate*t);
        let fade=1.0-smoothstep(230.0,980.0,t);
        var above=y+t*ray.y-dot(w.a,sin(angle))*fade;
        if above<=0.00016 {
            if above>=0.0 || i==0 {return min(bed,max(t,0.002));}
            var lo=last;
            var hi=t;
            for(var j=0;j<3;j++){
                let at=mix(lo,hi,clamp(error/(error-above),0.05,0.95));
                let theta=particlePhase(w,phase+rate*at);
                let diff=y+at*ray.y-dot(w.a,sin(theta))*(1.0-smoothstep(230.0,980.0,at));
                if diff>=0.0 {lo=at;error=diff;}
                else {hi=at;above=diff;}
            }
            return min(bed,max(0.002,mix(lo,hi,error/(error-above))));
        }
        if t>=limit {return waterline;}
        last=t;
        error=above;
        let v=ray.y-dot(w.a*cos(angle),rate)*fade;
        let root=sqrt(v*v+2.0*accel*above);
        let stepSize=select((root+v)/accel,2.0*above/max(root-v,1e-8),v<0.0);
        t=min(limit,t+max(floorStep,1.08*stepSize));
    }
    return waterline;
}

// @if storm_sky
// Four jittered neighbouring drops, with compact support and integral
// periods on the 128-second weather clock. The same seeds drive GLSL.
fn swellDrops(p: vec2f,footprint: f32) -> vec3f {
    let cell=vec2u(vec2i(floor(p)));
    let f=fract(p);
    var key=(cell.x+vec4u(0,1,0,1))*0x6cb06555u+
        (cell.y+vec4u(0,0,1,1))*0x967a889bu;
    let seed=stormHash(key);
    let cycles=176.0+floor(seed*114.0);
    let tick=g.weatherFlow.z*(cycles/128.0)+stormHash(key+0x34a7d61bu);
    let age=fract(tick);
    key+=vec4u(floor(tick)%cycles)*0xb21d9737u;
    let size=stormHash(key+0x9e3779b9u);
    let gain=smoothstep(vec4f(0),vec4f(0.18),1.18*g.weather.x-size)*
        smoothstep(vec4f(0),vec4f(0.022),age);
    let x=f.x-vec4f(0,1,0,1)-0.9*(stormHash(key+0x88fa13c7u)-0.5);
    let z=f.y-vec4f(0,0,1,1)-0.9*(stormHash(key+0x3e241d69u)-0.5);
    let r=sqrt(x*x+z*z);
    let width=0.013+0.012*age+0.48*footprint;
    let u=(r-0.018-age*(0.282+0.049*seed))/width;
    let v=u+1.93;
    let ring=u*exp(-u*u)+0.56*v*exp(-v*v);
    let envelope=gain*(1.0-smoothstep(vec4f(0.04),vec4f(0.93),age))*
        (1.0-smoothstep(vec4f(0.4),vec4f(0.49),r));
    let slopeGain=ring*envelope*0.0073/(width*max(vec4f(0.001),r));
    let radius=0.017+0.35*footprint;
    let core=r/radius;
    let lip=(r-0.017-0.30*age)/(0.63*radius);
    let arc=smoothstep(vec4f(0.03),vec4f(0.91),abs(0.69*x-0.72*z)/max(vec4f(0.001),r));
    let splash=(exp(-core*core)+0.54*arc*exp(-lip*lip))*
        (1.0-smoothstep(vec4f(0.028),vec4f(0.22),age));
    return vec3f(dot(x,slopeGain),dot(z,slopeGain),dot(splash,gain)*(0.017/radius));
}

fn swellRain(local: vec2f,dist: f32,incidence: f32) -> vec3f {
    if g.weather.x<=0.0 || dist>=26.0 {return vec3f(0);}
    let pixel=dist*g.size.w/max(0.28,sqrt(saturate(incidence)));
    let fade=(1.0-smoothstep(8.0,26.0,dist))*(1.0-smoothstep(0.014,0.059,pixel));
    if fade<=0.0 {return vec3f(0);}
    let impact=swellDrops(local*1.98,pixel*1.98);
    let turn=mat2x2f(0.8,0.6,-0.6,0.8);
    let small=swellDrops(turn*local*3.13+vec2f(7.23,31.04),pixel*3.13);
    return (impact+0.79*vec3f(small.xy*turn,small.z))*fade;
}
// @end

// The gap between the two nearest bubble centres gives a lace thread.
fn swellLace(p: vec2f,width: f32) -> f32 {
    let cell=floor(p);
    let f=fract(p);
    var nearest=vec2f(4.0);
    for(var y=-1;y<=1;y++){for(var x=-1;x<=1;x++){
        let d=vec2f(f32(x),f32(y));
        let jitter=vec2f(hash2D(cell+d),hash2D(cell+d+19.31));
        let rel=d+0.19+0.62*jitter-f;
        let r=dot(rel,rel);
        nearest=vec2f(min(nearest.x,r),min(nearest.y,max(nearest.x,r)));
    }}
    return 1.0-smoothstep(0.012,0.13+width,nearest.y-nearest.x);
}

// @if buoyancy
// Distance to the recent path of the two stern emitters. Older samples
// stay in world space so the wake bends round a turn and fades at rest.
fn sternWash(pos: vec2f,drift: vec2f,wavelet: vec2f,time: f32,dist: f32) -> vec2f {
    if g.wake.w==0u || dist>160.0 {return vec2f(0.0);}
    let delta=pos-bitcast<vec2f>(g.wake.xy);
    if dot(delta,delta)>69696.0 {return vec2f(0.0);}
    let heading=bitcast<f32>(g.wake.z);
    let front=vec2f(cos(heading),sin(heading));
    let speed=f32(g.wake.w&65535u)/512.0;
    let beam=f32(g.wake.w>>16u)/1024.0;
    let power=smoothstep(0.12,2.4,speed);
    let trailPos=delta+drift*0.42+wavelet*0.11;
    let fore=dot(trailPos,front);
    let across=abs(dot(trailPos,vec2f(-front.y,front.x)));
    let rim=beam*(1.68-0.045*abs(fore/beam-2.7));
    var bow=power*smoothstep(-1.0,1.8,fore)*(1.0-smoothstep(4.0,7.0,fore/beam));
    bow*=1.0-smoothstep(0.03,0.92,abs(across-rim)/beam);
    var wash=0.0;
    var last=vec2f(0.0);
    for(var i=0;i<4;i++){
        let word=g.trail[i];
        let sampleAt=vec2f(vec2i(vec2u(word&65535u,word>>16u)^vec2u(32768u))-vec2i(32768))/128.0;
        let dir=sampleAt-last;
        let len2=dot(dir,dir);
        let speedIn=smoothstep(0.015,7.0,len2);
        let t=clamp(dot(trailPos-last,dir)/max(0.0001,len2),0.0,1.0);
        let age=(f32(i)+t)*0.25;
        let d=length(trailPos-last-t*dir);
        let edgeAt=beam*(1.0+2.35*age);
        let curl=abs(d-edgeAt);
        let arms=1.0-smoothstep(0.04,beam*(0.62+age),curl);
        let foam=(1.0-smoothstep(0.15,beam*(1.26+1.3*age),d))*(1.0-age);
        let gain=(1.0-smoothstep(0.06,1.0,age))*speedIn;
        wash=max(wash,(0.93*arms+0.78*foam)*gain);
        last=sampleAt;
    }
    wash=max(wash*(1.0-smoothstep(0.03,1.1,fore/beam)),bow*0.73);
    if wash<0.008 {return vec2f(0.0);}
    let p=pos+drift*0.72+wavelet*0.24;
    let eddy=vec2f(valueNoise(p*1.72+time*0.22),valueNoise(p.yx*2.7-time*0.32))-0.5;
    let grain=p*5.7+eddy*1.65;
    let froth=valueNoise(grain+time*0.37);
    let beads=valueNoise(grain.yx*3.1-time*0.44);
    let lace=swellLace(grain*0.87,0.01);
    let vapor=wash+dot(eddy,vec2f(0.57,0.31))+(froth-0.5)*0.75+(beads-0.5)*0.45;
    let soft=smoothstep(0.0,0.38,wash)*(1.0-smoothstep(58.0,160.0,dist));
    return vec2f(soft*wash*0.55,soft*smoothstep(0.25,1.22,vapor)*(0.48+0.34*beads+0.32*lace));
}
// @end

fn swellColor(st: vec2f,ray: vec3f,dist: f32,thickness: f32,shade: f32) -> vec3f {
    let p=g.eye.xyz+ray*dist;
    let w=swellTrains();
    let angle=particlePhase(w,trainPhase(w,p.xz));
    let elevation=w.a*sin(angle);
    let run=cos(angle);
    let longSlope=w.a*w.k*run;
    var grad=vec2f(dot(w.dx,longSlope),dot(w.dz,longSlope));
    let compression=w.h*w.k*sin(angle);
    let strain=compression.x+compression.y-
        compression.x*compression.y*(1.0-w.alignment*w.alignment);
    let raised=(elevation.x+elevation.y)/max(0.001,w.a.x+w.a.y);
    let crest=mix(raised,strain/max(0.0001,w.strain),0.28);
    var skySun=1.0;
    var flash=vec3f(0.0);
// @if storm_sky
    skySun=stormVisibility();
    flash=stormFlash();
// @end
    let storm=1.0-skySun;
    let time=g.lake.y;
    let material=u32((g.lake.z-3.0)*4194304.0);
    let whitecaps=f32(material&127u)*0.02;
    let roughness=f32((material>>7u)&127u)*0.01;
    let clarity=max(0.01,f32(material>>14u)*0.01);
    let close=1.0-smoothstep(15.0,125.0,dist);
    let mid=1.0-smoothstep(72.0,390.0,dist);
    let agitation=smoothstep(0.012,0.42,dot(w.a,w.k));
    let wind=agitation*(0.63+0.41*saturate(g.sky.z)+0.49*storm);
    // Evaluate capillary detail in the moving particle coordinates.
    let drift=w.h*run;
    let local=p.xz-vec2f(dot(w.dx,drift),dot(w.dz,drift));
    let along=vec2f(w.dx.x,w.dz.x);
    let q=vec2f(dot(local,along),dot(local,vec2f(-along.y,along.x)));
    let advect=vec2f(0.73,0.19)*time;
    let broad=waterSlope(q*vec2f(0.29,0.18)+advect*0.27);
    let wake=q+broad*0.48;
    let chop=waterSlope(wake.yx*vec2f(0.37,0.86)+advect.yx*0.72).yx;
    let ripple=waterSlope((wake+chop*0.13)*vec2f(2.28,1.63)+advect*1.72);
    var shortWave=0.164*broad+mid*(0.128*chop+0.087*ripple);
    let curl=vec2f(dot(wake,vec2f(0.72,0.69)),dot(wake,vec2f(-0.69,0.72)));
    let crossWave=waterSlope(curl*vec2f(0.98,0.64)+0.22*ripple+advect*0.66);
    shortWave+=0.076*mid*vec2f(0.72*crossWave.x-0.69*crossWave.y,0.69*crossWave.x+0.72*crossWave.y);
    if close>0.0 {
        shortWave+=close*(0.047*waterSlope(q*vec2f(5.52,4.91)+advect*2.18)+
            0.026*waterSlope(q.yx*vec2f(12.63,19.1)+advect.yx*3.86).yx);
    }
    grad+=(along*shortWave.x+vec2f(-along.y,along.x)*shortWave.y)*wind;
    grad*=1.0-smoothstep(230.0,980.0,dist);
// @if storm_sky
    let drops=swellRain(local,dist,-ray.y+dot(ray.xz,grad));
    grad+=drops.xy;
// @end
    let n=safeUnit(vec3f(-grad.x,1.0,-grad.y));
    let nv=saturate(dot(n,-ray));
    let glancing=saturate(-ray.y);
    let f=0.0204+0.9796*fifthPower(1.0-max(nv,glancing*0.42));
    // Downward reflected directions see another wave.
    let r=reflect(ray,n);
    let open=smoothstep(-0.105,0.075,r.y);
    let sky=skyColor(safeUnit(vec3f(r.x,max(0.018,r.y),r.z)),1.85);
    var reflected=sky;
    if g.lake.w>0.5 {
        let projected=g.clip*vec4f(r.x,-r.y,r.z,0.0);
        let at=0.5+vec2f(0.5,-0.5)*projected.xy/max(0.01,projected.w);
        let spread=vec2f(0.0007,-0.0018-0.0037*(1.0-nv));
        let image=0.5*mirrorSample(at)+0.25*(mirrorSample(at+spread)+mirrorSample(at-spread));
        reflected=mix(sky,image,mirrorBorder(at,0.053));
    }
    let sun=skySun*shade;
    let directSun=sunlight()*sun;
    let diffuseSky=skyLight()*mix(vec3f(0.39,0.52,0.62),vec3f(0.11,0.18,0.27),storm)+flash;
    let light=saturate(dot(n,g.sun.xyz));
    let forward=fifthPower(saturate(dot(ray,g.sun.xyz)));
    let deep=linearize(g.water.rgb)*vec3f(0.36,0.43,0.65);
    let base=deep*(0.79*diffuseSky+directSun*(0.036+0.113*light));
    let rim=vec3f(0.012,0.23,0.186)*smoothstep(0.10,0.99,crest)*
        (diffuseSky*0.52+directSun*(0.019+0.21*forward));
    var scatter=base+rim;
    let path=max(0.0,thickness*mix(0.57,1.0,glancing));
    if path<57.0 {
        let deflect=g.clip*vec4f(n.x,0.0,n.z,0.0);
        var refractUV=clamp(st-deflect.xy*vec2f(0.047,-0.047)*saturate(thickness*0.43),vec2f(0.001),vec2f(0.999));
        let samplePos=reconstruct(refractUV,textureLoad(depthTex,screenPixel(refractUV),0));
        if samplePos.y>p.y || dot(samplePos-p,ray)<0.0 {refractUV=st;}
        let bed=tap(refractUV);
        let trans=exp(-vec3f(0.55,0.18,0.13)*(path/clarity));
        scatter=mix(scatter,bed,trans);
    }
    reflected=mix(base*1.65+0.083*sky,reflected,open);
    var result=mix(scatter,reflected,f);
    // Integrate unresolved waves into the specular width at distance.
    let h=safeUnit(g.sun.xyz-ray);
    let nh=saturate(dot(n,h));
    let vh=saturate(dot(-ray,h));
    let a2=square(0.78*roughness*roughness+0.014+0.072*(1.0-mid)+0.009*wind);
    let micro=a2/(PI*square((1.0-nh*nh)+nh*nh*a2));
    let sparkle=min(2.7,micro*(0.02+0.98*fifthPower(1.0-vh))/(4.0*max(nv,0.09)));
    result+=directSun*(sparkle*skySun*smoothstep(0.0,0.08,light));

// @if storm_sky
    let crown=0.68*skyLight()+0.19*directSun+0.92*flash;
    let skylight=safeUnit(vec3f(g.sun.xz-ray.xz,0.001)).xy;
    let rimFlash=0.25*max(0.0,dot(skylight,drops.xy))+0.056*length(drops.xy);
    result+=(drops.z+rimFlash)*crown*vec3f(0.85,0.96,1.0);
// @end
    let wet=0.76*(1.0-smoothstep(0.01,0.28,thickness*max(0.38,glancing)));
    let edge=crest+0.28*broad.x+0.22*chop.y+0.14*ripple.x+0.18*crossWave.y+0.02*storm;
    let breaking=smoothstep(0.61,1.13,edge)*min(1.3,wind*whitecaps);
    if max(breaking,wet)>0.006 && mid>0.0 {
        let bubbles=curl+advect*0.28+0.37*broad+0.184*chop+0.09*ripple;
        let grains=bubbles*vec2f(6.7,3.8);
        let warp=vec2f(valueNoise(grains*0.93),valueNoise(grains.yx*0.73+52.7));
        let swash=grains+2.7*warp+0.61*ripple;
        let coarse=valueNoise(bubbles*vec2f(2.0,0.89)+warp*0.51);
        let spray=valueNoise(swash*2.61+advect*0.41);
        let spume=valueNoise(swash*6.93-advect*0.22);
        let sheet=max(breaking,wet)+0.79*(coarse-0.53)+0.53*(spray-0.52)+0.31*(spume-0.5);
        let mask=smoothstep(0.13,0.96,sheet);
        var lace=0.20;
        if close>0.0 {lace=mix(lace,swellLace(swash,0.028*(1.0-close)),close);}
        let foam=mask*(0.46+0.47*spume)+lace*smoothstep(0.08,0.51,sheet)*0.53;
        let white=vec3f(0.78,0.89,0.97)*(diffuseSky+0.24*skyLight()+directSun*((0.22+0.78*light)/PI));
        result=mix(result,white,saturate(foam)*mid);
    }
// @if buoyancy
    let churn=sternWash(p.xz,local-p.xz,broad+0.4*chop,time,dist);
    let foamLight=diffuseSky+0.22*skyLight()+directSun*((0.26+0.74*light)/PI);
    result=mix(result,vec3f(0.10,0.44,0.48)*foamLight,churn.x);
    result=mix(result,vec3f(0.84,0.93,0.96)*foamLight,min(1.0,churn.y));
// @end
    return result;
}
