// Offline visibility and single-bounce integration. Requires Embree 4 and OpenMP.
// This helper reads transient data from terrain_bake.py and writes visibility data to stdout.
#include <embree4/rtcore.h>
#include <omp.h>
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <array>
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


template <typename T> void read(T* ptr, size_t count) {
    if (count && std::fread(ptr, sizeof(T), count, stdin) != count)
        throw std::runtime_error("Truncated input");
}
template <typename T> void load(std::vector<T>& values, size_t count) {
    values.resize(count);
    read(values.data(), values.size());
}
template <typename T> void write(const std::vector<T>& values) {
    if (values.size() && std::fwrite(values.data(), sizeof(T), values.size(), stdout) != values.size())
        throw std::runtime_error("Incomplete output");
}

struct Header {
    char magic[4];
    U32 width, height, samples, solar, threads, gridX, gridZ;
    U32 layers, resolution, masks, maskSize, models, count, probes, terrainLayers, water;
    V3 sun;
    float radius, west, south, step, offsetZ, deep, tide;
    void receive() {
        read(this, 1);
        if (std::memcmp(magic, "LND1", 4) || width<4 || height<4 || width>6144 || height>7680 ||
            samples<1 || samples>65536 || solar<1 || solar>65536 || probes<1 || probes>65536 ||
            threads<1 || threads>256 || gridX<2 || gridZ<2 || gridX>4096 || gridZ>4096 ||
            !(step>0) || water>1 || terrainLayers<4 || terrainLayers>5 ||
            layers<terrainLayers || layers>256 || !resolution || resolution>1024 || masks>64 || !maskSize ||
            maskSize>2048 || (maskSize & (maskSize-1)) || models>1024 || count>1000000)
            throw std::runtime_error("Invalid terrain input");
        omp_set_num_threads(threads);
    }
};
struct Vertex { V3 p, normal; V2 uv; };
struct Face { U32 a, b, c, material; };
struct Layer { float scale, threshold; U32 twoSided, mask; };
struct Instance {
    U32 model;
    float xf[12], normal[9];
    V3 point(V3 p) const {
        return {xf[0]*p.x+xf[1]*p.y+xf[2]*p.z+xf[3],
                xf[4]*p.x+xf[5]*p.y+xf[6]*p.z+xf[7],
                xf[8]*p.x+xf[9]*p.y+xf[10]*p.z+xf[11]};
    }
    V3 inverseTranspose(V3 n) const {
        return {normal[0]*n.x+normal[1]*n.y+normal[2]*n.z,
                     normal[3]*n.x+normal[4]*n.y+normal[5]*n.z,
                     normal[6]*n.x+normal[7]*n.y+normal[8]*n.z};
    }
    V3 direction(V3 n) const { return unit(inverseTranspose(n)); }
};
static_assert(sizeof(Header)==108 && sizeof(Vertex)==32 && sizeof(Face)==16 &&
              sizeof(Layer)==16 && sizeof(Instance)==88);

struct Materials {
    std::vector<Layer> layers;
    std::vector<float> luma;
    std::vector<uint8_t> opacity;
    U32 resolution = 0, maskSize = 0;
    void receive(const Header& h) {
        resolution = h.resolution;
        maskSize = h.maskSize;
        load(layers, h.layers);
        for (const Layer& l : layers)
            if (l.mask != invalid && l.mask >= h.masks)
                throw std::runtime_error("Bad opacity layer");
        load(luma, size_t(h.layers)*resolution*resolution);
        load(opacity, size_t(h.masks)*maskSize*maskSize);
    }
    float reflectance(U32 index, V2 uv) const {
        U32 x = std::min(U32(fract(uv.x)*resolution), resolution-1);
        U32 y = std::min(U32(fract(uv.y)*resolution), resolution-1);
        return luma[(index*resolution+y)*resolution+x];
    }
    // Bilinear base-level sampling, normalized repeat with top-left origin.
    bool solid(U32 index, V2 uv) const {
        const Layer& layer = layers[index];
        if (layer.mask==invalid) return true;
        V2 p = uv*float(maskSize) - V2{.5f,.5f};
        U32 mask = maskSize-1;
        U32 x0 = U32(int(std::floor(p.x))) & mask;
        U32 y0 = U32(int(std::floor(p.y))) & mask;
        U32 x1 = (x0+1) & mask, y1 = (y0+1) & mask;
        float u = fract(p.x), v = fract(p.y);
        const uint8_t* tex = opacity.data() + layer.mask*maskSize*maskSize;
        float top = tex[y0*maskSize+x0]*(1-u) + tex[y0*maskSize+x1]*u;
        float bot = tex[y1*maskSize+x0]*(1-u) + tex[y1*maskSize+x1]*u;
        return top*(1-v)+bot*v >= 255.f*layer.threshold;
    }
};

struct Model {
    const Materials* materials = nullptr;
    std::vector<Vertex> vertices;
    std::vector<Face> faces;
    std::vector<float> cumulative;
    RTCScene child = nullptr;
    bool masked = false;
    void receive(const Materials& maps) {
        materials = &maps;
        U32 counts[2];
        read(counts, 2);
        if (!counts[0] || !counts[1] || counts[0]>1000000 || counts[1]>2000000)
            throw std::runtime_error("Unexpected shadow model size");
        load(vertices, counts[0]);
        load(faces, counts[1]);
        float area = 0;
        for (const Face& f : faces) {
            if (std::max({f.a,f.b,f.c}) >= vertices.size() || f.material>=maps.layers.size())
                throw std::runtime_error("Bad face index");
            masked |= maps.layers[f.material].mask != invalid;
            V3 n = geometric(f);
            area += .5f*std::sqrt(dot(n,n));
            cumulative.push_back(area);
        }
        if (!(area > 0)) throw std::runtime_error("Empty model surface");
    }
    V3 geometric(const Face& f) const {
        return cross(vertices[f.b].p-vertices[f.a].p, vertices[f.c].p-vertices[f.a].p);
    }
    V2 texcoord(const Face& f, float u, float v) const {
        return vertices[f.a].uv*(1-u-v) + vertices[f.b].uv*u + vertices[f.c].uv*v;
    }
    V3 normal(const Face& f, float u, float v) const {
        return vertices[f.a].normal*(1-u-v)+vertices[f.b].normal*u+vertices[f.c].normal*v;
    }
    bool solid(U32 prim, float u, float v) const {
        const Face& f = faces[prim];
        return materials->solid(f.material, texcoord(f,u,v));
    }
    static void cutout(const RTCFilterFunctionNArguments* args) {
        const auto& model = *static_cast<const Model*>(args->geometryUserPtr);
        for (U32 i=0; i<args->N; ++i) {
            if (!args->valid[i]) continue;
            if (!model.solid(RTCHitN_primID(args->hit, args->N, i),
                             RTCHitN_u(args->hit, args->N, i),
                             RTCHitN_v(args->hit, args->N, i)))
                args->valid[i] = 0;
        }
    }
    void build(RTCDevice device) {
        child = rtcNewScene(device);
        RTCGeometry geom = rtcNewGeometry(device, RTC_GEOMETRY_TYPE_TRIANGLE);
        rtcSetSharedGeometryBuffer(geom, RTC_BUFFER_TYPE_VERTEX, 0, RTC_FORMAT_FLOAT3,
                                   vertices.data(), 0, sizeof(Vertex), vertices.size());
        rtcSetSharedGeometryBuffer(geom, RTC_BUFFER_TYPE_INDEX, 0, RTC_FORMAT_UINT3,
                                   faces.data(), 0, sizeof(Face), faces.size());
        if (masked) {
            rtcSetGeometryUserData(geom, this);
            rtcSetGeometryIntersectFilterFunction(geom, cutout);
            rtcSetGeometryOccludedFilterFunction(geom, cutout);
        }
        rtcCommitGeometry(geom);
        rtcAttachGeometryByID(child, geom, 0);
        rtcReleaseGeometry(geom);
        rtcCommitScene(child);
    }
};

struct Surface { V3 p, ng, n; };
struct Cell {
    U32 i;
    float x,z;
};
struct GroundVertex { V3 p, n; };
struct Ground {
    // The sample grid and the material-coordinate origin can differ.
    float step=1.f, west=0.f, south=0.f, offsetZ=0.f;
    U32 nx=0, nz=0, layers=0;
    std::vector<float> heights;
    std::vector<std::array<uint8_t,5>> weights;
    std::vector<GroundVertex> vertices;
    std::vector<std::array<U32,3>> faces;
    void receive(const Header& h) {
        nx=h.gridX; nz=h.gridZ; layers=h.terrainLayers;
        step=h.step; west=h.west; south=h.south; offsetZ=h.offsetZ;
        load(heights, nx*nz);
        load(weights, nx*nz);
        vertices.resize(nx*nz);
        faces.reserve((nx-1)*(nz-1)*2);
        for (U32 z=0; z<nz; ++z) {
            for (U32 x=0; x<nx; ++x) {
                U32 i=z*nx+x;
                vertices[i] = {{west+x*step, heights[i], south+z*step},{}};
                if (x==nx-1 || z==nz-1) continue;
                // Diagonal runs from minimum X,Z to maximum X,Z. Both
                // triangles face up in the right-handed Y-up world.
                faces.push_back({i, i+nx+1, i+1});
                faces.push_back({i, i+nx, i+nx+1});
            }
        }
        for (auto f : faces) {
            V3 n = cross(vertices[f[1]].p-vertices[f[0]].p, vertices[f[2]].p-vertices[f[0]].p);
            for (U32 j : f) vertices[j].n = vertices[j].n+n;
        }
        for (GroundVertex& v : vertices) v.n = unit(v.n);
    }
    void attach(RTCDevice device, RTCScene scene, U32 id) const {
        RTCGeometry geom = rtcNewGeometry(device, RTC_GEOMETRY_TYPE_TRIANGLE);
        rtcSetSharedGeometryBuffer(geom, RTC_BUFFER_TYPE_VERTEX, 0, RTC_FORMAT_FLOAT3,
                                   vertices.data(), 0, sizeof(GroundVertex), vertices.size());
        rtcSetSharedGeometryBuffer(geom, RTC_BUFFER_TYPE_INDEX, 0, RTC_FORMAT_UINT3,
                                   faces.data(), 0, sizeof(faces.front()), faces.size());
        rtcCommitGeometry(geom);
        rtcAttachGeometryByID(scene, geom, id);
        rtcReleaseGeometry(geom);
    }
    Cell cell(float gx, float gz) const {
        gx=std::clamp(gx, 0.f, float(nx-1));
        gz=std::clamp(gz, 0.f, float(nz-1));
        U32 x=std::min(U32(gx),nx-2), z=std::min(U32(gz),nz-2);
        return {z*nx+x,gx-x,gz-z};
    }
    float height(float gx, float gz) const {
        Cell c=cell(gx,gz);
        float lo=heights[c.i], hi=heights[c.i+nx+1];
        if (c.x>=c.z)
            return lo*(1-c.x)+hi*c.z+heights[c.i+1]*(c.x-c.z);
        return lo*(1-c.z)+hi*c.x+heights[c.i+nx]*(c.z-c.x);
    }
    V3 point(float gx, float gz) const {
        return {west+gx*step, height(gx,gz), south+gz*step};
    }
    Surface surface(float gx, float gz) const {
        Cell c=cell(gx,gz);
        const auto& a=vertices[c.i];
        const auto& b=vertices[c.i+nx+1];
        const auto& d=vertices[c.i+(c.x>=c.z ? 1 : nx)];
        float u=std::min(c.x,c.z), v=std::abs(c.x-c.z);
        V3 ng = unit(cross(b.p-a.p,d.p-a.p));
        if (c.x < c.z) ng=ng*(-1.f);
        return {point(gx,gz), ng, unit(a.n*(1-u-v)+b.n*u+d.n*v)};
    }
    bool buried(V3 p) const {
        float gx=(p.x-west)/step, gz=(p.z-south)/step;
        return gx>=0 && gx<=nx-1 && gz>=0 && gz<=nz-1 && p.y<height(gx,gz)-.01f;
    }
    float reflectance(V3 p, const Materials& materials) const {
        float gx=(p.x-west)/step, gz=(p.z-south)/step;
        Cell c=cell(gx,gz);
        V2 st{gx,gz+offsetZ};
        float result=0.f, sum=0.f;
        for (U32 i=0; i<layers; ++i) {
            float a=weights[c.i][i]*(1-c.x)+weights[c.i+1][i]*c.x;
            float b=weights[c.i+nx][i]*(1-c.x)+weights[c.i+nx+1][i]*c.x;
            float w=a*(1-c.z)+b*c.z;
            if (w>0) result += materials.reflectance(i, st*materials.layers[i].scale)*w;
            sum += w;
        }
        return sum>0 ? result/sum : 0;
    }
};

struct Scene {
    Header cfg;
    Ground ground;
    Materials materials;
    std::vector<Model> models;
    std::vector<Instance> instances;
    std::vector<uint8_t> detailed;
    RTCDevice device=nullptr;
    RTCScene scene=nullptr;
    void receive() {
        cfg.receive();
        ground.receive(cfg);
        materials.receive(cfg);
        models.resize(cfg.models);
        for (Model& m : models) m.receive(materials);
        load(instances,cfg.count);
        for (const Instance& xf : instances)
            if (xf.model>=models.size()) throw std::runtime_error("Missing placement model");
        // Preserve the full sample budget around ships, piers and their
        // projected shadows, even where the seabed is deep.
        if (cfg.deep>-1e7f) {
            detailed.resize(ground.nx*ground.nz);
            float bottom=*std::min_element(ground.heights.begin(),ground.heights.end());
            for (const Instance& xf : instances) {
                float x0=1e9f,x1=-1e9f,z0=1e9f,z1=-1e9f;
                for (const Vertex& v : models[xf.model].vertices) {
                    V3 p=xf.point(v.p);
                    V3 q=p+cfg.sun*((bottom-p.y)/std::max(.01f,cfg.sun.y));
                    x0=std::min(x0,std::min(p.x,q.x));
                    x1=std::max(x1,std::max(p.x,q.x));
                    z0=std::min(z0,std::min(p.z,q.z));
                    z1=std::max(z1,std::max(p.z,q.z));
                }
                int left=std::max(0,int(std::floor((x0-8.f-ground.west)/ground.step)));
                int right=std::min(int(ground.nx)-1,int(std::ceil((x1+8.f-ground.west)/ground.step)));
                int low=std::max(0,int(std::floor((z0-8.f-ground.south)/ground.step)));
                int high=std::min(int(ground.nz)-1,int(std::ceil((z1+8.f-ground.south)/ground.step)));
                for (int z=low; z<=high; ++z)
                    for (int x=left; x<=right; ++x) detailed[z*ground.nx+x]=1;
            }
        }
    }
    void build() {
        std::string settings="threads="+std::to_string(cfg.threads);
        device=rtcNewDevice(settings.c_str());
        if (!device) throw std::runtime_error("Could not initialize Embree 4");
        for (Model& m : models) m.build(device);
        scene=rtcNewScene(device);
        rtcSetSceneFlags(scene,RTC_SCENE_FLAG_ROBUST);
        ground.attach(device, scene, cfg.count);
        for (U32 i=0; i<instances.size(); ++i) {
            const Instance& xf=instances[i];
            RTCGeometry instance=rtcNewGeometry(device, RTC_GEOMETRY_TYPE_INSTANCE);
            rtcSetGeometryInstancedScene(instance, models[xf.model].child);
            rtcSetGeometryTransform(instance, 0, RTC_FORMAT_FLOAT3X4_ROW_MAJOR, xf.xf);
            rtcCommitGeometry(instance);
            rtcAttachGeometryByID(scene, instance, i);
            rtcReleaseGeometry(instance);
        }
        rtcCommitScene(scene);
        if (rtcGetDeviceError(device)!=RTC_ERROR_NONE)
            throw std::runtime_error("Embree failed to build instance hierarchy");
    }
    ~Scene() {
        if (scene) rtcReleaseScene(scene);
        for (Model& m : models) if (m.child) rtcReleaseScene(m.child);
        if (device) rtcReleaseDevice(device);
    }
};

struct Light { float sky=0, key=0, bounce=0, ao=0; };
struct Pixel { uint8_t r,g,b,a; };

struct Tracer {
    const Scene& scene;
    std::vector<Sample> sky, key, probes, farSky, farKey;
    float dx, dz;
    explicit Tracer(const Scene& s)
        : scene(s), sky(sequence(s.cfg.samples,std::tan(s.cfg.radius*tau/360.f))),
          key(sequence(s.cfg.solar,std::tan(s.cfg.radius*tau/360.f))),
          probes(sequence(s.cfg.probes,0)),
          farSky(sequence(std::min(48u,s.cfg.samples),std::tan(s.cfg.radius*tau/360.f))),
          farKey(sequence(std::min(32u,s.cfg.solar),std::tan(s.cfg.radius*tau/360.f))),
          dx(float(s.cfg.gridX-1)/s.cfg.width), dz(float(s.cfg.gridZ-1)/s.cfg.height) {}

    // One diffuse bounce reflected from the terrain, rock or foliage at the
    // first hit. A second shadow test at this point sees the same cutouts.
    float bounce(const RTCHit& hit, V3 p, V3 dir, V3 toward) const {
        U32 inst=hit.instID[0];
        V3 ng,n;
        float diffuse;
        if (inst==invalid) {
            ng=unit({hit.Ng_x,hit.Ng_y,hit.Ng_z});
            if (dot(dir,ng)>=0 || dot(ng,toward)<=0) return 0;
            const auto& g=scene.ground;
            auto f=g.faces[hit.primID];
            n=unit(g.vertices[f[0]].n*(1-hit.u-hit.v)+g.vertices[f[1]].n*hit.u+
                   g.vertices[f[2]].n*hit.v);
            diffuse=g.reflectance(p,scene.materials);
        } else {
            const Instance& xf=scene.instances[inst];
            const Model& model=scene.models[xf.model];
            const Face& f=model.faces[hit.primID];
            ng=xf.direction(model.geometric(f));
            bool flip=dot(dir,ng)>=0;
            if (flip) {
                if (!scene.materials.layers[f.material].twoSided) return 0;
                ng=ng*(-1.f);
            }
            if (dot(ng,toward)<=0) return 0;
            n=xf.direction(model.normal(f,hit.u,hit.v));
            if (flip) n=n*(-1.f);
            diffuse=scene.materials.reflectance(f.material,model.texcoord(f,hit.u,hit.v));
        }
        float potential=dot(n,toward)*diffuse;
        if (potential>0 && clear(scene.scene,p+ng*epsilon,toward)) return potential;
        return 0.f;
    }

    Light terrain(U32 id) const {
        float gx=(float(id%scene.cfg.width)+.5f)*dx;
        float gz=(float(id/scene.cfg.width)+.5f)*dz;
        const Ground& ground=scene.ground;
        Surface receiver=ground.surface(gx,gz);
        // Keep the full set of samples on land, through the shallows and
        // near the coast. Deep water uses independent shorter sequences.
        bool deep=receiver.p.y<scene.cfg.deep && !scene.detailed.empty() &&
                  !scene.detailed[U32(gz)*ground.nx+U32(gx)];
        const auto& hemisphere=deep?farSky:sky;
        const auto& direct=deep?farKey:key;
        if (scene.cfg.water) {
            if (receiver.p.y>scene.cfg.tide+.5f) return {};
            receiver.p.y=scene.cfg.tide;
            receiver.ng=receiver.n={0,1,0};
        }
        V3 p=receiver.p + receiver.ng*epsilon;
        Frame axis(receiver.n,tau*random01(id));
        Frame solar(scene.cfg.sun,tau*random01(id ^ 0x4b1f6982U));
        V2 shift{random01(id ^ 0xc13e175fU),random01(id ^ 0x4c0efda3U)};
        Light out;
        // Jitter across exactly one atlas texel, re-evaluating the piecewise
        // linear surface at each tap. Thin leaves cast partial shadows.
        for (const Sample& s : direct) {
            float x=gx+(fract(s.jitter.x+shift.x)-.5f)*dx;
            float z=gz+(fract(s.jitter.y+shift.y)-.5f)*dz;
            V3 q=scene.cfg.water ?
                V3{ground.west+x*ground.step,scene.cfg.tide,ground.south+z*ground.step} :
                ground.point(x,z);
            q.y+=epsilon;
            V3 direction=solar.n+solar.tangent(s.disk);
            out.key+=float(clear(scene.scene,q,direction));
        }
        out.key/=float(direct.size());
        float accepted=0;
        for (const Sample& s : hemisphere) {
            V3 d=axis.hemisphere(s.hemi);
            if (dot(receiver.ng,d)<=0) continue;
            ++accepted;
            RTCRayHit hit{};
            hit.ray=ray(p,d);
            hit.hit.geomID=invalid;
            rtcIntersect1(scene.scene, &hit);
            if (hit.hit.geomID==invalid) {
                out.ao+=1;
                out.sky+=float(d.y>0);
            } else {
                float f=sat(hit.ray.tfar*.5f);
                out.ao+=f*f*(3-2*f);
                V3 toward=unit(solar.n+solar.tangent(s.disk));
                out.bounce+=bounce(hit.hit,p+d*hit.ray.tfar,d,toward);
            }
        }
        accepted=std::max(accepted,1.f);
        out.sky/=accepted;
        out.bounce/=accepted;
        out.ao/=accepted;
        return out;
    }

    // Sample model surfaces rather than pivots, which may be buried. Estimate
    // visibility relative to the unobstructed sky at those same orientations.
    V2 visibility(U32 index) const {
        const Instance& xf=scene.instances[index];
        const Model& m=scene.models[xf.model];
        float totalArea=m.cumulative.back();
        float scale2=0;
        for (int c=0; c<3; ++c)
            scale2=std::max(scale2,sq(xf.xf[c])+sq(xf.xf[c+4])+sq(xf.xf[c+8]));
        float size2=totalArea*scale2;
        U32 count=size2>100 ? 144 : size2>6 ? 72 : size2>.2f ? 36 : 20;
        float visible=0, eligible=0, lit=0, weight=0;
        U32 hits=0;
        for (U32 j=0; j<6*count && hits<count; ++j) {
            U32 seed=mixBits(index ^ (0x9e3779b9U*(j+1)));
            float area=random01(seed)*totalArea;
            auto it=std::upper_bound(m.cumulative.begin(),m.cumulative.end(),area);
            U32 face=std::min(U32(it-m.cumulative.begin()),U32(m.faces.size()-1));
            const Face& f=m.faces[face];
            float u=random01(seed^0x2ccc1986U), v=random01(seed^0x824bef76U);
            if (u+v>1) { u=1-u; v=1-v; }
            if (m.masked && !m.solid(face,u,v)) continue;
            V3 pos=xf.point(m.vertices[f.a].p*(1-u-v)+m.vertices[f.b].p*u+m.vertices[f.c].p*v);
            if (scene.ground.buried(pos)) continue;
            // The CDF uses local triangle areas. The inverse-transpose
            // length corrects anisotropic scaling. The absolute determinant
            // is constant across this placement and cancels in the ratio.
            V3 vector=xf.inverseTranspose(unit(m.geometric(f)));
            float areaScale=std::sqrt(dot(vector,vector));
            V3 ng=unit(vector);
            V3 n=xf.direction(m.normal(f,u,v));
            if (scene.materials.layers[f.material].twoSided && n.y<0) {
                ng=ng*(-1.f);
                n=n*(-1.f);
            }
            if (dot(n,ng)<.05f) n=ng;
            if (n.y<-.65f || dot(n,n)<.5f) continue;
            ++hits;
            V3 p=pos+ng*epsilon;
            Frame axis(n,tau*random01(seed^0xe1b304d9U));
            for (const Sample& sample : probes) {
                V3 d=axis.hemisphere(sample.hemi);
                if (d.y<=0 || dot(ng,d)<=0) continue;
                eligible+=areaScale;
                if (clear(scene.scene,p,d)) visible+=areaScale;
            }
            float cosine=dot(n,scene.cfg.sun)*areaScale;
            if (cosine>0 && dot(ng,scene.cfg.sun)>0) {
                weight+=cosine;
                if (clear(scene.scene,p,scene.cfg.sun)) lit+=cosine;
            }
        }
        // Sparse masked flowers and partially submerged stones may have
        // no surviving sample. Estimate from their highest vertex instead.
        if (eligible<=0 || weight<=0) {
            V3 top=xf.point(m.vertices[0].p);
            for (const Vertex& v : m.vertices) {
                V3 p=xf.point(v.p);
                if (p.y>top.y) top=p;
            }
            top.y+=epsilon;
            if (eligible<=0) {
                for (const Sample& sample : probes) {
                    V3 h=sample.hemi;
                    visible+=float(clear(scene.scene,top,{h.x,h.z,h.y}));
                    eligible++;
                }
            }
            if (weight<=0) {
                weight=1;
                lit=float(clear(scene.scene,top,scene.cfg.sun));
            }
        }
        return {sat(visible/eligible),sat(lit/weight)};
    }
};

// Filter sky, ambient and bounced light along continuous terrain. Do not
// blur the directional channel, which contains fine plant silhouettes.
Pixel resolve(U32 id, const Scene& scene, const std::vector<Light>& light) {
    int width=int(scene.cfg.width), height=int(scene.cfg.height);
    int x=int(id%width), z=int(id/width);
    Light v=light[id];
    float sum=1.f, total=1.f, sky=v.sky, ao=v.ao, bounce=v.bounce;
    for (int j=-2; j<=2; ++j) {
        if (z+j<0 || z+j>=height) continue;
        for (int i=-2; i<=2; ++i) {
            if (!(i||j) || x+i<0 || x+i>=width) continue;
            const Light& l=light[(z+j)*width+x+i];
            float edge=1.f/(1.f+72.f*(sq(l.ao-v.ao)+sq(l.sky-v.sky)));
            float d=float(j*j+i*i);
            float w=edge*std::exp(-.8f*d);
            sum+=w;
            sky+=l.sky*w;
            ao+=l.ao*w;
            float wb=edge*std::exp(-.32f*d);
            total+=wb;
            bounce+=l.bounce*wb;
        }
    }
    auto byte=[](float v){return uint8_t(255.f*sat(v)+.5f);};
    return {byte(sky/sum),byte(v.key),byte(std::sqrt(bounce/total)),
            std::max(uint8_t(1),byte(ao/sum))};
}

void bake() {
    Scene scene;
    scene.receive();
    scene.build();
    Tracer tracer(scene);
    const double start=omp_get_wtime();
    const int count=int(scene.cfg.count), pixels=int(scene.cfg.width*scene.cfg.height);
    std::vector<float> sky(count),sun(count);
    if (!scene.cfg.water) {
        #pragma omp parallel for schedule(dynamic,16)
        for (int i=0; i<count; ++i) {
            V2 v=tracer.visibility(i);
            sky[i]=v.x;
            sun[i]=v.y;
        }
        if (count>128) std::fprintf(stderr,"Placement probes %.1f s\n",omp_get_wtime()-start);
    }
    write(sky);
    write(sun);
    std::vector<Light> light(pixels);
    int step=std::max((pixels+19)/20,1);
    for (int base=0; base<pixels; base+=step) {
        int end=std::min(base+step,pixels);
        #pragma omp parallel for schedule(dynamic,64)
        for (int i=base; i<end; ++i) light[i]=tracer.terrain(i);
        if (pixels>65536)
            std::fprintf(stderr,"%s %.1f%%, %.1f s\n",scene.cfg.water?"Tide":"Terrain",
                         100.*end/pixels,omp_get_wtime()-start);
    }
    std::vector<Pixel> result(pixels);
    #pragma omp parallel for schedule(dynamic,4096)
    for (int i=0; i<pixels; ++i) result[i]=resolve(i,scene,light);
    write(result);
}

int main() {
    try {
        bake();
        return 0;
    } catch (const std::exception& e) {
        std::fprintf(stderr,"trace-terrain: %s\n",e.what());
        return 1;
    }
}
