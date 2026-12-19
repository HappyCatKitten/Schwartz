#include "trace-common.hpp"

struct Tracer {
    const Scene& scene;
    float radius;
    std::vector<Sample> dome, solar;
    explicit Tracer(const Scene& s) : scene(s), radius(std::tan(s.cfg.radius * (tau/360.f))),
        dome(sequence(s.cfg.samples, radius)), solar(sequence(s.cfg.sunSamples, radius)) {}

    Light shade(U32 index) const {
        const auto& s = scene;
        const Texel& pixel = s.texels[index];
        const Triangle& t = s.triangles[pixel.tri];
        const Face& f = s.faces[pixel.tri];
        // Push UV padding samples just inside their incident face. Offset
        // origins along the geometric normal even when the object is smooth.
        V2 w = pixel.bary;
        if (pixel.distance2 > 0) w = w*.99994f + V2{.00002f,.00002f};
        V3 offset = f.normal*epsilon;
        V3 p = t.point(w) + offset;
        V3 n = t.normal(w);
        if (dot(n, f.normal) < .05f) n = f.normal;
        Frame axis(n, tau*random01(index));
        Frame sun(s.cfg.sun, tau*random01(index ^ 0x4165afd5U));
        Light out;
        if (dot(f.normal, sun.n) > -radius) {
            V2 shift{random01(index ^ 0x5ca352dfU), random01(index ^ 0x72a93f8bU)};
            for (const Sample& sample : solar) {
                V2 j{fract(sample.jitter.x+shift.x)-.5f, fract(sample.jitter.y+shift.y)-.5f};
                V2 u = jittered(w, {dot(j, f.du), dot(j, f.dv)});
                V3 direction = sun.n + sun.tangent(sample.disk);
                if (dot(f.normal, direction) > 0 && clear(s.scene, t.point(u)+offset, direction))
                    out.key += 1;
            }
            out.key /= float(solar.size());
        }

        float accepted = 0;
        for (const Sample& sample : dome) {
            V3 direction = axis.hemisphere(sample.hemi);
            if (dot(f.normal, direction) <= 0) continue;
            accepted++;
            RTCRayHit hit{};
            hit.ray = ray(p, direction);
            hit.hit.geomID = invalid;
            rtcIntersect1(s.scene, &hit);
            if (hit.hit.geomID == invalid) {
                out.sky += float(direction.y > 0.f);
                out.ao += 1;
                continue;
            }
            float distance = hit.ray.tfar;
            float t2 = sat(distance*.5f);
            out.ao += t2*t2*(3.f - 2.f*t2);
            U32 id = hit.hit.primID;
            V3 ng = s.faces[id].normal;
            // A back-facing hit still blocks sky, but contributes no diffuse
            // radiance from the opposite side of a thin or open surface.
            if (dot(direction, ng) >= 0 || dot(ng, sun.n) <= -radius) continue;
            V3 key = unit(sun.n + sun.tangent(sample.disk));
            if (dot(ng, key) <= 0) continue;
            V2 st{hit.hit.u, hit.hit.v};
            float cosine = dot(s.triangles[id].normal(st), key);
            V3 q = p + direction*distance + ng*epsilon;
            if (cosine > 0 && clear(s.scene, q, key))
                out.bounce += cosine * s.reflectance(id, st);
        }
        accepted = std::max(accepted, 1.f);
        out.sky /= accepted;
        out.bounce /= accepted;
        out.ao /= accepted;
        return out;
    }
};

// Resolve stochastic residuals within a chart. World-space and normal tests
// prevent cross-wall blur. Keep the area-light visibility at native resolution.
Pixel resolve(U32 id, const Scene& s, const std::vector<Light>& values) {
    const Texel& center = s.texels[id];
    if (center.tri == invalid) return {0,0,0,1};
    const Triangle& t = s.triangles[center.tri];
    const Face& f = s.faces[center.tri];
    V3 p = t.point(center.bary);
    V3 n = t.normal(center.bary);
    Light v = values[id];
    float sum = 1, total = 1, sky = v.sky, ao = v.ao, bounce = v.bounce;
    int x = int(id % s.cfg.size), y = int(id / s.cfg.size), size = int(s.cfg.size);
    for (int dy=-2; dy<=2; ++dy) {
        if (y+dy < 0 || y+dy >= size) continue;
        for (int dx=-2; dx<=2; ++dx) {
            if (!(dx || dy) || x+dx < 0 || x+dx >= size) continue;
            U32 other = (y+dy)*size+x+dx;
            const Texel& sample = s.texels[other];
            if (sample.tri == invalid) continue;
            if (sample.tri != center.tri) {
                const Triangle& b = s.triangles[sample.tri];
                V3 delta = b.point(sample.bary)-p;
                if (dot(n, b.normal(sample.bary)) < .94f ||
                    dot(delta, delta) > 16.f*sq(f.footprint) ||
                    std::abs(dot(delta, f.normal)) > .3f*f.footprint) continue;
            }
            const Light& l = values[other];
            float edge = 1.f / (1.f + 64.f*(sq(l.ao-v.ao)+sq(l.sky-v.sky)));
            float dist = float(dx*dx+dy*dy);
            float w = edge*std::exp(-.73f*dist);
            sky += w*l.sky;
            ao += w*l.ao;
            sum += w;
            float wb = edge*std::exp(-.30f*dist);
            bounce += wb*l.bounce;
            total += wb;
        }
    }
    auto byte = [](float k) { return uint8_t(255.f*sat(k)+.5f); };
    return {byte(sky/sum), byte(v.key), byte(std::sqrt(bounce/total)),
            std::max(uint8_t(1), byte(ao/sum))};
}

void run() {
    Scene s;
    s.load();
    s.build();
    Stats stats = rasterize(s);
    if (s.cfg.size > 128) std::fprintf(stderr, "%u centers, %u with padding, %u overlap conflicts\n",
                 stats.centers, stats.shaded, stats.conflicts);
    Tracer tracer(s);
    std::vector<Light> values(s.texels.size());
    const double start = omp_get_wtime();
    const int count = int(s.texels.size());
    const int step = std::max(1, count/16);
    for (int base=0; base<count; base+=step) {
        int end = std::min(count, base+step);
        #pragma omp parallel for schedule(dynamic, 128)
        for (int i=base; i<end; ++i) {
            if (s.texels[i].tri != invalid) values[i] = tracer.shade(i);
        }
        if (s.cfg.size > 128) std::fprintf(stderr, "Lightmap %.1f%%, %.1f s\n",
                     100.*end/count, omp_get_wtime()-start);
    }
    std::vector<Pixel> rgba(count);
    #pragma omp parallel for schedule(dynamic, 4096)
    for (int i=0; i<count; ++i) rgba[i] = resolve(i, s, values);
    if (std::fwrite(&stats, sizeof(Stats), 1, stdout) != 1 ||
        std::fwrite(rgba.data(), sizeof(Pixel), count, stdout) != size_t(count))
        throw std::runtime_error("Cannot write atlas");
}

int main() {
    try {
        run();
        return 0;
    } catch (const std::exception& e) {
        std::fprintf(stderr, "trace-light: %s\n", e.what());
        return 1;
    }
}
