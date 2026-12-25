// Runs the steppe shader on the CPU (tests/steppe_shader.rs) over flat, evenly planted ground.
#include "probe.cpp"
#include <cmath>
#include <cstdio>
#include <cstring>
#include <functional>
#include <random>
#include <vector>
typedef Vector<float, 4> F4;
static const double UNIT = 0.00215, PIX = 0.00107; // metres per lattice unit, footprint per metre

// MatFrame up to steppe_sage, by layout: slangc numbers the generated member names anew when the shader changes.
struct Frame {
    float inv_view_proj[16]; int32_t cam[4]; float cam_sub[4], lod[4], relief[4]; uint32_t dims[4];
    float east[4], north[4], cam_plane[4]; int32_t pvt[4], lvl_page[24][4]; float lvl_frac[24][4];
    uint32_t ij[4]; F4 ri, rj, ei, ej, up, sun, cover, sage; float later[64];
};

struct Constant : ITexture { // every texel the same
    float f[4]; uint32_t u[4]; bool ints;
    Constant(float a, float b, float c, float d) : f{a, b, c, d}, ints(false) {}
    Constant(uint32_t a, uint32_t b, uint32_t c) : u{a, b, c, 0}, ints(true) {}
    void get(void* o, size_t n) { memcpy(o, ints ? (void*)u : (void*)f, n); }
    TextureDimensions GetDimensions(int) override { return {}; }
    void Load(const int32_t*, void* o, size_t n) override { get(o, n); }
    void Sample(SamplerState, const float*, void* o, size_t n) override { get(o, n); }
    void SampleLevel(SamplerState, const float*, float, void* o, size_t n) override { get(o, n); }
};

struct Shader {
    Frame f; std::vector<uint32_t> octs; GlobalParams_0 g; std::vector<F4> in, out;
    Constant ground{0, 0, 0, 0}, density{60u, 150u, 128u}, cover{0.5f, 0.15f, 0.05f, 1}, normal{0.5f, 0.5f, 1, 1};
    Shader() {
        memset((void*)&f, 0, sizeof f); memset((void*)&g, 0, sizeof g);
        std::mt19937 r(5);
        for (int i = 0; i < 16 * 20; i++) octs.push_back(r()); // 16 octaves of random seeds
        g.F_0 = (decltype(g.F_0))&f; g.octs_0.data = (decltype(g.octs_0.data))octs.data(); g.octs_0.count = 16;
        g.ground_0.texture = &ground; g.density_0.texture = &density; g.land_cover_0.texture = &cover; g.terrain_normal_0.texture = &normal;
        f.dims[0] = 1920; f.dims[1] = 1080; f.dims[2] = 1; f.cover = F4(500, 500, 0.001f, 0.001f); f.sage = F4(0, 1, 0, 0);
        double e = M_PI / 4, a = 1.75; f.sun = F4(cos(e) * cos(a), cos(e) * sin(a), sin(e), 60);
    }
    void camera(double x, double h) { // metres east of a fixed point, above the ground
        double c[3] = {-1828830.25 + x, -4604470.5, 4126500.75 + h}, I = 122885000 + x / UNIT, J = 1105929000;
        for (int k = 0; k < 3; k++) { double u = c[k] * 256; f.cam[k] = (int)floor(u); f.cam_sub[k] = float(u - floor(u)); }
        f.ij[0] = (uint32_t)floor(I); f.ij[1] = (uint32_t)J; f.ij[2] = 4; f.ij[3] = 1;
        f.ri = F4(1 / UNIT, 0, 0, I - floor(I)); f.rj = F4(0, 1 / UNIT, 0, 0);
        f.ei = F4(UNIT, 0, 0, UNIT); f.ej = F4(0, UNIT, 0, h); f.up = F4(0, 0, 1, 30);
    }
    void run(int kind) {
        uint32_t n = in.size() / 2; out.assign(n, F4(0, 0, 0, 0));
        g.pin_0.data = in.data(); g.pin_0.count = in.size(); g.pout_0.data = out.data(); g.pout_0.count = n;
        ComputeVaryingInput v; v.startGroupID = uint3(0, kind, 0); v.endGroupID = uint3(n, kind + 1, 1);
        steppe_probe(&v, nullptr, &g);
    }
};

int main() {
    Shader s; std::mt19937 r(3); std::uniform_real_distribution<double> u(-1, 1); int bad = 0;
    auto expect = [&](const char* what, double x, double lo, double hi) { bool ok = x > lo && x < hi; bad += !ok; printf("%s %s: %.3f (%.2f to %.2f)\n", ok ? "ok  " : "FAIL", what, x, lo, hi); };

    // 1. The same rays through the same plants, the camera 5 cm further on.
    std::vector<F4> rays, first;
    for (int i = 0; i < 8000; i++) { double az = 0.6 * u(r); rays.push_back(F4(8, 4 * u(r), 1.3, 12)); rays.push_back(F4(0.99 * cos(az), 0.99 * sin(az), -0.12, 0.001)); }
    for (double x : {0.0, 0.05}) { s.camera(x, 1.7); s.in = rays; for (size_t i = 0; i < s.in.size(); i += 2) { s.in[i].x -= x; s.in[i].z -= 1.7f; } s.run(0); if (x == 0) first = s.out; }
    int hits = 0, moved = 0;
    for (size_t i = 0; i < first.size(); i++) if (first[i].x > 0.5) { hits++; moved += s.out[i].x < 0.5 || fabs(s.out[i].y - first[i].y) > 0.02 || fabs(s.out[i].z - first[i].z) > 0.1; }
    expect("rays that hit a plant", double(hits) / first.size(), 0.2, 0.9);
    expect("of those, share that sees another leaf pattern after a 5 cm step", double(moved) / hits, -1, 0.01);

    // 2. Mean light from the steppe where only the bushes are still drawn, over the drawn plants' and the far mean's.
    auto light = [&](double foot) {
        double dist = foot / PIX, el = M_PI / 18, sum = 0; s.camera(0, dist * sin(el)); s.in.clear();
        for (int i = 0; i < 6000; i++) { double az = M_PI * u(r), d = dist * cos(el) + 0.15 * dist * u(r); s.in.push_back(F4(d * cos(az), d * sin(az), -dist * sin(el) - d * d / 12742000, PIX)); s.in.push_back(F4(0, 0, 0, 0)); }
        s.run(1); for (auto& o : s.out) sum += o.w; return sum / s.out.size(); };
    double near = light(0.09), mid = light(0.25), far = light(0.70);
    expect("light at 230 m over the mean of 85 and 650 m", 2 * mid / (near + far), 0.85, 1.15);

    // 3. Patchiness on both sides of the footprints where headcount changes octave.
    auto spread = [&](double along) { std::mt19937 q(7); s.in.clear(); for (int i = 0; i < 20000; i++) { s.in.push_back(F4(9e4 * u(q), 9e4 * u(q), along, 0.092)); s.in.push_back(F4(0, 0, 0, 0)); } s.run(2); double m = 0; for (auto& o : s.out) m += o.x * o.x; return sqrt(m / s.out.size()); };
    for (int k : {10, 11, 12}) { double at = UNIT * (1 << k) / 1.6; expect("headcount spread across an octave step", spread(at * 1.002) / spread(at * 0.998), 0.95, 1.05); }
    return bad != 0;
}
