// One diffuse Jacobi iteration over a bounded range of projected cards.
// Fragment positions include the viewport origin, not a local slice index.
@fragment fn cardBounce(@builtin(position) pos:vec4f) -> @location(0) vec4f {
    let card=vec2i(pos.xy);
    let id=card.x+512*card.y;
    if id>=i32(g.cardShape.w) {return vec4f(0);}
    let record=vec4i(textureLoad(cardIndex,card,0)*255.0+0.5);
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
    if weight<=0.0 || dot(n,n)<0.0625*weight*weight {return vec4f(0);}
    let reflectance=min(color/weight,vec3f(0.98));
    if max(reflectance.r,max(reflectance.g,reflectance.b))<0.001 {return vec4f(0);}
    let p=g.cardOrigin.xyz+(vec3f(record.xyz)+center/weight)/g.cardOrigin.w;
    n=normalize(n);
    let t=normalize(cross(select(vec3f(0,1,0),vec3f(1,0,0),abs(n.y)>0.94),n));
    let b=cross(n,t);
    // A fixed rotation is shared by all iterates at this patch.
    let seed=u32(id)*747796405u+2891336453u;
    let turn=f32((seed^(seed>>16u))&65535u)*(1.0/65536.0);
    let rays=i32(g.cardBounce.y);
// @if card_guides
    let origin=p+n*(0.19/g.cardOrigin.w);
    let weights=guideWeights(origin,n);
    let threshold=0.0001+0.01*g.sunlight.w+0.001*g.sun.w;
    let confidence=smoothstep(0.0,threshold,weights.total*g.cardLo.w);
    let aimed=select(0,rays/3,confidence>fract(turn*13.217));
    let broad=rays-aimed;
    let jitter=f32(seed>>16u)*(1.0/65536.0);
// @else
    let broad=rays;
// @end
    var sum=vec3f(0);
    for(var i=0;i<rays;i++){
        var ray:vec3f;
// @if card_guides
        if i>=broad {
            let j=f32(i-broad);
            let uv=fract(vec2f(turn,jitter)+vec2f(0.75487766,0.56984029)*j);
            ray=guideSample(origin,weights,(j+jitter)/f32(aimed),uv);
            if dot(n,ray)<=0.0 { continue; }
        } else
// @end
        {
            let r=(f32(i)+0.5)/f32(broad);
            let a=2.0*PI*fract(turn+f32(i)*0.61803398875);
            ray=n*sqrt(1.0-r)+(t*cos(a)+b*sin(a))*sqrt(r);
        }
        let hit=traceCards(p,n,ray,26.0,0.0,true).light;
        var w=hit.a;
// @if card_guides
        if aimed>0 && w>0.0 {
            let cosine=max(0.0,dot(n,ray))/PI;
            let density=f32(broad)*cosine+f32(aimed)*guidePdf(origin,ray,weights);
            w*=f32(rays)*cosine/max(1e-8,density);
        }
// @end
        sum+=hit.rgb*w;
    }
    let light=reflectance*(sum/f32(rays));
    let exponent=ceil(log2(max(0.0000152587890625,max(light.r,max(light.g,light.b)))));
    return vec4f(light*exp2(-exponent),(exponent+32.0)/255.0);
}
