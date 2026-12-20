// Match the metering area of OpenGL cameras. Fetch in raster order,
// mirroring the jitter pattern vertically for the top-left target origin.
@group(0) @binding(1) var inputImage: texture_2d<f32>;
@group(0) @binding(2) var summaries: texture_2d<f32>;
@group(0) @binding(3) var nextExposure: texture_storage_2d<rgba16float, write>;

fn encodeExposure(ev: f32) -> vec2f {
    let v = saturate(0.5 + ev * 0.0625) * 255.0;
    return vec2f(floor(v) / 255.0, fract(v));
}
@fragment fn meter(s: Screen) -> @location(0) vec4f {
    let size = vec2i(textureDimensions(inputImage));
    let tile = vec2f(floor(s.pos.x),17.0 - floor(s.pos.y));
    let phase = fract(vec2f(0.75487767,0.56984029) * dot(tile,vec2f(1,32)) + 0.5) - 0.5;
    var moments = vec2f(0);
    var low = 16.0;
    var high = -16.0;
    for (var i = 0u; i < 16u; i++) {
        let q = vec2f(f32(i&3u),f32(i>>2u)) - 1.5;
        let uv = (tile + 0.5 + 0.25 * (q + phase)) / vec2f(32,18);
        let sample = clamp(vec2i(uv * vec2f(size)),vec2i(0),size-1);
        let rgb = textureLoad(inputImage,vec2i(sample.x,size.y-1-sample.y),0).rgb;
        let y = luminance(rgb);
        if y >= 1.0 / 65536.0 {
            let stop = log2(min(65536.0,y));
            low = min(low,stop);
            high = max(high,stop);
            moments += vec2f(stop,1);
        }
    }
    let count = moments.y;
    var mean = moments.x / max(1.0,count);
    if count > 2.0 { mean = (moments.x - low - high) / (count-2.0); }
    return vec4f(encodeExposure(mean*0.5),count/16.0,1.0);
}

// One workgroup handles all 576 summaries. Each lane owns its copy of
// the 24 weighted bins. The phase barriers are uniform across the group.
// Two f32s per bin consume 12 KiB, within WebGPU's base workgroup limit.
var<workgroup> histogram: array<array<vec2f,24>,64>;
@compute @workgroup_size(64)
fn adapt(@builtin(local_invocation_index) lane: u32) {
    for(var i=lane; i<576u; i+=64u){
        let coord = vec2i(vec2u(i&31u,i>>5u));
        let cell = textureLoad(summaries,coord,0);
        let v = (vec2f(coord) + vec2f(0.5)) / vec2f(16,9) - 1.0;
        let mass = cell.b * (1.0 - 0.3*dot(v,v));
        let stop = 2.0 * decodeExposure(cell.rg);
        let position = clamp(stop+15.0, 0.0, 23.0);
        let bin = u32(position);
        let moment = mass*vec2f(1,stop);
        histogram[lane][bin] += (1.0 - fract(position)) * moment;
        if bin < 23u {histogram[lane][bin+1u] += fract(position)*moment;}
    }
    workgroupBarrier();
    if lane < 24u {
        var sum = vec2f(0);
        for(var i=0u; i<64u; i++){sum += histogram[i][lane];}
        histogram[0][lane] = sum;
    }
    workgroupBarrier();
    if lane != 0u {return;}
    var mass = 0.0;
    for(var i=0; i<24; i++){mass += histogram[0][i].x;}
    let lower=mass*0.08;
    let upper=mass*0.92;
    var cursor=0.0;
    var moment=0.0;
    for(var i=0; i<24; i++){
        let cell=histogram[0][i];
        let end=cursor+cell.x;
        let keep=max(0.0,min(end,upper)-max(cursor,lower));
        moment += keep*cell.y/max(1.e-6,cell.x);
        cursor=end;
    }
    let key=log2(max(g.meter.x,1.0/65536.0));
    var mean=key;
    if mass>=1.0 {mean=moment/(upper-lower);}
    let desired=clamp(key-mean,g.meter.y,g.meter.z)*g.meter.w;
    var ev=desired;
    if g.adapt.w<0.5 {
        let old=decodeExposure(textureLoad(inputImage,vec2i(0),0).rg);
        let rate=select(g.adapt.y,g.adapt.x,desired>old);
        ev=mix(old,desired,1.0-exp(-rate*g.adapt.z));
    }
    textureStore(nextExposure,vec2i(0),vec4f(encodeExposure(ev),encodeExposure(desired)));
}
