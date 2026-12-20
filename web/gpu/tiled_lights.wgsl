// Header, 256 main / reflected tile descriptors, source records,
// axial candela samples, and tile payloads share one storage binding.
// A zero-initialized header selects the compact Frame-only path.
@group(0) @binding(120) var<storage, read> lightGrid: array<vec4u>;

fn tiledWord(i: u32) -> u32 {
    return lightGrid[i / 4u][i % 4u];
}

struct TiledCursor {
    offset: u32,
    remaining: u32,
    maskWords: u32,
    nextWord: u32,
    bits: u32,
}

fn tiledBegin(cell: u32) -> TiledCursor {
    if lightGrid[0].x == 0u {
        let bits = g.tileLights[cell / 4u][cell % 4u];
        return TiledCursor(0u,countOneBits(bits),1u,1u,bits);
    }
    let tile = lightGrid[3u + cell];
    return TiledCursor(tile.x,tile.y,tile.z,0u,0u);
}

fn tiledNext(c: ptr<function,TiledCursor>) -> u32 {
    if (*c).remaining == 0u {return 0xffffffffu;}
    (*c).remaining--;
    if (*c).maskWords == 0u {
        let i = tiledWord((*c).offset);
        (*c).offset++;
        return i;
    }
    while (*c).bits == 0u {
        if (*c).nextWord >= (*c).maskWords {return 0xffffffffu;}
        (*c).bits = tiledWord((*c).offset + (*c).nextWord);
        (*c).nextWord++;
    }
    let i = ((*c).nextWord - 1u) * 32u + countTrailingZeros((*c).bits);
    (*c).bits &= (*c).bits - 1u;
    return i;
}

fn tiledBase(index: u32) -> u32 {
    return lightGrid[0].w + index * lightGrid[0].z;
}

// Stable key across heap order and cell churn. Zero means ranked fallback.
fn tiledKey(index: u32) -> vec2u {
    if lightGrid[0].x == 0u {return vec2u(0);}
    return lightGrid[tiledBase(index) + 3u].xy;
}

fn tiledRead(index: u32) -> Light {
    if lightGrid[0].x == 0u {return g.lights[index];}
    let base = tiledBase(index);
    var l: Light;
    l.posRadius = bitcast<vec4f>(lightGrid[base]);
    l.power = bitcast<vec4f>(lightGrid[base + 1u]);
    l.cone = bitcast<vec4f>(lightGrid[base + 2u]);
// @if rect_lights
    l.rectU = bitcast<vec4f>(lightGrid[base + 5u]);
    l.rectV = bitcast<vec4f>(lightGrid[base + 6u]);
// @end
    return l;
}

fn tiledCutoff(index: u32, delta: vec3f, t: f32) -> f32 {
    var gain = t * t;
    if lightGrid[0].x == 0u || lightGrid[2].x == 0u {return gain;}
    let base = tiledBase(index);
    let shape = bitcast<vec4f>(lightGrid[base + 4u]);
    if shape.w != 2.0 {gain = pow(t,shape.w);}
    let ramp = lightGrid[base + 3u];
    if ramp.w > 1u {
        let end = ramp.w - 1u;
        let mu = dot(shape.xyz,-delta) * inverseSqrt(max(1.e-12,dot(delta,delta)));
        let samplePos = acos(clamp(mu,-1.0,1.0)) * (f32(end) / 3.14159265);
        let lo = min(u32(samplePos),end);
        let hi = min(lo + 1u,end);
        gain *= mix(bitcast<f32>(tiledWord(ramp.z + lo)),
                    bitcast<f32>(tiledWord(ramp.z + hi)),
                    clamp(samplePos - f32(lo),0.0,1.0));
    }
    return gain;
}
