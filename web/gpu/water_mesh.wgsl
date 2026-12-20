// Planar reflection geometry uses its own depth and G-buffer. Reflect
// the projection only. Derivatives, material lookup, clipping and shadow
// receivers all remain in the original world coordinate system.
@vertex fn mirrorMesh(v: Vertex) -> Varyings {
    var out = meshOutput(v);
    let p = out.world;
    out.pos = project(g.clip, vec3f(p.x, 2.0 * g.lake.x - p.y, p.z));
    return out;
}
