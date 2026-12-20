// Eight nearest rigid casters. Each frame record stores its world-space
// center and half-height, horizontal axes and extent, and a falloff tuple.
// Apply after planar reflections so an image cannot erase tyre contact.
fn contactVisibility(point: vec3f) -> f32 {
    var visibility = 1.0;
    for (var i = 0u; i < u32(g.contacts[0].x); i++) {
        let start = 1u + 3u * i;
        let shape = g.contacts[start];
        let axes = g.contacts[start + 1u];
        let falloff = g.contacts[start + 2u];
        let rise = shape.y - shape.w - point.y;
        let reach = falloff.x * 2.7 + 0.035;
        if rise < -0.036 || rise > reach { continue; }
        let d = point.xz - shape.xz;
        let local = abs(vec2f(dot(d, axes.xy), dot(d, vec2f(-axes.y, axes.x))));
        let radius = min(axes.z, axes.w) * mix(0.21, 0.57, falloff.w);
        let q = local - axes.zw + radius;
        let gap = length(max(q, vec2f(0))) + min(0.0, max(q.x, q.y)) - radius;
        let feather = falloff.x + 0.58 * max(rise, 0.0);
        let softness = 1.0 - smoothstep(-0.8 * feather, feather, gap);
        let altitude = smoothstep(-0.036, -0.006, rise) * (1.0 - smoothstep(0.0, reach, rise));
        visibility *= 1.0 - falloff.y * falloff.z * altitude * softness;
    }
    return max(0.034, visibility);
}

// World-space support visibility. The minimum visible fraction prevents
// overlapping contact estimates from multiplying one another.
// Retain the inward edge direction and signed clearance for sun and
// punctual lights. Resolve the bounded support list once per receiver.
var<private> supportProfile: vec4f;
fn contactProfile(p: vec3f, n: vec3f) -> vec4f {
    if g.contacts[0].y<0.5 || g.contacts[0].x<=0.0 || n.y<=0.25 { return vec4f(0); }
    var best=vec4f(0);
    for (var i=0u; i<u32(g.contacts[0].x); i++) {
        let start=1u+3u*i;
        let shape=g.contacts[start];
        let axes=g.contacts[start+1u];
        let falloff=g.contacts[start+2u];
        let delta=p-shape.xyz;
        let halfWidth=min(axes.z,axes.w);
        let reach=clamp(0.65*halfWidth,0.035,0.19);
        let tolerance=clamp(0.18*halfWidth,0.008,0.035);
        let lift=-dot(delta,n);
        if lift < -tolerance || lift >= reach { continue; }
        let forward=vec2f(-axes.y,axes.x);
        let local=vec2f(dot(delta.xz,axes.xy),dot(delta.xz,forward));
        let d=abs(local);
        let radius=halfWidth*mix(0.21,0.57,falloff.w);
        let q=d-axes.zw+radius;
        let gap=length(max(q,vec2f(0)))+min(0.0,max(q.x,q.y))-radius;
        let height=max(0.0,lift);
        let blur=min(0.32,falloff.x)+0.40*height;
        // Disk solid angle with finite support under a lifted foot.
        let angle=halfWidth*halfWidth/(halfWidth*halfWidth+height*height);
        let fade=smoothstep(-tolerance,-0.2*tolerance,lift)*(1.0-smoothstep(0.0,reach,height));
        let coverage=1.0-smoothstep(-0.8*blur,blur,gap);
        let occlusion=coverage*fade*angle*falloff.y*falloff.z;
        if occlusion>best.w {
            let outer=max(q,vec2f(0));
            let axis=select(vec2f(0,1),vec2f(1,0),q.x>=q.y);
            let grad=select(axis,outer/max(length(outer),0.00001),any(outer>vec2f(0)))*sign(local);
            let inward=-axes.xy*grad.x-forward*grad.y;
            best=vec4f(inward,gap/halfWidth,occlusion);
        }
    }
    best.w=min(0.966,best.w*smoothstep(0.25,0.78,n.y));
    return best;
}
fn contactOpen(p: vec3f,n: vec3f) -> f32 {
    return 1.0-contactProfile(p,n).w;
}
fn contactRay(light: vec3f) -> f32 {
    // At a support height of one half-width, does the light ray cross
    // the local silhouette? Keep the projected edge soft at grazing angles.
    let travel=dot(supportProfile.xy,light.xz)-supportProfile.z*max(0.16,light.y);
    return 1.0-supportProfile.w*smoothstep(-0.09,0.12,travel);
}

fn contactTerms(gains: vec2f,openLight: f32,rough: f32,material: vec2f) -> vec2f {
    let spec=mix(sqrt(openLight),openLight,smoothstep(0.18,0.8,rough));
    return min(gains,vec2f(openLight,spec)/max(material,vec2f(0.001)));
}
