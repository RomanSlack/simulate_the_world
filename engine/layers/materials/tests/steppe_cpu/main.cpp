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
        double e = M_PI / 4, a = 1.75; f.sun = F4(cos(e) * cos(a), cos(e) * sin(a), sin(e), 1);
    }
    void camera(double x, double h) { // metres east of a fixed point, above the ground
        double c[3] = {-1828830.25 + x, -4604470.5, 4126500.75 + h}, I = 122885000 + x / UNIT, J = 1105929000;
        for (int k = 0; k < 3; k++) { double u = c[k] * 256; f.cam[k] = (int)floor(u); f.cam_sub[k] = float(u - floor(u)); }
        f.ij[0] = (uint32_t)floor(I); f.ij[1] = (uint32_t)J; f.ij[2] = 4; f.ij[3] = 1;
        f.ri = F4(1 / UNIT, 0, 0, I - floor(I)); f.rj = F4(0, 1 / UNIT, 0, 0);
        f.ei = F4(UNIT, 0, 0, UNIT); f.ej = F4(0, UNIT, 0, h); f.up = F4(0, 0, 1, 0);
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

    // 4. The hand-over to the sagebrush `shrubs` draws: half the plants, from all of their cells and not one side of them.
    auto down = [&](float x0, float x1, float fm) { std::mt19937 q(11); s.camera(0, 0); s.f.sage = F4(x0, x1, 0, 0); s.in.clear();
        for (int i = 0; i < 60000; i++) { double az = M_PI * u(q), d = 100 + 3 * u(q); s.in.push_back(F4(d * cos(az), d * sin(az), 1.2, 3)); s.in.push_back(F4(0.01, 0, -1, fm)); }
        s.run(3); s.f.sage = F4(0, 1, 0, 0); double n = 0, side = 0;
        for (size_t i = 0; i < s.out.size(); i++) if (s.out[i].x > 0.5) { double j = (s.in[2 * i].y / UNIT + 1105929000) / 1024; n++; side += j - floor(j); }
        return std::pair<double, double>(n / s.out.size(), side / n); };
    auto all = down(0, 1, 0.001f), half = down(90, 110, 0.001f);
    expect("plants at the middle of the hand-over, share of all", half.first / all.first, 0.4, 0.6);
    expect("their mean place across the cell", half.second, 0.45, 0.55);
    expect("the same plants in the march to the sun", down(90, 110, 0).first / down(0, 1, 0).first, 0.4, 0.6);
    expect("and none before it starts", down(200, 300, 0).first, -1, 1e-6);

    // 5. Walking away from a bush 100 m off, in steps of 0.25% of the footprint (10 frames of a walk): its outline and leaves change little by little.
    double flip = 0, flip_at = 0, leaf = 0, leaf_at = 0; s.camera(0, 1.7);
    for (int w = 0; w < 8; w++) {
        std::mt19937 q(100 + w); std::uniform_real_distribution<double> v(0, 1); double y0 = 40 * u(q); std::vector<F4> was;
        for (double f = 0.045; f < 0.17; f *= 1.0025) {
            std::mt19937 e(w); s.in.clear();
            for (int i = 0; i < 800; i++) { s.in.push_back(F4(92, y0 + 2 * v(e), -1.7 + 1.1 * v(e), 16)); s.in.push_back(F4(1, 0, -0.001, f / 100)); }
            s.run(3); int hit = 0, other = 0, both = 0; double d2 = 0, m2 = 0;
            if (!was.empty()) for (size_t i = 0; i < was.size(); i++) { bool a = was[i].x > 0.5, b = s.out[i].x > 0.5; hit += a || b; other += a != b; if (a && b) { both++; d2 += pow(s.out[i].z - was[i].z, 2); m2 += pow(was[i].z, 2); } }
            if (hit > 100 && double(other) / hit > flip) { flip = double(other) / hit; flip_at = f; }
            if (both > 100 && sqrt(d2 / m2) > leaf) { leaf = sqrt(d2 / m2); leaf_at = f; }
            was = s.out;
        }
    }
    printf("largest changes at footprints %.3f and %.3f m\n", flip_at, leaf_at);
    expect("share of a bush's outline that changes in one step", flip, -1, 0.10);
    expect("change of its leaf pattern over the pattern's rms", leaf, -1, 0.45);

    // 6. A ray that skims the flat meets the nearest bush of either lattice, however often it runs out of steps.
    s.camera(0, 1.7); s.in.clear();
    for (int i = 0; i < 20000; i++) { double az = M_PI * u(r), d = 300 + 200 * u(r), g = 1.7 / d, len = 1.0 / g, c = sqrt(1 - g * g); // from 1 m over the ground to the ground
        s.in.push_back(F4((d - len) * cos(az), (d - len) * sin(az), -0.7, 0.98 * len)); s.in.push_back(F4(c * cos(az), c * sin(az), -g, PIX)); }
    s.run(4); int met = 0, wrong = 0; for (auto& o : s.out) if (o.z > 0.5) { met++; wrong += o.x < 0.5 || fabs(o.y - o.w) > 0.05; }
    expect("grazing rays that meet a bush", double(met) / s.out.size(), 0.3, 1);
    expect("of those, share that shows another one than the nearest", double(wrong) / met, -1, 0.0005);

    // 7. Where the blades hand over (30 to 60 m), no bush nearer than that shows its top over the ground behind it.
    s.camera(0, 1.7); s.f.up.w = 30; s.f.sun.w = 60; s.in.clear();
    for (int i = 0; i < 20000; i++) { double az = M_PI * u(r), d = 45 + 15 * u(r), g = 1.7 / hypot(d, 1.7), c = sqrt(1 - g * g); s.in.push_back(F4(0, 0, 0, d)); s.in.push_back(F4(c * cos(az), c * sin(az), -g, PIX)); }
    s.run(4); int seen = 0, close = 0; for (auto& o : s.out) if (o.x > 0.5) { seen++; close += o.y < 29; }
    expect("rays to ground 30 to 60 m away that meet a bush", double(seen) / s.out.size(), 0.02, 1);
    expect("of those, share that meets it nearer than 29 m", double(close) / seen, -1, 1e-6);
    return bad != 0;
}
