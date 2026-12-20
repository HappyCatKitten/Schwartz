// Streamed mesh payloads stay in native 48-byte vertex / u32 index format.
// The staging map has one entry per reserved compacted row. Every member
// of one indirect command uses the same page, including after HZ compaction.
struct VisibleInstance {
    r0: vec4f,
    r1: vec4f,
    r2: vec4f,
    tintID: vec4f,
    surface: vec4f,
}
@group(0) @binding(8) var<storage, read> pageWords: array<u32>;
@group(0) @binding(9) var<storage, read> visibleInstances: array<VisibleInstance>;
@group(0) @binding(10) var<storage, read> pageRows: array<vec4u>;
@group(0) @binding(11) var identities: texture_2d<u32>;

fn pageVertex(page: vec4u, corner: u32, actor: VisibleInstance) -> Vertex {
    let k = page.x + pageWords[page.y + corner] * 12u;
    return Vertex(
        bitcast<vec3f>(vec3u(pageWords[k], pageWords[k+1], pageWords[k+2])),
        bitcast<vec3f>(vec3u(pageWords[k+3], pageWords[k+4], pageWords[k+5])),
        bitcast<vec2f>(vec2u(pageWords[k+6], pageWords[k+7])),
        bitcast<vec4f>(vec4u(pageWords[k+8], pageWords[k+9], pageWords[k+10], pageWords[k+11])),
        actor.r0,actor.r1,actor.r2,actor.tintID,actor.surface
    );
}
struct Identity {
    @invariant @builtin(position) pos: vec4f,
    @location(0) @interpolate(flat) key: vec2u,
// @if cutout
    @location(1) uv: vec2f,
    @location(2) @interpolate(flat) style: f32,
// @end
}
// Pull indices in the vertex shader. All three invocations know the local
// triangle number, without requiring the optional primitive-index feature.
// @if visibility_batching
@vertex fn visibilityId(@location(0) item: vec4u, @builtin(vertex_index) vertex: u32) -> Identity {
    // The upper bits stay zero for ordinary rows. Packed instances preserve
    // both the original compacted row and the triangle index within the page.
    var page = item;
    var corner = vertex;
    let length = item.z>>23u;
    if length!=0u {
        if vertex>=length*3u {
            var tail: Identity;
            tail.pos = vec4f(0,0,2,1);
            return tail;
        }
        page.z = item.z&8191u;
        corner += ((item.z>>13u)&1023u)*192u;
    }
// @else
@vertex fn visibilityId(@location(0) page: vec4u, @builtin(vertex_index) corner: u32) -> Identity {
// @end
    let v = pageVertex(page,corner,visibleInstances[page.z]);
// @if cutout
    return Identity(project(g.clip,worldPosition(v)), vec2u(page.w, (page.z<<16u) | (corner/3u)),v.uv,v.tint.w);
// @else
    return Identity(project(g.clip,worldPosition(v)), vec2u(page.w, (page.z<<16u) | (corner/3u)));
// @end
}
@fragment fn visibilityStore(v: Identity) -> @location(0) vec2u {
// @if cutout
    if depthCutout(v.uv,v.style,v.pos.xy,g.size.y,false) {discard;}
// @end
    return v.key;
}

// The three clip-plane residuals vanish at the desired point in screen
// space. Their 2D null vector gives perspective-correct barycentrics even
// when a vertex is behind the near plane. No division by a vertex w.
fn weights(a: vec2f, b: vec2f, c: vec2f) -> vec3f {
    let area = vec3f(b.x*c.y-b.y*c.x,c.x*a.y-c.y*a.x,a.x*b.y-a.y*b.x);
    let sum = dot(area,vec3f(1));
    if abs(sum)<1.e-25 {return vec3f(1.0/3.0);}
    return area/sum;
}

@fragment fn visibilityMaterial(@builtin(position) pos: vec4f) -> GBuffer {
    let pixel = vec2u(pos.xy);
    let key = textureLoad(identities,pixel,0).xy;
    if key.x==0u {discard;}
    let row = key.y>>16u;
    let page = pageRows[row];
    let actor = visibleInstances[row];
    let k = (key.y&65535u)*3u;
    let a = meshOutput(pageVertex(page,k,actor));
    let b = meshOutput(pageVertex(page,k+1,actor));
    let c = meshOutput(pageVertex(page,k+2,actor));
    let halfSize = vec2f(textureDimensions(identities))*0.5;
    let scale = halfSize*vec2f(1,-1);
    let delta = halfSize-pos.xy;
    let qa = a.pos.xy*scale + a.pos.w*delta;
    let qb = b.pos.xy*scale + b.pos.w*delta;
    let qc = c.pos.xy*scale + c.pos.w*delta;
    let w = weights(qa,qb,qc);
    // Evaluate the helper lanes on this exact triangle's plane. Derivatives
    // of the ID texture or of adjacent surfaces would bleed across seams.
    let side = select(vec2f(1),vec2f(-1),(pixel&vec2u(1))!=vec2u(0));
    let sx = vec2f(side.x,0);
    let sy = vec2f(0,side.y);
    let dx = (weights(qa-a.pos.w*sx,qb-b.pos.w*sx,qc-c.pos.w*sx)-w)*side.x;
    let dy = (weights(qa-a.pos.w*sy,qb-b.pos.w*sy,qc-c.pos.w*sy)-w)*side.y;
    var v = a;
    let normals = mat3x3f(a.normal,b.normal,c.normal);
    v.normal = normals*w;
    v.tint = mat3x3f(a.tint,b.tint,c.tint)*w;
// @if mesh_uv
    let uv = mat2x2f(b.uv-a.uv,c.uv-a.uv);
    v.uv = a.uv + uv*w.yz;
// @end
// @if mesh_dx
    let world = mat2x3f(b.world-a.world,c.world-a.world);
    v.world = a.world + world*w.yz;
// @end
// @if mesh_local
    v.local = mat3x3f(a.local,b.local,c.local)*w;
    let localAxes = mat2x3f(b.local-a.local,c.local-a.local);
// @end
// @if coatings
    v.localNormal = mat3x3f(a.localNormal,b.localNormal,c.localNormal)*w;
// @end
// @if stellar
    let localWidth = abs(localAxes*dx.yz) + abs(localAxes*dy.yz);
    // Reconstruct normalized helper samples on this triangle, matching
    // the fragment path without reading normals across a silhouette.
    let n = safeUnit(v.normal);
    let bend = stellarBend(safeUnit(normals*(w+side.x*dx))-n,
                           safeUnit(normals*(w+side.y*dy))-n);
// @end
// @if surfaces
    if v.style >= 32.0 {
        v.pos = pos;
        v.tangent = mat3x4f(a.tangent,b.tangent,c.tangent)*w;
        let uv1 = mat2x2f(b.tint.xy-a.tint.xy,c.tint.xy-a.tint.xy);
        let imported = importSurface(v,uv*dx.yz,uv*dy.yz,world*dx.yz,world*dy.yz,uv1*dx.yz,uv1*dy.yz,false);
        return surfaceBuffer(v,imported,normalSpread(normals*dx,normals*dy));
    }
// @end
    return shadeMaterial(v,
// @if stellar
        localWidth,bend,
// @end
// @if mesh_uv
        uv*dx.yz,uv*dy.yz,
// @end
// @if mesh_dx
        world*dx.yz,world*dy.yz,
// @end
// @if coatings
        localAxes*dx.yz,localAxes*dy.yz,
// @end
    );
}
