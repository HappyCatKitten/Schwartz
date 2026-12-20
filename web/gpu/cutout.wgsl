// Coverage for both foliage and imported cutouts. Derivatives have to
// be evaluated outside fragment-dependent branches in all three paths.
fn depthCutout(uv: vec2f, style: f32, pos: vec2f, height: f32, shadow: bool) -> bool {
    let dx = dpdx(uv);
    let dy = dpdy(uv);
    var clipped = false;
// @if surfaces
    let c = depthCoverage(uv,style,dx,dy,shadow);
    clipped = clippedSurface(c,fwidth(c.opacity),pos,height,shadow);
// @end
// @if flora
    if style== -3.0 || style== -6.0 {
        clipped = plantMask(uv,style,dx,dy).a<0.31;
    }
// @end
    return clipped;
}
// @if shadows
fn casterPosition(v: Vertex) -> vec3f {
// @if surfaces
    return surfacePlacement(v,true).world;
// @else
    return worldPosition(v);
// @end
}
struct SurfaceDepth {
    @builtin(position) pos: vec4f,
    @location(0) uv: vec2f,
    @location(1) @interpolate(flat) style: f32,
    @location(2) @interpolate(flat) height: f32,
}
@fragment fn surfaceShadow(v: SurfaceDepth) {
    if depthCutout(v.uv,v.style,v.pos.xy,v.height,true) { discard; }
}
// @end
// @if gpu_geometry
@fragment fn surfaceEarly(v: Varyings) {
    if depthCutout(v.uv,v.style,v.pos.xy,g.size.y,false) { discard; }
}
// @end
