#pragma once
// Offline visibility and single-bounce integration. Requires Embree 4 and OpenMP.
// This helper reads transient data from lightmap.py and writes RGBA8 to stdout.
#include <embree4/rtcore.h>
#include <omp.h>
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <numeric>
#include <stdexcept>
#include <string>
#include <vector>

using U32 = uint32_t;
constexpr float tau = 6.28318530718f, epsilon = .00035f;
constexpr U32 invalid = UINT32_MAX;

struct V2 { float x, y; };
struct V3 { float x, y, z; };
V2 operator+(V2 a, V2 b) { return {a.x+b.x, a.y+b.y}; }
V2 operator-(V2 a, V2 b) { return {a.x-b.x, a.y-b.y}; }
V2 operator*(V2 a, float b) { return {a.x*b, a.y*b}; }
V3 operator+(V3 a, V3 b) { return {a.x+b.x, a.y+b.y, a.z+b.z}; }
V3 operator-(V3 a, V3 b) { return {a.x-b.x, a.y-b.y, a.z-b.z}; }
V3 operator*(V3 a, float b) { return {a.x*b, a.y*b, a.z*b}; }
float dot(V2 a, V2 b) { return a.x*b.x+a.y*b.y; }
float dot(V3 a, V3 b) { return a.x*b.x+a.y*b.y+a.z*b.z; }
V3 cross(V3 a, V3 b) { return {a.y*b.z-a.z*b.y, a.z*b.x-a.x*b.z, a.x*b.y-a.y*b.x}; }
V3 unit(V3 v) { return v * (1.f / std::sqrt(std::max(dot(v, v), 1e-28f))); }
float sat(float v) { return std::clamp(v, 0.f, 1.f); }
float sq(float v) { return v*v; }
float fract(float x) { return x - std::floor(x); }

// All input structs are tightly packed, little-endian 32-bit words.
struct Header {
    char magic[4];
    U32 size, triangles, actors, maps, mapSize, samples, sunSamples, threads;
    V3 sun;
    float radius;
};
struct Actor { U32 count, material, x, y, width; };
struct Vertex { V3 p, normal; V2 uv, light; };
struct Triangle {
    Vertex a, b, c;
    V3 point(V2 w) const { return a.p * (1-w.x-w.y) + b.p*w.x + c.p*w.y; }
    V3 normal(V2 w) const {
        return unit(a.normal * (1-w.x-w.y) + b.normal*w.x + c.normal*w.y);
    }
    V2 texcoord(V2 w) const { return a.uv * (1-w.x-w.y) + b.uv*w.x + c.uv*w.y; }
};
static_assert(sizeof(Header)==52 && sizeof(Actor)==20 && sizeof(Triangle)==120);
struct Face {
    V3 normal;
    U32 material;
    V2 du, dv; // derivatives of B and C barycentric coordinates per lightmap texel
    float footprint;
};
struct Texel {
    U32 tri = invalid;
    V2 bary = {};
    float distance2 = 2.01f;
};
struct Stats { U32 centers = 0, shaded = 0, conflicts = 0; };
struct Light { float sky = 0, key = 0, bounce = 0, ao = 0; };
struct Pixel { uint8_t r, g, b, a; };

template <typename T> void read(T* ptr, size_t count) {
    if (std::fread(ptr, sizeof(T), count, stdin) != count)
        throw std::runtime_error("Truncated input");
}

struct Scene {
    Header cfg;
    std::vector<Actor> actors;
    std::vector<Triangle> triangles;
    std::vector<float> albedo;
    std::vector<Face> faces;
    std::vector<Texel> texels;
    RTCDevice device = nullptr;
    RTCScene scene = nullptr;

    void load(U32 channels = 1) {
        read(&cfg, 1);
        if (std::memcmp(cfg.magic, "SLM1", 4) != 0 || !cfg.size || cfg.size > 8192 ||
            !cfg.triangles || cfg.triangles > 10000000 || !cfg.actors || cfg.actors > 65536 ||
            !cfg.maps || cfg.maps > 4096 || !cfg.mapSize || cfg.mapSize > 256 ||
            !cfg.samples || cfg.samples > 65536 || !cfg.sunSamples || cfg.sunSamples > 65536 ||
            !cfg.threads || cfg.threads > 256) throw std::runtime_error("Bad input header");
        actors.resize(cfg.actors);
        read(actors.data(), actors.size());
        size_t count = 0;
        for (const Actor& a : actors) {
            if (a.material >= cfg.maps || (a.width && a.width < 5) || a.width > cfg.size ||
                a.x > cfg.size - a.width || a.y > cfg.size - a.width)
                throw std::runtime_error("Invalid atlas rectangle or material");
            count += a.count;
        }
        if (count != cfg.triangles) throw std::runtime_error("Triangle count mismatch");
        triangles.resize(count);
        read(triangles.data(), count);
        albedo.resize(size_t(cfg.maps)*cfg.mapSize*cfg.mapSize*channels);
        read(albedo.data(), albedo.size());
        faces.resize(count);
        texels.resize(cfg.size * cfg.size);
        omp_set_num_threads(cfg.threads);
    }

    void build() {
        std::string settings = "threads=" + std::to_string(cfg.threads);
        device = rtcNewDevice(settings.c_str());
        if (!device) throw std::runtime_error("Cannot initialize Embree");
        scene = rtcNewScene(device);
        rtcSetSceneFlags(scene, RTC_SCENE_FLAG_ROBUST);
        RTCGeometry geom = rtcNewGeometry(device, RTC_GEOMETRY_TYPE_TRIANGLE);
        rtcSetSharedGeometryBuffer(geom, RTC_BUFFER_TYPE_VERTEX, 0, RTC_FORMAT_FLOAT3,
                                   triangles.data(), 0, sizeof(Vertex), triangles.size()*3);
        auto* ids = static_cast<U32*>(rtcSetNewGeometryBuffer(
            geom, RTC_BUFFER_TYPE_INDEX, 0, RTC_FORMAT_UINT3, 3*sizeof(U32), triangles.size()));
        if (!ids) throw std::runtime_error("Cannot allocate Embree index buffer");
        std::iota(ids, ids+triangles.size()*3, U32(0));
        rtcCommitGeometry(geom);
        rtcAttachGeometry(scene, geom);
        rtcReleaseGeometry(geom);
        rtcCommitScene(scene);
        if (rtcGetDeviceError(device) != RTC_ERROR_NONE)
            throw std::runtime_error("Embree scene creation failed");
    }

    ~Scene() {
        if (scene) rtcReleaseScene(scene);
        if (device) rtcReleaseDevice(device);
    }

    float reflectance(U32 tri, V2 w) const {
        V2 uv = triangles[tri].texcoord(w);
        U32 s = cfg.mapSize;
        U32 x = std::min(U32(fract(uv.x)*s), s-1);
        U32 y = std::min(U32(fract(uv.y)*s), s-1);
        return albedo[(faces[tri].material*s+y)*s+x];
    }
};

// Rasterize once. Exterior texels use the nearest point of the nearest chart,
// including thin UV islands that miss all centers. Padding extends sqrt(2)
// texels, enough to cover any sample of a bilinear base-level lookup.
void edge(Texel& dst, U32 tri, V2 p, V2 a, V2 b, V2 wa, V2 wb) {
    V2 ab = b-a;
    float t = sat(dot(p-a, ab) / std::max(dot(ab, ab), 1e-18f));
    V2 delta = p - (a + ab*t);
    float d2 = dot(delta, delta);
    if (d2 < dst.distance2) dst = {tri, wa + (wb-wa)*t, d2};
}

Stats rasterize(Scene& s) {
    Stats stats;
    U32 id = 0;
    for (const Actor& actor : s.actors) {
        const int ax = int(actor.x), ay = int(actor.y), dim = int(actor.width);
        V2 bias{float(ax)+2.f, float(ay)+2.f};
        for (U32 j = 0; j < actor.count; ++j, ++id) {
            const Triangle& t = s.triangles[id];
            Face& f = s.faces[id];
            V3 ab = t.b.p - t.a.p, ac = t.c.p - t.a.p;
            f.normal = unit(cross(ab, ac));
            f.material = actor.material;
            if (!dim || dot(f.normal, f.normal) < .5f) continue;
            V2 a = t.a.light*(dim-4.f), b = t.b.light*(dim-4.f), c = t.c.light*(dim-4.f);
            V2 e = b-a, g = c-a;
            float det = e.x*g.y-e.y*g.x;
            if (std::abs(det) < 1e-11f) continue;
            f.du = V2{g.y, -g.x} * (1.f/det);
            f.dv = V2{-e.y, e.x} * (1.f/det);
            V3 da = ab*f.du.x + ac*f.dv.x, db = ab*f.du.y + ac*f.dv.y;
            f.footprint = std::sqrt(.5f*(dot(da, da)+dot(db, db)));
            a = a+bias; b = b+bias; c = c+bias;
            int x0 = std::max(ax, int(std::floor(std::min({a.x,b.x,c.x})-1)));
            int y0 = std::max(ay, int(std::floor(std::min({a.y,b.y,c.y})-1)));
            int x1 = std::min(ax+dim, int(std::ceil(std::max({a.x,b.x,c.x})+1)));
            int y1 = std::min(ay+dim, int(std::ceil(std::max({a.y,b.y,c.y})+1)));
            for (int y=y0; y<y1; ++y) {
                for (int x=x0; x<x1; ++x) {
                    V2 p{float(x)+.5f, float(y)+.5f};
                    V2 w{dot(p-a, f.du), dot(p-a, f.dv)};
                    Texel& out = s.texels[y*s.cfg.size+x];
                    float nearestEdge = std::min({w.x, w.y, 1-w.x-w.y});
                    if (nearestEdge >= -1e-6f) {
                        if (out.distance2 == 0) {
                            if (nearestEdge > 1e-4f &&
                                std::min({out.bary.x, out.bary.y, 1-out.bary.x-out.bary.y}) > 1e-4f)
                                ++stats.conflicts;
                            continue;
                        }
                        out = {id, w, 0};
                        ++stats.centers;
                    } else if (out.distance2 > 0) {
                        if (w.y < 0) edge(out, id, p, a, b, {0,0}, {1,0});
                        if (w.x < 0) edge(out, id, p, a, c, {0,0}, {0,1});
                        if (w.x+w.y > 1) edge(out, id, p, b, c, {1,0}, {0,1});
                    }
                }
            }
        }
    }
    for (const Texel& px : s.texels) stats.shaded += px.tri != invalid;
    return stats;
}

// Rotate a low-discrepancy quadrature around each surface normal. Rotation
// decorrelates adjacent texels without introducing time- or thread-dependent RNG.
U32 mixBits(U32 x) {
    x ^= x >> 16;
    x *= 0x7feb352dU;
    x ^= x >> 15;
    x *= 0x846ca68bU;
    return x ^ (x >> 16);
}
float random01(U32 x) { return float(mixBits(x) >> 8) * (1.f / 16777216.f); }
struct Frame {
    V3 u, v, n;
    Frame(V3 axis, float angle) : n(axis) {
        V3 a = unit(cross(n, std::abs(n.y) < .92f ? V3{0,1,0} : V3{1,0,0}));
        V3 b = cross(n, a);
        u = a*std::cos(angle) + b*std::sin(angle);
        v = cross(n, u);
    }
    V3 tangent(V2 pos) const { return u*pos.x + v*pos.y; }
    V3 hemisphere(V3 h) const { return u*h.x + v*h.y + n*h.z; }
};
struct Sample { V3 hemi; V2 disk, jitter; };

std::vector<Sample> sequence(U32 count, float radius) {
    std::vector<Sample> result(count);
    for (U32 i=0; i<count; ++i) {
        float a = float(tau*std::fmod(i*.6180339887498949, 1.));
        float r2 = (i+.5f)/count;
        float b = float(tau*std::fmod((i+.5)*.7548776662466927, 1.));
        float r = radius * std::sqrt(float(std::fmod((i+.5)*.5698402909980532, 1.)));
        result[i] = {{std::cos(a)*std::sqrt(r2), std::sin(a)*std::sqrt(r2), std::sqrt(1-r2)},
                     {std::cos(b)*r, std::sin(b)*r},
                     {float(r2), float(std::fmod(i*.6180339887498949, 1.))}};
    }
    return result;
}

RTCRay ray(V3 p, V3 d) {
    return {p.x,p.y,p.z, 1e-5f, d.x,d.y,d.z,0.f, 1e8f,~0u,0,0};
}
bool clear(RTCScene scene, V3 p, V3 d) {
    RTCRay r = ray(p, d);
    rtcOccluded1(scene, &r);
    return r.tfar >= 0;
}

// A bounded footprint per direct sample softens undersampled cast shadows.
// Constrain jitter to this triangle to avoid crossing walls at silhouettes.
V2 jittered(V2 w, V2 d) {
    float fraction = 1.f;
    if (w.x+d.x < 0 && d.x < 0) fraction = std::min(fraction, -w.x/d.x);
    if (w.y+d.y < 0 && d.y < 0) fraction = std::min(fraction, -w.y/d.y);
    if (w.x+w.y+d.x+d.y > 1 && d.x+d.y > 0)
        fraction = std::min(fraction, (1-w.x-w.y)/(d.x+d.y));
    return w + d * std::max(fraction, 0.f);
}
