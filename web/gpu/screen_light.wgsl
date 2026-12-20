// Screen-space effects read the unfiltered lighting pass. The G-buffer
// is sampled at the nearest full-resolution pixel, even on a half-size pass.
fn screenPixel(uv: vec2f) -> vec2i {
    return clamp(vec2i(uv * g.size.xy), vec2i(0), vec2i(g.size.xy) - 1);
}

// Use bottom-left positions for the noise sequence on both renderer APIs.
fn screenGrain(position: vec2f, height: f32) -> f32 {
    let point = vec2f(position.x, height - position.y);
    return fract(52.982 * fract(dot(point, vec2f(0.06711056, 0.00583715))));
}

fn airSide() -> f32 {
// @if swell
    if g.swell.z != 0u { return select(1.0, -1.0, g.lake.w < -0.5); }
// @end
    return g.eye.y - g.lake.x;
}

// Apply extinction once, after reflections, indirect light and water.
fn atmosphere(s: Screen, inputColor: vec3f, ray: vec3f, dist: f32, sky: bool, water: bool) -> vec3f {
    var color = inputColor;
    if !sky {
// @if aerial
        if g.aerial.x<=0.0 {
// @end
            var trans = transmission(g.eye.y+ray.y*dist,dist,g.eye.y);
// @if ocean
            if water && g.lake.z>2.5 { trans=max(trans,0.58); }
// @end
            color = mix(fogColor(ray),color,trans);
// @if aerial
        }
// @end
// @if water
        if g.lake.z>0.5 && airSide()<0.0 {
            color = mix(linearize(g.water.rgb),color,exp(-dist*0.266));
        }
// @end
    }
// @if volumetrics
// @if aerial
    if g.aerial.x>0.0 {
        if g.lake.z<0.5 || airSide()>=0.0 {
            color = aerialPerspective(s.uv,color,ray,dist,sky);
        }
    } else
// @end
    if g.effects.z>0.0 || g.air.w>0.0 {
        let air = textureSampleLevel(scatterTex,linearFilter,s.uv,0);
        color = mix(color,fogColor(ray),air.a)+air.rgb;
    }
// @end
// @if weather
    return weatherAir(color,s.uv,ray,dist);
// @else
    return color;
// @end
}

fn screenLight(s: Screen, center: vec4f) -> vec4f {
    let mode = u32(g.debug.x + 0.5);
    if mode != 0u && mode != 3u && mode != 4u { return center; }
// @if radiance
    // The local volume's Bounce view takes priority over screen-space GI.
    if mode == 4u && g.radiance.w > 0.0 { return center; }
// @end
    let depth = textureLoad(depthTex, vec2i(s.pos.xy), 0);
    var sky = depth >= 0.9999999;
    if sky && mode != 0u { return center; }
    let point = reconstruct(s.uv, depth);
// @if horizon_ao
    if mode==3u && g.horizon.x>0.0 {
        let n=unpackNormal(textureLoad(normalTex,vec2i(s.pos.xy),0).rg);
        return vec4f(vec3f(1.0-horizonFilter(s.uv,point,n).w),center.a);
    }
// @end
    let ray = safeUnit(point - g.eye.xyz);
    var dist = distance(point, g.eye.xyz);
    var color = center.rgb;
    var alpha = center.a;
// @if stellar
    if g.star.w>0.0 {
        let view=safeUnit(reconstruct(s.uv,0.98)-g.eye.xyz);
        var entry=starEntry(g.eye.xyz,view);
// @if satellite
        let moon=moonHit(g.eye.xyz,view).z;
        if moon>0.0 && (entry<0.0 || moon<entry) {entry=moon;}
// @end
        if entry>0.0 && entry<dist {
            dist=entry;
            sky=true;
            alpha=log2(1.0+entry)/13.0;
        }
    }
// @end
// @if water
    let hit = waterDistance(ray, dist);
    let water = hit < dist;
// @else
    let water = false;
// @end
// @if reflections
    if !sky && !water && mode == 0u && g.options.x >= 2.0 && dist < 70.0 &&
       (g.lake.z < 0.5 || airSide() > 0.0) {
        color = reflectedLight(s, color, point, dist, depth);
    }
// @end
// @if indirect
    var ambient = vec4f(0);
    if !sky && (!water || mode != 0u) && (g.effects.x > 0.0 || g.effects.y > 0.0) {
        ambient = filterIndirect(s.uv, dist);
        var openLight=1.0;
// @if contact_shadows
        if g.contacts[0].y>0.5 && g.contacts[0].x>0.0 {
            let at=vec2i(s.pos.xy);
            if abs(textureLoad(metaTex,at,0).a*255.0-1.0)>0.5 {
                openLight=contactOpen(point,unpackNormal(textureLoad(normalTex,at,0).rg));
            }
        }
// @end
        color *= min(1.0,(1.0-min(0.86,ambient.a*g.effects.x))/openLight);
        if g.effects.y > 0.0 {
            let pixel = vec2i(s.pos.xy);
            let albedo = linearize(textureLoad(baseTex, pixel, 0).rgb);
            let m = textureLoad(normalTex, pixel, 0);
            let v = safeUnit(g.eye.xyz - point);
            let nv = clamp(dot(unpackNormal(m.rg), v), 0.023, 1.0);
            let f0 = mix(vec3f(0.04), albedo, m.a);
            let diffuse = albedo * (1.0 - m.a) * (vec3f(1) - ggxEnergy(f0, m.b, nv).spec);
            color += diffuse * ambient.rgb * (g.effects.y*openLight);
        }
    }
    if mode == 3u { return vec4f(vec3f(1.0 - saturate(ambient.a * 1.8)), center.a); }
    if mode == 4u { return vec4f(ambient.rgb * 2.0, center.a); }
// @else
    if mode == 3u { return vec4f(vec3f(1), center.a); }
    if mode == 4u { return vec4f(vec3f(0), center.a); }
// @end
// @if water
    if water {
        color = lakeColor(s.uv, ray, hit, dist - hit, center.a);
        dist = hit;
        sky = false;
        alpha = log2(1.0 + hit) / 13.0;
    }
// @end
// @if contact_shadows
    if !sky && g.contacts[0].y<0.5 && g.contacts[0].x > 0.0 && dist < 50.0 {
        color *= contactVisibility(g.eye.xyz + ray * dist);
    }
// @end
    let lit = atmosphere(s, color, ray, dist, sky, water);
    return vec4f(max(vec3f(0), lit), alpha);
}
