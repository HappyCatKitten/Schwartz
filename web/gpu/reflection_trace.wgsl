// Projected front-to-back traversal. Coarse cells can only rule out an
// intersection. Their minima never identify the surface that owns a ray.
@group(0) @binding(102) var<storage,read> reflectionMin: array<f32>;

// Result x is projected travel, y is the penetration at the first contact.
// A negative x is a proven miss. Zero requests the original bounded tracer.
fn walkReflection(start: vec3f, delta: vec3f, span: f32, end: f32, ultra: bool) -> vec2f {
    let origin = start.xy*g.size.xy;
    let velocity = vec3f(delta.xy*g.size.xy,delta.z)/span;
    let direction = velocity.xy;
    let step = select(vec2f(-1),vec2f(1),direction>=vec2f(0));
    let reciprocal = step/max(abs(direction),vec2f(1.e-8));
    let positive = max(step,vec2f(0));
    let size = (vec2u(g.size.xy)+63u)/64u*64u;
    let area = size.x*size.y;
    let far = end*span;
    let budget = select(44u,68u,ultra);
    let epsilon = max(0.00025,0.00000024*max(g.size.x,g.size.y));
    var at = 1.35;
    var level = 1u;
    var front = false;
    var previous = 0.0;
    for(var i=0u;i<budget;i++){
        // Project both exit planes from the original ray every time.
        // Repeatedly accumulating deltas can skip an entire cell on a
        // diagonal crossing, especially for negative or near-zero axes.
        let cell = vec2u(origin+direction*at+step*epsilon)>>vec2u(level);
        let edge = (vec2f(cell)+positive)*f32(1u<<level);
        let distance = (edge-origin)*reciprocal;
        let exit = min(far,max(at+epsilon,min(distance.x,distance.y)));
        let z0 = start.z+at*velocity.z;
        let z1 = start.z+exit*velocity.z;
        if level>0u {
            let offset = (area-(area>>(2u*(level-1u))))/3u;
            let nearest = reflectionMin[offset+cell.y*(size.x>>level)+cell.x];
            if nearest<0.9999999 && max(z0,z1)>=nearest {
                level--;
                continue;
            }
            front = true;
            previous = nearest;
        }else{
            // Confirm against the actual, unfiltered visibility sample. Do
            // not use a coarser crossing or interpolate through a silhouette.
            let surface = textureLoad(depthTex,cell,0);
            if surface<0.9999999 && ((front && z0>=surface) || (z0<surface && z1>=surface)) {
                // Across a depth discontinuity, the broad hit tolerance
                // would extend a narrow object into the empty pixel beside
                // it. Test the tangent plane at the entry edge instead.
                let invW = (2.0*surface-1.0)*g.world[2].w+g.world[3].w;
                let jump = 1.5*g.size.w*invW/abs(g.world[2].w);
                if z0>surface && previous-surface>jump {
                    let center = vec2f(cell)+0.5;
                    let n = unpackNormal(textureLoad(normalTex,cell,0).rg);
                    let plane = dot(n,reconstruct(center*g.size.zw,surface)-g.eye.xyz);
                    if abs(plane)>0.03 {
                        let grad = vec2f(dot(n,g.world[0].xyz),-dot(n,g.world[1].xyz))*
                                   g.size.zw/(plane*g.world[2].w);
                        let boundary = surface+dot(grad,origin+direction*at-center);
                        if z0>boundary+3.e-7 {return vec2f(-1,0);}
                    }
                }
                let fraction = saturate((surface-z0)/max(z1-z0,1.e-10));
                let inset = min(0.25*(exit-at),epsilon*2.0);
                let hit = clamp(mix(at,exit,fraction),at+inset,exit-inset);
                return vec2f(hit/span,max(0.0,start.z+hit*velocity.z-surface));
            }
            front = z1<surface;
            previous = surface;
            // A ray starting inside a screen silhouette can spend its
            // whole budget at one-pixel scale. Let the regular ray search
            // for a valid front interval beyond that occluder instead.
            if !front && exit>4.0 {return vec2f(0);}
        }
        if exit>=far {return vec2f(-1,0);}
        at = exit;
        level = min(6u,level+1u);
    }
    return vec2f(0);
}
