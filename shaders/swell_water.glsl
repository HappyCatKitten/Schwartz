vec2 slope(vec2 p);

// @if storm_sky
// Four candidate drops from the lattice nodes surrounding this particle.
// Centres jitter by at most .45 cell and each packet dies within .5 cell.
// Every cell completes an integer number of cycles per weather-clock wrap.
vec3 swellDrops(vec2 p,float footprint){
    uvec2 cell=uvec2(ivec2(floor(p)));
    vec2 f=fract(p);
    uvec4 key=(cell.x+uvec4(0,1,0,1))*0x6cb06555u+
        (cell.y+uvec4(0,0,1,1))*0x967a889bu;
    vec4 seed=stormHash(key);
    vec4 cycles=176.+floor(seed*114.);
    vec4 tick=uWeatherFlow.z*(cycles/128.)+stormHash(key+0x34a7d61bu);
    vec4 age=fract(tick);
    key+=uvec4(mod(floor(tick),cycles))*0xb21d9737u;
    vec4 size=stormHash(key+0x9e3779b9u);
    vec4 gain=smoothstep(.0,.18,1.18*uWeather.x-size)*smoothstep(.0,.022,age);
    vec4 x=f.x-vec4(0,1,0,1)-.9*(stormHash(key+0x88fa13c7u)-.5);
    vec4 z=f.y-vec4(0,0,1,1)-.9*(stormHash(key+0x3e241d69u)-.5);
    vec4 r=sqrt(x*x+z*z);
    // Expanding capillary crest followed by a weaker trough. Broaden the
    // packet over its pixel footprint while conserving the slope response.
    vec4 width=.013+.012*age+.48*footprint;
    vec4 u=(r-.018-age*(.282+.049*seed))/width;
    vec4 v=u+1.93;
    vec4 ring=u*exp(-u*u)+.56*v*exp(-v*v);
    vec4 envelope=gain*(1.-smoothstep(.04,.93,age))*(1.-smoothstep(.4,.49,r));
    vec4 slopeGain=ring*envelope*.0073/(width*max(vec4(.001),r));
    // A compact bright crown survives the first fraction of each impact.
    float radius=.017+.35*footprint;
    vec4 core=r/radius;
    vec4 lip=(r-.017-.30*age)/(.63*radius);
    vec4 arc=smoothstep(.03,.91,abs(.69*x-.72*z)/max(vec4(.001),r));
    vec4 splash=(exp(-core*core)+.54*arc*exp(-lip*lip))*(1.-smoothstep(.028,.22,age));
    return vec3(dot(x,slopeGain),dot(z,slopeGain),dot(splash,gain)*(.017/radius));
}

vec3 swellRain(vec2 local,float dist,float incidence) {
    if(uWeather.x<=0.||dist>=26.)return vec3(0.);
    float pixel=dist*uSize.w/max(.28,sqrt(sat(incidence)));
    float fade=(1.-smoothstep(8.,26.,dist))*(1.-smoothstep(.014,.059,pixel));
    if(fade<=0.)return vec3(0.);
    vec3 impact=swellDrops(local*1.98,pixel*1.98);
    mat2 turn=mat2(.8,.6,-.6,.8);
    vec3 small=swellDrops(turn*local*3.13+vec2(7.23,31.04),pixel*3.13);
    return (impact+.79*vec3(small.xy*turn,small.z))*fade;
}
// @end

// Elasticity at the crest tears a froth sheet into bubbles. Two distances
// to the moving cell centres give fine threads with a denser broken edge.
float swellLace(vec2 p,float width){
    vec2 cell=floor(p),f=fract(p);
    vec2 nearest=vec2(4.);
    for(int y=-1;y<=1;++y)for(int x=-1;x<=1;++x){
        vec2 d=vec2(x,y);
        vec2 jitter=vec2(hash(cell+d),hash(cell+d+19.31));
        vec2 rel=d+.19+.62*jitter-f;
        float r=dot(rel,rel);
        nearest=vec2(min(nearest.x,r),min(nearest.y,max(nearest.x,r)));
    }
    return 1.-smoothstep(.012,.13+width,nearest.y-nearest.x);
}

// @if buoyancy
// Distance to the recent path of the two stern emitters. Older samples
// stay in world space so the wake bends round a turn and fades at rest.
vec2 sternWash(vec2 pos,vec2 drift,vec2 wavelet,float time,float dist){
    if(uWake.w==0u || dist>160.0)return vec2(0.0);
    vec2 delta=pos-uintBitsToFloat(uWake.xy);
    if(dot(delta,delta)>69696.0)return vec2(0.0);
    float heading=uintBitsToFloat(uWake.z);
    vec2 front=vec2(cos(heading),sin(heading));
    float speed=float(uWake.w&65535u)/512.0;
    float beam=float(uWake.w>>16u)/1024.0;
    float power=smoothstep(0.12,2.4,speed);
    vec2 shift=delta+drift*0.42+wavelet*0.11;
    float fore=dot(shift,front);
    float across=abs(dot(shift,vec2(-front.y,front.x)));
    float rim=beam*(1.68-0.045*abs(fore/beam-2.7));
    float bow=power*smoothstep(-1.0,1.8,fore)*(1.0-smoothstep(4.0,7.0,fore/beam));
    bow*=1.0-smoothstep(0.03,0.92,abs(across-rim)/beam);
    float wash=0.0;
    vec2 last=vec2(0.0);
    for(int i=0;i<4;i++){
        uint word=uTrail[i];
        vec2 end=vec2(ivec2(uvec2(word&65535u,word>>16u)^uvec2(32768u))-ivec2(32768))/128.0;
        vec2 dir=end-last;
        float len2=dot(dir,dir);
        float speedIn=smoothstep(0.015,7.0,len2);
        float t=clamp(dot(shift-last,dir)/max(0.0001,len2),0.0,1.0);
        float age=(float(i)+t)*0.25;
        float d=length(shift-last-t*dir);
        float track=beam*(1.0+2.35*age);
        float curl=abs(d-track);
        float arms=1.0-smoothstep(0.04,beam*(0.62+age),curl);
        float foam=(1.0-smoothstep(0.15,beam*(1.26+1.3*age),d))*(1.0-age);
        float gain=(1.0-smoothstep(0.06,1.0,age))*speedIn;
        wash=max(wash,(0.93*arms+0.78*foam)*gain);
        last=end;
    }
    wash=max(wash*(1.0-smoothstep(0.03,1.1,fore/beam)),bow*0.73);
    if(wash<0.008)return vec2(0.0);
    vec2 p=pos+drift*0.72+wavelet*0.24;
    vec2 eddy=vec2(noise(p*1.72+time*0.22),noise(p.yx*2.7-time*0.32))-0.5;
    vec2 grain=p*5.7+eddy*1.65;
    float froth=noise(grain+time*0.37);
    float beads=noise(grain.yx*3.1-time*0.44);
    float lace=swellLace(grain*0.87,0.01);
    float vapor=wash+dot(eddy,vec2(0.57,0.31))+(froth-0.5)*0.75+(beads-0.5)*0.45;
    float soft=smoothstep(0.0,0.38,wash)*(1.0-smoothstep(58.0,160.0,dist));
    return vec2(soft*wash*0.55,soft*smoothstep(0.25,1.22,vapor)*(0.48+0.34*beads+0.32*lace));
}
// @end

vec3 swellColor(vec2 st,vec3 ray,float dist,float thickness,
                sampler2D mirrorMap,sampler2D depthMap,sampler2D colorMap){
    vec3 p=uEye.xyz+ray*dist;
    Trains w=swellTrains();
    vec2 angle=particlePhase(w,trainPhase(w,p.xz));
    vec2 elevation=w.a*sin(angle),run=cos(angle);
    vec2 g=w.a*w.k*run;
    vec2 grad=vec2(dot(w.dx,g),dot(w.dz,g));
    vec2 compression=w.h*w.k*sin(angle);
    float strain=compression.x+compression.y-
        compression.x*compression.y*(1.-w.alignment*w.alignment);
    float raised=(elevation.x+elevation.y)/max(.001,w.a.x+w.a.y);
    float crest=mix(raised,strain/max(.0001,w.strain),.28);
    float skySun=1.;
    vec3 flash=vec3(0.);
// @if storm_sky
    skySun=stormVisibility();
    flash=stormFlash();
// @end
    float storm=1.-skySun;
    float time=uLake.y;
    uint material=uint((uLake.z-3.)*4194304.);
    float whitecaps=float(material&127u)*.02;
    float roughness=float((material>>7u)&127u)*.01;
    float clarity=max(.01,float(material>>14u)*.01);
    float close=1.-smoothstep(15.,125.,dist);
    float mid=1.-smoothstep(72.,390.,dist);
    float agitation=smoothstep(.012,.42,dot(w.a,w.k));
    float wind=agitation*(.63+.41*sat(uSky.z)+.49*storm);
    // Evaluate the drift and capillary bands in the moving particle's
    // coordinates. The foam then travels with the crests as they steepen.
    vec2 drift=w.h*run;
    vec2 local=p.xz-vec2(dot(w.dx,drift),dot(w.dz,drift));
    vec2 along=vec2(w.dx.x,w.dz.x);
    vec2 q=vec2(dot(local,along),dot(local,vec2(-along.y,along.x)));
    vec2 advect=vec2(.73,.19)*time;
    vec2 broad=slope(q*vec2(.29,.18)+advect*.27);
    vec2 wake=q+broad*.48;
    vec2 chop=slope(wake.yx*vec2(.37,.86)+advect.yx*.72).yx;
    vec2 ripple=slope((wake+chop*.13)*vec2(2.28,1.63)+advect*1.72);
    vec2 shortWave=.164*broad+mid*(.128*chop+.087*ripple);
    vec2 curl=vec2(dot(wake,vec2(.72,.69)),dot(wake,vec2(-.69,.72)));
    vec2 crossWave=slope(curl*vec2(.98,.64)+.22*ripple+advect*.66);
    shortWave+=.076*mid*vec2(.72*crossWave.x-.69*crossWave.y,.69*crossWave.x+.72*crossWave.y);
    if(close>0.){
        shortWave+=close*(.047*slope(q*vec2(5.52,4.91)+advect*2.18)+
            .026*slope(q.yx*vec2(12.63,19.1)+advect.yx*3.86).yx);
    }
    grad+=(along*shortWave.x+vec2(-along.y,along.x)*shortWave.y)*wind;
    grad*=1.-smoothstep(230.,980.,dist);
// @if storm_sky
    vec3 drops=swellRain(local,dist,-ray.y+dot(ray.xz,grad));
    grad+=drops.xy;
// @end
    vec3 n=unit(vec3(-grad.x,1.,-grad.y));
    float nv=sat(dot(n,-ray)),glancing=sat(-ray.y);
    float f=.0204+.9796*pow5(1.-max(nv,glancing*.42));
    // A ray directed back into the water sees another wave, not the sky.
    vec3 r=reflect(ray,n);
    float open=smoothstep(-.105,.075,r.y);
    vec3 sky=skyColor(unit(vec3(r.x,max(.018,r.y),r.z)),1.85);
    vec3 reflected=sky;
    if(uLake.w>.5){
        vec4 projected=uClip*vec4(r.x,-r.y,r.z,0.);
        vec2 at=.5+.5*projected.xy/max(.01,projected.w);
        vec2 border=min(at,1.-at);
        float inside=smoothstep(.0,.053,min(border.x,border.y));
        vec2 spread=vec2(.0007,.0018+.0037*(1.-nv));
        vec3 image=.5*textureLod(mirrorMap,at,0.).rgb+
            .25*(textureLod(mirrorMap,at+spread,0.).rgb+textureLod(mirrorMap,at-spread,0.).rgb);
        reflected=mix(sky,image,inside);
    }

    float shade=texture(colorMap,st).a;
    float sun=skySun*shade;
    vec3 directSun=solar()*sun;
    vec3 diffuseSky=skyLight()*mix(vec3(.39,.52,.62),vec3(.11,.18,.27),storm)+flash;
    float light=sat(dot(n,uSun.xyz));
    float forward=pow5(sat(dot(ray,uSun.xyz)));
    vec3 deep=toLinear(uWater.rgb)*vec3(.36,.43,.65);
    vec3 base=deep*(.79*diffuseSky+directSun*(.036+.113*light));
    vec3 rim=vec3(.012,.23,.186)*smoothstep(.10,.99,crest)*
        (diffuseSky*.52+directSun*(.019+.21*forward));
    vec3 scatter=base+rim;
    float path=max(.0,thickness*mix(.57,1.,glancing));
    if(path<57.){
        vec4 deflect=uClip*vec4(n.x,0.,n.z,0.);
        vec2 refractUV=clamp(st-deflect.xy*.047*sat(thickness*.43),.001,.999);
        vec3 samplePos=reconstruct(refractUV,texture(depthMap,refractUV).r);
        if(samplePos.y>p.y||dot(samplePos-p,ray)<0.)refractUV=st;
        vec3 bed=texture(colorMap,refractUV).rgb;
        vec3 trans=exp(-vec3(.55,.18,.13)*(path/clarity));
        scatter=mix(scatter,bed,trans);
    }
    reflected=mix(base*1.65+.083*sky,reflected,open);
    vec3 result=mix(scatter,reflected,f);
    // Integrate unresolved waves into the specular width at distance.
    vec3 h=unit(uSun.xyz-ray);
    float nh=sat(dot(n,h)),vh=sat(dot(-ray,h));
    float a2=sq(.78*roughness*roughness+.014+.072*(1.-mid)+.009*wind);
    float micro=a2/(PI*sq((1.-nh*nh)+nh*nh*a2));
    float sparkle=min(2.7,micro*(.02+.98*pow5(1.-vh))/(4.*max(nv,.09)));
    result+=directSun*(sparkle*skySun*smoothstep(0.,.08,light));

// @if storm_sky
    vec3 crown=.68*skyLight()+.19*directSun+.92*flash;
    vec2 skylight=unit(vec3(uSun.xz-ray.xz,.001)).xy;
    float rimFlash=.25*max(.0,dot(skylight,drops.xy))+.056*length(drops.xy);
    result+=(drops.z+rimFlash)*crown*vec3(.85,.96,1.);
// @end
    float wet=.76*(1.-smoothstep(.01,.28,thickness*max(.38,glancing)));
    float edge=crest+.28*broad.x+.22*chop.y+.14*ripple.x+.18*crossWave.y+.02*storm;
    float breaking=smoothstep(.61,1.13,edge)*min(1.3,wind*whitecaps);
    if(max(breaking,wet)>.006&&mid>0.){
        // Advection, shear, erosion and a smaller bubble scale break up
        // the polygonal cell pattern at a grazing waterline.
        vec2 bubbles=curl+advect*.28+.37*broad+.184*chop+.09*ripple;
        vec2 grains=bubbles*vec2(6.7,3.8);
        vec2 warp=vec2(noise(grains*.93),noise(grains.yx*.73+52.7));
        vec2 swash=grains+2.7*warp+.61*ripple;
        float coarse=noise(bubbles*vec2(2.,.89)+warp*.51);
        float spray=noise(swash*2.61+advect*.41);
        float spume=noise(swash*6.93-advect*.22);
        float sheet=max(breaking,wet)+.79*(coarse-.53)+.53*(spray-.52)+.31*(spume-.5);
        float mask=smoothstep(.13,.96,sheet);
        float lace=.20;
        if(close>0.)lace=mix(lace,swellLace(swash,.028*(1.-close)),close);
        float foam=mask*(.46+.47*spume)+lace*smoothstep(.08,.51,sheet)*.53;
        vec3 white=vec3(.78,.89,.97)*(diffuseSky+.24*skyLight()+directSun*((.22+.78*light)/PI));
        result=mix(result,white,sat(foam)*mid);
    }
// @if buoyancy
    vec2 churn=sternWash(p.xz,local-p.xz,broad+0.4*chop,time,dist);
    vec3 fill=diffuseSky+0.22*skyLight()+directSun*((0.26+0.74*light)/PI);
    result=mix(result,vec3(0.10,0.44,0.48)*fill,churn.x);
    result=mix(result,vec3(0.84,0.93,0.96)*fill,min(1.0,churn.y));
// @end
    return result;
}
