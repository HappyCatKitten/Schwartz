
// The same preorder hierarchy as src/ray_mesh. A branch miss jumps to its
// escape index, so even an arbitrarily deep tree uses constant local storage.
@group(0) @binding(121) var<storage,read> meshTree:array<vec4f>;
struct MeshContact {
    distance:f32, uv:vec2f, index:i32,
    visits:u32, tests:u32
}
fn meshRecord(index:u32)->u32 {
    return 1u+2u*u32(meshTree[0].x)+4u*index;
}
fn meshWinding(i:u32)->vec3f {
    let a=meshTree[i].xyz;
    let n=cross(meshTree[i+1u].xyz-a,meshTree[i+2u].xyz-a);
    let extent=max(max(abs(n.x),abs(n.y)),abs(n.z));
    if extent==0. {return vec3f(0);}
    return normalize(n/extent);
}
fn meshBoxes(p:vec3f,d:vec3f,inv:vec3f,lo:vec3f,hi:vec3f,tMin:f32,tMax:f32)->bool {
    let flat=d==vec3f(0);
    if any(((p<lo)|(p>hi))&flat) {return false;}
    let a=(lo-p)*inv;
    let b=(hi-p)*inv;
    let nearT=select(min(a,b),vec3f(tMin),flat);
    let farT=select(max(a,b),vec3f(tMax),flat);
    return max(max(nearT.x,nearT.y),max(nearT.z,tMin))<=
           min(min(farT.x,farT.y),min(farT.z,tMax));
}
// Project along the largest component of the ray. Reversing a shared
// edge negates the same two products, avoiding independent plane tolerances.
fn meshTurn(a:vec2f,b:vec2f)->f32 {
    let products=a*b.yx;
    return products.x-products.y;
}
// Compare almost coincident planes at a common nearby point. Solving for
// a small residual avoids throwing away all sub-ULP depth separation when
// the two full distances round to the same float.
fn meshResidual(k:u32,q:vec3f,d:vec3f)->f32 {
    let a=meshTree[k].xyz;
    let n=cross(meshTree[k+1u].xyz-a,meshTree[k+2u].xyz-a);
    // Canonicalize the plane normal so that different areas on the same
    // aligned sheet have identical residuals, including reversed winding.
    let m=abs(n);
    let pivot=select(select(0u,1u,m.y>m.x),2u,m.z>max(m.x,m.y));
    if n[pivot]==0. {return 0.;}
    var axis=n/n[pivot];
    axis[pivot]=1.;
    let s=dot(axis,d);
    if s==0. {return 0.;}
    return dot(a-q,axis)/s;
}
fn meshCast(p:vec3f,d:vec3f,tMin:f32,tMax:f32,first:bool)->MeshContact {
    var hit=MeshContact(tMax,vec2f(0),-1,0u,0u);
    let nodes=u32(meshTree[0].x);
    if nodes==0u {return hit;}
    let mag=abs(d);
    let z=select(select(0u,1u,mag.y>mag.x),2u,mag.z>max(mag.x,mag.y));
    let x=(z+1u)%3u;
    let y=(z+2u)%3u;
    let skew=vec2f(d[x],d[y])/d[z];
    let inv=vec3f(1)/select(d,vec3f(1),d==vec3f(0));
    var i=0u;
    while i<nodes {
        let low=meshTree[1u+2u*i];
        let high=meshTree[2u+2u*i];
        hit.visits++;
        i++;
        let upper=min(tMax,hit.distance+abs(hit.distance)*0.000002);
        if !meshBoxes(p,d,inv,low.xyz,high.xyz,tMin,upper) {
            if low.w<0. {i=u32(high.w);}
            continue;
        }
        if low.w<0. {continue;}
        for(var k=u32(low.w);k<u32(high.w);k++){
            hit.tests++;
            let base=1u+2u*nodes+4u*k;
            let a=meshTree[base].xyz-p;
            let b=meshTree[base+1u].xyz-p;
            let c=meshTree[base+2u].xyz-p;
            let pa=vec2f(a[x],a[y])-skew*a[z];
            let pb=vec2f(b[x],b[y])-skew*b[z];
            let pc=vec2f(c[x],c[y])-skew*c[z];
            let edge=vec3f(meshTurn(pb,pc),meshTurn(pc,pa),meshTurn(pa,pb));
            if any(edge<vec3f(0))&&any(edge>vec3f(0)) {continue;}
            let det=edge.x+edge.y+edge.z;
            if det==0. {continue;}
            let weights=edge/det;
            let t=dot(weights,vec3f(a[z],b[z],c[z]))/d[z];
            if t<tMin||t>tMax {continue;}
            if hit.index>=0 {
                let tolerance=abs(hit.distance)*0.000002;
                if t>hit.distance+tolerance {continue;}
                if abs(t-hit.distance)<=tolerance {
                    let q=p+hit.distance*d;
                    let old=meshResidual(meshRecord(u32(hit.index)),q,d);
                    let next=meshResidual(base,q,d);
                    if next>=old {continue;}
                }
            }
            hit.distance=t;
            hit.index=i32(k);
            hit.uv=weights.yz;
            if first {return hit;}
        }
    }
    return hit;
}
