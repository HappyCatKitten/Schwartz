// Both direct tracing and link recording use these exact proposals and weights.
struct DiffusePatch {
    reflectance: vec3f,
    p: vec3f,
    n: vec3f,
    t: vec3f,
    b: vec3f,
    turn: f32,
// @if card_guides
    origin: vec3f,
    weights: GuideWeights,
    aimed: i32,
    jitter: f32,
// @end
}

fn diffusePatch(card:vec2i) -> DiffusePatch {
    let id=card.x+512*card.y;
    if id>=i32(g.cardShape.w) {return DiffusePatch();}
    var record=vec4i(textureLoad(cardIndex,card,0)*255.0+0.5);
// @if layered_cards
    record.w &= 3;
// @end
    var n=vec3f(0);
    var center=vec3f(0);
    var color=vec3f(0);
    var weight=0.0;
    for(var i=0;i<4;i++){
        let q=vec2i(i&1,i>>1u);
        let albedo=textureLoad(cardBase,card*2+q,0);
        if albedo.a<=0.0 {continue;}
        let normal=textureLoad(cardNormal,card*2+q,0);
        n+=unpackNormal(normal.xy)*normal.b;
        center+=cardPoint(q,albedo.a,record.w)*normal.b;
        color+=albedo.rgb*albedo.rgb*normal.b;
        weight+=normal.b;
    }
    if weight<=0.0 || dot(n,n)<0.0625*weight*weight {return DiffusePatch();}
    let reflectance=min(color/weight,vec3f(0.98));
    if max(reflectance.r,max(reflectance.g,reflectance.b))<0.001 {return DiffusePatch();}
    let p=g.cardOrigin.xyz+(vec3f(record.xyz)+center/weight)/g.cardOrigin.w;
    n=normalize(n);
    let t=normalize(cross(select(vec3f(0,1,0),vec3f(1,0,0),abs(n.y)>0.94),n));
    let b=cross(n,t);
    // A fixed rotation is shared by all iterates at this sampleSite.
    let seed=u32(id)*747796405u+2891336453u;
    let turn=f32((seed^(seed>>16u))&65535u)*(1.0/65536.0);
// @if card_guides
    let rays=i32(g.cardBounce.y);
    let origin=p+n*(0.19/g.cardOrigin.w);
    let weights=guideWeights(origin,n);
    let threshold=0.0001+0.01*g.sunlight.w+0.001*g.sun.w;
    let confidence=smoothstep(0.0,threshold,weights.total*g.cardLo.w);
    let aimed=select(0,rays/3,confidence>fract(turn*13.217));
    let jitter=f32(seed>>16u)*(1.0/65536.0);
    return DiffusePatch(reflectance,p,n,t,b,turn,origin,weights,aimed,jitter);
// @else
    return DiffusePatch(reflectance,p,n,t,b,turn);
// @end
}

fn diffuseSample(sampleSite:DiffusePatch, i:i32, rays:i32) -> CardHit {
    let n=sampleSite.n;
// @if card_guides
    let broad=rays-sampleSite.aimed;
// @else
    let broad=rays;
// @end
    var ray:vec3f;
// @if card_guides
    if i>=broad {
        let j=f32(i-broad);
        let uv=fract(vec2f(sampleSite.turn,sampleSite.jitter)+vec2f(0.75487766,0.56984029)*j);
        ray=guideSample(sampleSite.origin,sampleSite.weights,(j+sampleSite.jitter)/f32(sampleSite.aimed),uv);
        if dot(n,ray)<=0.0 { return CardHit(); }
    } else
// @end
    {
        let r=(f32(i)+0.5)/f32(broad);
        let a=2.0*PI*fract(sampleSite.turn+f32(i)*0.61803398875);
        ray=n*sqrt(1.0-r)+(sampleSite.t*cos(a)+sampleSite.b*sin(a))*sqrt(r);
    }
    var hit=traceCards(sampleSite.p,n,ray,26.0,0.0,true);
    var w=hit.light.a;
// @if card_guides
    if sampleSite.aimed>0 && w>0.0 {
        let cosine=max(0.0,dot(n,ray))/PI;
        let density=f32(broad)*cosine+f32(sampleSite.aimed)*guidePdf(sampleSite.origin,ray,sampleSite.weights);
        w*=f32(rays)*cosine/max(1e-8,density);
    }
// @end
    hit.light.a=w;
    return hit;
}

fn diffuseResult(reflectance:vec3f, sum:vec3f, rays:i32) -> vec4f {
    let light=reflectance*(sum/f32(rays));
    let exponent=ceil(log2(max(0.0000152587890625,max(light.r,max(light.g,light.b)))));
    return vec4f(light*exp2(-exponent),(exponent+32.0)/255.0);
}

// One diffuse Jacobi iteration over a bounded range of projected cards.
// Fragment positions include the viewport origin, not a local slice index.
@fragment fn cardBounce(@builtin(position) pos:vec4f) -> @location(0) vec4f {
    let sampleSite=diffusePatch(vec2i(pos.xy));
    if all(sampleSite.reflectance==vec3f(0)) {return vec4f(0);}
    let rays=i32(g.cardBounce.y);
    var sum=vec3f(0);
    for(var i=0;i<rays;i++){
        let hit=diffuseSample(sampleSite,i,rays).light;
        sum+=hit.rgb*hit.a;
    }
    return diffuseResult(sampleSite.reflectance,sum,rays);
}
