// Runs snow_main (compiled from snow.slang by tests/far.rs) on a plane seen from 1 m to 300 km.
//   driver FRAME SAMPLES THREADS
// FRAME: 24 floats (alb_fresh, alb_aged, shape, relief, span px, octaves, 6 unused), then the
// octaves as pass.rs writes them (oct uint4 x n, off uint4 x n), then relief_off int4.
// Every group of 8 x 8 pixels has its own place on a 20 km patch, at one distance and one view.
#include KERNEL
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <random>
#include <thread>
#include <vector>
typedef double D;
struct D3 { D x, y, z; };
static D3 operator+(D3 a, D3 b) { return {a.x + b.x, a.y + b.y, a.z + b.z}; }
static D3 operator*(D3 a, D s) { return {a.x * s, a.y * s, a.z * s}; }
static D dot(D3 a, D3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static D3 cross(D3 a, D3 b) { return {a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x}; }
typedef Vector<float, 4> F4;
static F4 f4(D x, D y, D z, D w) { F4 v; v.x = x; v.y = y; v.z = z; v.w = w; return v; }
static F4 f4(D3 a, D w) { return f4(a.x, a.y, a.z, w); }
static const int SIZE = 24;

struct Tex : IRWTexture
{
    F4 v;
    std::vector<F4> px;
    Tex(F4 x) : v(x), px(SIZE * SIZE) {}
    TextureDimensions GetDimensions(int) override { TextureDimensions d = {}; d.width = d.height = SIZE; d.numberOfLevels = 1; return d; }
    void Load(const int32_t*, void* o, size_t n) override { memcpy(o, &v, n); }
    void Sample(SamplerState, const float*, void* o, size_t n) override { memcpy(o, &v, n); }
    void SampleLevel(SamplerState, const float*, float, void* o, size_t n) override { memcpy(o, &v, n); }
    void* refAt(const uint32_t* l) override { return &px[l[1] * SIZE + l[0]]; }
};

struct Case { const char* name; D f, slope, sun, storm; };
static const Case CASES[] = {
    {"flat F 0.25", 0.25, 0, 35, 0}, {"flat F 0.5", 0.5, 0, 35, 0}, {"flat F 0.75", 0.75, 0, 35, 0},
    {"flat F 1", 1, 0, 35, 0},       {"flat F 1 low sun", 1, 0, 10, 0}, {"30 deg F 0.5", 0.5, 30, 35, 0},
    {"50 deg F 1", 1, 50, 35, 0},    {"storm 1 cm", 0, 0, 35, 0.01}, {"storm 3 cm", 0, 0, 35, 0.03},
    {"storm 6 cm", 0, 0, 35, 0.06},  {"storm 3 cm on F 0.5", 0.5, 0, 35, 0.03},
};

int main(int argc, char** argv)
{
    FILE* fp = fopen(argv[1], "rb");
    float k[24];
    if (!fp || fread(k, 4, 24, fp) != 24) return 1;
    int no = int(k[17]);
    std::vector<uint32_t> oc(8 * no + 4);
    if (fread(oc.data(), 4, oc.size(), fp) != oc.size()) return 1;
    int n = atoi(argv[2]) / 64, threads = atoi(argv[3]);
    const D lat = 40.58 * M_PI / 180, lon = -111.65 * M_PI / 180, px = 2 * tan(M_PI / 6) / 1080;
    const D rn = 6378137.0 / sqrt(1 - 0.00669437999014 * sin(lat) * sin(lat)), h = 2500;
    D3 up = {cos(lat) * cos(lon), cos(lat) * sin(lon), sin(lat)}, ea = {-sin(lon), cos(lon), 0}, nn = cross(up, ea);
    D3 org = {(rn + h) * up.x, (rn + h) * up.y, (rn * (1 - 0.00669437999014) + h) * up.z};
    printf("case|dist|foot|cover|sd|r|g|b|crowns|load\n");
    for (const Case& c : CASES)
        for (D dist : {1., 3., 10., 30., 100., 300., 1e3, 3e3, 1e4, 3e4, 1e5, 3e5})
        {
            D sl = c.slope * M_PI / 180, el = 35 * M_PI / 180, se = c.sun * M_PI / 180;
            D3 nrm = up * cos(sl) + nn * -sin(sl), upslope = cross(nrm, ea); // faces south
            D3 sun = nn * -cos(se) * 0.8 + ea * (cos(se) * 0.6);
            sun = sun + up * sin(se);
            D foot = dist * px, major = foot / sin(el);
            std::vector<std::vector<D>> acc(threads, std::vector<D>(8, 0.0));
            std::vector<std::thread> ts;
            for (int t = 0; t < threads; t++)
                ts.emplace_back([&, t] {
                    std::mt19937_64 g(77 + t);
                    std::uniform_real_distribution<D> U(0, 1);
                    Tex one(f4(1, 1, 1, 1)), zero(f4(0, 0, 0, 0)), region(f4(c.f, 1, 0.3, 2.0 / 255)), glob(f4(c.f, 0, 0, 0)), snow(f4(0, 0, 0, 0)), ground(f4(0, 0, 0, 0));
                    auto F = std::make_unique<SnowFrame_natural_0>();
                    memset(F.get(), 0, sizeof(*F));
                    GlobalParams_0 gp = {};
                    gp.F_0 = F.get();
                    gp.vis_depth_0.texture = &one; gp.region_tex_0.texture = &region; gp.global_tex_0.texture = &glob;
                    gp.drift_map_0.texture = &zero; gp.terrain_normal_0.texture = &zero; gp.sun_vis_0.texture = &one; gp.bed_map_0.texture = &zero;
                    gp.out_snow_0.texture = &snow; gp.out_ground_0.texture = &ground;
                    for (int i = t; i < n; i += threads)
                    {
                        D az = U(g) * 2 * M_PI;
                        D3 flat = ea * cos(az) + upslope * sin(az), side = cross(nrm, flat);
                        D3 eye = flat * cos(el) + nrm * sin(el);
                        D3 at = org + ea * ((U(g) - 0.5) * 2e4) + upslope * ((U(g) - 0.5) * 2e4) + ea * U(g) + nn * U(g);
                        D3 cam = at + eye * dist;
                        auto& M = F->inv_view_proj_0.data_0;
                        M[0] = f4(side * (foot * SIZE / 2), 0); M[1] = f4(flat * (-major * SIZE / 2), 0); M[3] = f4(eye * -dist, 1);
                        F->camera_0 = f4(cam, px);
                        D q[3] = {cam.x * 256, cam.y * 256, cam.z * 256};
                        F->cam_units_0.x = int(floor(q[0])); F->cam_units_0.y = int(floor(q[1])); F->cam_units_0.z = int(floor(q[2]));
                        F->cam_frac_0 = f4(q[0] - floor(q[0]), q[1] - floor(q[1]), q[2] - floor(q[2]), 1);
                        F->sun_0 = f4(sun, 0); F->sun_w_0 = f4(1.0, 0.95, 0.86, 0); F->sky_w_0 = f4(0.18, 0.24, 0.36, 0);
                        F->region_0 = f4(45, -115, 120, 0.1); F->region_size_0 = f4(1200, 1200, 35, -105); F->global_0 = f4(90, -180, 20, 0);
                        F->alb_fresh_0 = f4(k[0], k[1], k[2], k[3]); F->alb_aged_0 = f4(k[4], k[5], k[6], k[7]);
                        F->shape_0 = f4(k[8], k[9], k[10], k[11]); F->relief_0 = f4(k[12], k[13], k[14], k[15]);
                        F->misc_0 = f4(k[16], 926, 5560, no);
                        memcpy(&F->oct_0, oc.data(), 16 * no); memcpy(&F->off_0, oc.data() + 4 * no, 16 * no); memcpy(&F->relief_off_0, oc.data() + 8 * no, 16);
                        if (c.storm > 0)
                        {
                            D3 d = org * (1 / sqrt(dot(org, org)));
                            F->domain_0 = f4(d, 1.0); F->shaded_0 = F->sunny_0 = f4(c.storm, 0, 0.1, 0); F->plants_0 = f4(0.6, 0, 0, 0);
                        }
                        ComputeVaryingInput v = {};
                        v.startGroupID = {1, 1, 0}; v.endGroupID = {2, 2, 1};
                        snow_main(&v, nullptr, &gp);
                        for (int y = 8; y < 16; y++) for (int x = 8; x < 16; x++)
                        {
                            F4 s = snow.px[y * SIZE + x], o = ground.px[y * SIZE + x];
                            auto& A = acc[t];
                            A[0] += s.w; A[1] += s.w * s.w; A[2] += s.x; A[3] += s.y; A[4] += s.z; A[5] += o.w; A[6] += o.z; A[7] += 1;
                        }
                    }
                });
            for (auto& t : ts) t.join();
            D s[8] = {};
            for (auto& v : acc) for (int j = 0; j < 8; j++) s[j] += v[j];
            D m = s[0] / s[7], w = std::max(s[0], 1e-9);
            printf("%s|%.0f|%.4f|%.4f|%.4f|%.4f|%.4f|%.4f|%.4f|%.4f\n", c.name, dist, foot, m, sqrt(std::max(s[1] / s[7] - m * m, 0.0)), s[2] / w, s[3] / w, s[4] / w, s[5] / s[7], s[6] / s[7]);
            fflush(stdout);
        }
}
