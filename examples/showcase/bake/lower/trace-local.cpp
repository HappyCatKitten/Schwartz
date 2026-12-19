// Bake analytic lights and oriented luminous patches, then gather one
// diffuse bounce from their direct-light atlas with cosine hemisphere rays.
#include "trace-common.hpp"

V3 mul(V3 a, V3 b) { return {a.x*b.x, a.y*b.y, a.z*b.z}; }
float max3(V3 p) { return std::max({p.x, p.y, p.z}); }
constexpr float pi = tau * .5f;

struct Lamp {
    float type; // 0 point, 1 rectangle, 2 spot, 3 emissive patch
    V3 p, rgb, front, halfWidth, halfHeight;
    float reach, radius, cosInner, cosOuter;
    float extent() const {
        return type==1 ? std::sqrt(dot(halfWidth, halfWidth)+dot(halfHeight, halfHeight)) : radius;
    }
    float angular(V3 toSource) const {
        if (type==0) return 1.f;
        float cosine = -dot(toSource, front);
        if (type==2) {
            float u = sat((cosine-cosOuter)/std::max(cosInner-cosOuter, 1e-6f));
            return u*u*(3.f-2.f*u);
        }
        return std::max(cosine, 0.f);
    }
};
static_assert(sizeof(Lamp)==20*sizeof(float));

struct Bin { int x,y,z; };
struct Grid {
    V3 origin{};
    float cellSize = 2.f;
    Bin dims{};
    std::vector<std::vector<U32>> bins;
    std::vector<U32> empty;
    Bin cell(V3 p) const {
        V3 q = (p-origin) * (1.f/cellSize);
        return {int(std::floor(q.x)), int(std::floor(q.y)), int(std::floor(q.z))};
    }
    int index(Bin c) const { return (c.z*dims.y + c.y)*dims.x + c.x; }
    const std::vector<U32>& at(V3 p) const {
        Bin c = cell(p);
        if (c.x<0 || c.x>=dims.x || c.y<0 || c.y>=dims.y || c.z<0 || c.z>=dims.z)
            return empty;
        return bins[index(c)];
    }
    explicit Grid(const std::vector<Lamp>& lights) {
        if (lights.empty()) return;
        V3 lo = lights[0].p, hi = lo;
        for (const Lamp& l : lights) {
            float d = l.extent()+l.reach;
            lo = {std::min(lo.x,l.p.x-d), std::min(lo.y,l.p.y-d), std::min(lo.z,l.p.z-d)};
            hi = {std::max(hi.x,l.p.x+d), std::max(hi.y,l.p.y+d), std::max(hi.z,l.p.z+d)};
        }
        // Keep the grid bounded if a large custom light extends beyond the level.
        origin = lo;
        cellSize = std::max(cellSize, max3(hi-lo)/96.f);
        dims = cell(hi);
        dims.x++; dims.y++; dims.z++;
        bins.resize(dims.x*dims.y*dims.z);
        for (U32 i=0; i<lights.size(); ++i) {
            const Lamp& l = lights[i];
            float d = l.extent()+l.reach;
            V3 delta{d,d,d};
            Bin a = cell(l.p-delta), b = cell(l.p+delta);
            for (int z=a.z; z<=b.z; ++z) {
                for (int y=a.y; y<=b.y; ++y) {
                    for (int x=a.x; x<=b.x; ++x) {
                        V3 p = origin + V3{x+.5f,y+.5f,z+.5f}*cellSize;
                        V3 v = p-l.p;
                        if (dot(v,v) <= sq(d+cellSize*.867f))
                            bins[index({x,y,z})].push_back(i);
                    }
                }
            }
        }
    }
};

struct Surface {
    V3 pos, n;
    V2 bary;
    const Face& face;
    const Triangle& tri;
    Surface(const Scene& scene, const Texel& pixel)
        : face(scene.faces[pixel.tri]), tri(scene.triangles[pixel.tri]) {
        bary = pixel.bary;
        if (pixel.distance2 > 0) bary = bary*.99994f + V2{.00002f,.00002f};
        pos = tri.point(bary) + face.normal*epsilon;
        n = tri.normal(bary);
        if (dot(n, face.normal) < .05f) n = face.normal;
    }
};

// A finite segment leaves the receiver along a geometric-normal offset and
// stops just before the sampled point on the source, without hitting its mesh.
bool unblocked(RTCScene scene, V3 p, V3 delta, float invLength) {
    RTCRay r = ray(p, delta);
    r.tfar = 1.f - std::min(2.f*epsilon*invLength, .45f);
    rtcOccluded1(scene, &r);
    return r.tfar >= 0;
}

struct Local {
    const Scene& scene;
    const std::vector<Lamp>& lights;
    Grid grid;
    std::vector<Sample> dome, area, patches;
    std::vector<const Actor*> owners;
    std::vector<V3> direct, bounce;

    Local(const Scene& s, const std::vector<Lamp>& sources, U32 patchSamples)
        : scene(s), lights(sources), grid(sources), dome(sequence(s.cfg.samples, 1.f)),
          area(sequence(s.cfg.sunSamples, 1.f)), patches(sequence(patchSamples, 1.f)),
          direct(s.texels.size()), bounce(s.texels.size()) {
        for (const Actor& a : s.actors)
            owners.insert(owners.end(), a.count, &a);
    }

    V3 illuminate(U32 id) const {
        const Texel& sample = scene.texels[id];
        if (sample.tri == invalid) return {};
        Surface surf(scene, sample);
        const Face& f = surf.face;
        V3 total{};
        for (U32 lid : grid.at(surf.pos)) {
            const Lamp& l = lights[lid];
            V3 delta = l.p-surf.pos;
            float ext = l.extent();
            float d2 = dot(delta, delta);
            if (d2 > sq(l.reach+ext) || d2 < 1e-12f ||
                dot(f.normal, delta) <= -ext || dot(surf.n, delta) <= -ext) continue;
            bool emitter = l.type==3;
            if ((emitter || l.type==1) && dot(l.front, delta) >= 0) continue;
            const auto& samples = emitter ? patches : area;
            U32 seed = id ^ mixBits(lid);
            V2 shift{random01(seed ^ 0x997873bfU), random01(seed ^ 0x8e01641dU)};
            V3 axis = l.type == 0 ? unit(delta) : l.front;
            Frame disk(axis, tau*random01(seed ^ 0xdc3481e9U));
            float bright = 0;
            float floor2 = emitter ? std::max(.00001f, sq(l.radius)) : .18f;
            float invRange2 = 1.f/sq(l.reach);
            for (const Sample& s : samples) {
                V3 target = l.p;
                if (l.type==1) {
                    target = target + l.halfWidth*(2*fract(s.jitter.x+shift.y)-1)
                                    + l.halfHeight*(2*fract(s.jitter.y+shift.x)-1);
                } else if (l.radius > 0) {
                    target = target + disk.tangent({s.hemi.x, s.hemi.y})*l.radius;
                }
                V3 from = surf.pos;
                if (!emitter) {
                    V2 j{fract(s.disk.x*.5f+shift.x)-.5f, fract(s.disk.y*.5f+shift.y)-.5f};
                    V2 uv = jittered(surf.bary, {dot(j,f.du), dot(j,f.dv)});
                    from = surf.tri.point(uv) + f.normal*epsilon;
                }
                V3 diff = target-from;
                float r2 = dot(diff,diff);
                float t = r2*invRange2;
                if (t >= 1.f || r2 < 1e-10f || dot(f.normal,diff) <= 0) continue;
                float invLength = 1.f/std::sqrt(r2);
                V3 dir = diff*invLength;
                float cosine = dot(surf.n, dir)*l.angular(dir);
                if (cosine > 0 && unblocked(scene.scene, from, diff, invLength))
                    bright += cosine*sq(1-t*t)/(floor2+r2);
            }
            total = total + l.rgb * (bright / (pi*samples.size()));
        }
        return total;
    }

    V3 radiance(U32 tid, V2 uv) const {
        const Actor& actor = *owners[tid];
        if (!actor.width || scene.faces[tid].footprint <= 0) return {};
        const Triangle& t = scene.triangles[tid];
        V2 light = t.a.light*(1-uv.x-uv.y) + t.b.light*uv.x + t.c.light*uv.y;
        V2 p = V2{actor.x+1.5f, actor.y+1.5f} + light*(actor.width-4.f);
        U32 s = scene.cfg.size;
        U32 index = U32(p.y)*s+U32(p.x);
        float x = fract(p.x), y = fract(p.y);
        V3 row0 = direct[index]*(1-x) + direct[index+1]*x;
        V3 row1 = direct[index+s]*(1-x) + direct[index+s+1]*x;
        V3 lit = row0*(1-y) + row1*y;
        V2 st = t.texcoord(uv);
        s = scene.cfg.mapSize;
        U32 col = std::min(U32(fract(st.x)*s), s-1);
        U32 row = std::min(U32(fract(st.y)*s), s-1);
        const float* rgb = scene.albedo.data() + ((actor.material*s+row)*s+col)*3;
        return mul(lit, {rgb[0],rgb[1],rgb[2]});
    }

    V3 gather(U32 id) const {
        const Texel& sample = scene.texels[id];
        if (sample.tri == invalid) return {};
        Surface surf(scene, sample);
        Frame axis(surf.n, tau*random01(id ^ 0x5951cdc7U));
        V3 total{};
        float accepted = 0;
        for (const Sample& sample : dome) {
            V3 dir = axis.hemisphere(sample.hemi);
            if (dot(surf.face.normal, dir) <= 0) continue;
            accepted++;
            RTCRayHit hit{};
            hit.ray = ray(surf.pos, dir);
            hit.hit.geomID = invalid;
            rtcIntersect1(scene.scene, &hit);
            if (hit.hit.geomID == invalid || dot(scene.faces[hit.hit.primID].normal, dir) >= 0)
                continue;
            total = total + radiance(hit.hit.primID, {hit.hit.u, hit.hit.v});
        }
        return total * (1.f/std::max(accepted,1.f));
    }
};

struct RGB { uint8_t r,g,b; };

RGB encode(U32 id, const Scene& scene, const Local& local) {
    const Texel& center = scene.texels[id];
    if (center.tri == invalid) return {};
    Surface s(scene,center);
    V3 direct = local.direct[id], bounce = local.bounce[id];
    float weight = 1.f, directWeight = 1.f;
    int size = int(scene.cfg.size), x = id%size, y = id/size;
    static const auto kernel = []{
        std::vector<float> result(19);
        for (int i=0; i<=18; ++i) result[i] = std::exp(-.235f*i);
        return result;
    }();
    for (int dy=-3; dy<=3; ++dy) {
        if (y+dy<0 || y+dy>=size) continue;
        for (int dx=-3; dx<=3; ++dx) {
            if (!(dx || dy) || x+dx<0 || x+dx>=size) continue;
            U32 other = (y+dy)*size+x+dx;
            const Texel& neighbor = scene.texels[other];
            if (neighbor.tri == invalid) continue;
            if (neighbor.tri != center.tri) {
                const Triangle& b = scene.triangles[neighbor.tri];
                V3 delta = b.point(neighbor.bary)-s.pos;
                if (dot(s.n,b.normal(neighbor.bary)) < .94f ||
                    dot(delta,delta) > 25.f*sq(s.face.footprint) ||
                    std::abs(dot(delta,s.face.normal)) > .24f*s.face.footprint) continue;
            }
            int dist = dx*dx+dy*dy;
            float k = kernel[dist];
            weight += k;
            bounce = bounce + local.bounce[other]*k;
            if (dist<=2) {
                float tiny = dist==1 ? .07f : .0125f;
                direct = direct + local.direct[other]*tiny;
                directWeight += tiny;
            }
        }
    }
    V3 value = direct*(1.f/directWeight) + bounce*(1.f/weight);
    auto byte = [](float light) {
        return uint8_t(.5f+255.f*sat(std::log2(1.f+32.f*light)/14.f));
    };
    return {byte(value.x), byte(value.y), byte(value.z)};
}

void bake() {
    Scene s;
    s.load(3);
    U32 params[3];
    read(params, 3);
    if (params[0]>1000000 || !params[1] || params[1]>65536 || params[2]>1)
        throw std::runtime_error("Invalid source or sample count");
    std::vector<Lamp> lamps(params[0]);
    if (params[0]) read(lamps.data(), lamps.size());
    s.build();
    rasterize(s);
    Local local(s, lamps, params[1]);
    const int count = int(s.texels.size());
    const int step = std::max(1, count/8);
    double start = omp_get_wtime();
    for (U32 stage=0; stage<=params[2] && !lamps.empty(); ++stage) {
        for (int base=0; base<count; base+=step) {
            int end = std::min(count,base+step);
            #pragma omp parallel for schedule(dynamic, 128)
            for (int i=base; i<end; ++i) {
                if (stage==0) local.direct[i] = local.illuminate(i);
                else local.bounce[i] = local.gather(i);
            }
            if (s.cfg.size>128)
                std::fprintf(stderr, "%s %.1f%%, %.1f s\n",
                             stage ? "Bounce":"Direct",100.*end/count,omp_get_wtime()-start);
        }
    }
    std::vector<RGB> rgb(count);
    #pragma omp parallel for schedule(dynamic, 4096)
    for (int i=0; i<count; ++i) rgb[i] = encode(i, s, local);
    if (std::fwrite(rgb.data(), sizeof(RGB), count, stdout) != size_t(count))
        throw std::runtime_error("Cannot write atlas");
}

int main() {
    try {
        bake();
        return 0;
    } catch (const std::exception& e) {
        std::fprintf(stderr, "trace-local: %s\n", e.what());
        return 1;
    }
}
