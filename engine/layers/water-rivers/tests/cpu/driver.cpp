// Runs fs_rivers (compiled from far.slang) over straight reaches at a set of pixel footprints.
// Every sample has its own camera at the same distance, elevation and random azimuth, so one
// mean belongs to one footprint. Prints one line per reach, view and distance.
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
typedef Vector<float, 4> F4;
static F4 f4(D x, D y, D z, D w) { F4 v; v.x = x; v.y = y; v.z = z; v.w = w; return v; }
static F4 f4(D3 a, D w) { return f4(a.x, a.y, a.z, w); }
static float bits(uint32_t u) { float f; memcpy(&f, &u, 4); return f; }

struct Tex : ITexture
{
    float v;
    Tex(float x) : v(x) {}
    TextureDimensions GetDimensions(int) override { TextureDimensions d = {}; d.width = d.height = 1; d.numberOfLevels = 1; return d; }
    void Load(const int32_t*, void* o, size_t n) override { for (size_t i = 0; i < n / 4; i++) ((float*)o)[i] = v; }
    void Sample(SamplerState, const float*, void* o, size_t n) override { Load(nullptr, o, n); }
    void SampleLevel(SamplerState, const float*, float, void* o, size_t n) override { Load(nullptr, o, n); }
};

struct Reach { const char* name; D hw, d, u, slope; int bed; D step; };
static const Reach REACHES[] = {
    {"brook 1.2 m cascade", 0.6, 0.15, 0.6, 0.10, 1, 0},
    {"creek 4 m step-pool", 2.0, 0.35, 0.9, 0.045, 2, 0},
    {"creek 10 m plane-bed", 5.0, 0.45, 1.3, 0.025, 3, 0},
    {"river 16 m pool-riffle", 8.0, 0.60, 1.0, 0.006, 4, 0},
    {"river 20 m dune", 10.0, 1.0, 0.6, 0.0005, 5, 0},
};

int main(int argc, char** argv)
{
    int n = argc > 1 ? atoi(argv[1]) : 20000, threads = argc > 2 ? atoi(argv[2]) : 4;
    const D a = 6378137.0, e2 = 0.00669437999014, lat = 40.62 * M_PI / 180, lon = -111.75 * M_PI / 180, h0 = 1500;
    const D rn = a / sqrt(1 - e2 * sin(lat) * sin(lat));
    D3 up = {cos(lat) * cos(lon), cos(lat) * sin(lon), sin(lat)}, ea = {-sin(lon), cos(lon), 0};
    D3 no = {-sin(lat) * cos(lon), -sin(lat) * sin(lon), cos(lat)};
    D3 org = {(rn + h0) * cos(lat) * cos(lon), (rn + h0) * cos(lat) * sin(lon), (rn * (1 - e2) + h0) * sin(lat)};
    const D px = 2 * tan(M_PI / 6) / 1080, sunEl = 45 * M_PI / 180;
    D3 sun = ea * (cos(sunEl) * 0.5) + no * (-cos(sunEl) * 0.8660254) + up * sin(sunEl);
    printf("reach|elev|dist|foot_major|width_ratio|alpha|r|g|b|foam|sv|wet_m_per_bank|bed\n");
    for (const Reach& r : REACHES)
        for (D el : {60.0, 25.0})
            for (D dist : {3., 6., 12., 25., 50., 100., 200., 400., 800., 1600., 3200., 6400.})
            {
                D se = sin(el * M_PI / 180), ce = cos(el * M_PI / 180), foot = dist * px, major = foot / se;
                D span = r.hw * 1.15 + 2 * major + 0.8; // half width of the sampled strip
                const D len = 3000, fr = r.u / sqrt(9.80665 * r.d);
                RiverSegment_0 seg;
                seg.a_0 = f4(-len / 2, 0, len / 2, 0);
                seg.b_0 = f4(h0 + r.slope * len / 2, h0 - r.slope * len / 2, r.hw, r.d);
                seg.c_0 = f4(r.u, fr, bits(0), r.slope);
                seg.d_0 = f4(0, bits(uint32_t(r.bed)), 0, 0);
                std::vector<uint32_t> items(17, 0xffffffffu), start = {0, 17};
                items[16] = 0;
                F4 plume = f4(0, 0, 0, 0);
                std::vector<std::vector<D>> acc(threads, std::vector<D>(10, 0.0));
                std::vector<std::thread> ts;
                for (int t = 0; t < threads; t++)
                    ts.emplace_back([&, t] {
                        std::mt19937_64 g(1000 + t);
                        std::uniform_real_distribution<D> U(0, 1);
                        RiverPassFrame_natural_0 pf = {};
                        RiverFrame_0 rf = {};
                        Tex one(1), zero(0);
                        F4 res[2];
                        GlobalParams_0 gp = {};
                        gp.river_frame_0 = &rf; gp.pf_0 = &pf;
                        gp.river_segments_0 = {&seg, 1}; gp.river_cell_start_0 = {start.data(), 2};
                        gp.river_cell_items_0 = {items.data(), items.size()}; gp.river_plumes_0 = {&plume, 1};
                        gp.res_0 = {res, 2};
                        gp.depth_tex_0.texture = &one; gp.sun_vis_0.texture = &one; gp.stone_material_0.texture = &zero;
                        gp.wake_map_0.texture = &zero; gp.free_map_0.texture = &zero; gp.bank_scene_0.texture = &zero;
#ifdef HAS_LOCAL_SUN
                        gp.local_sun_0.texture = &one; gp.ground_depth_0.texture = &one;
#endif
                        for (int i = t; i < n; i += threads)
                        {
                            D e = (U(g) - 0.5) * (len - 400), c = (2 * (i + U(g)) / n - 1) * span, az = U(g) * 2 * M_PI;
                            D surf = h0 - r.slope * e, out = fabs(c) - r.hw;
                            D hg = surf + (out > 0 ? 0.25 * out : -0.1 * std::min(1.0, -out / (0.3 * r.hw)));
                            D3 eye = ea * (ce * cos(az)) + no * (ce * sin(az)) + up * se; // toward the camera
                            D3 rel = eye * -dist;
                            D3 pl = ea * e + no * c + up * (hg - h0);                      // point minus anchor
                            D3 cam = org + pl + rel * -1.0;
                            pf.inv_view_proj_0.data_0[3] = f4(rel, 1);
                            pf.cam_0 = f4(cam, 1);
                            pf.sun_0 = f4(sun, 0);
                            pf.misc_1 = f4(px, U(g) * 2048, 0, 1);
                            pf.rrs_0 = f4(0.00637, 0.01245, 0.00475, 1.333);
                            pf.k_0 = f4(0.592, 0.374, 0.731, 0.02);
                            pf.up_c_0 = f4(up, rn + h0);
                            // earth curvature term of the shader, so that h_px is hg
                            D uo = rel.x * up.x + rel.y * up.y + rel.z * up.z, h2 = dist * dist - uo * uo;
                            pf.cam_h_0 = f4(hg - uo - h2 / (2 * (rn + h0)), 0, 0, 0);
                            rf.cam_minus_anchor_0 = f4(pl + rel * -1.0, 0);
                            rf.east_0 = f4(ea, 4000); rf.north_0 = f4(no, 32);
                            rf.grid_0 = f4(-2000, -2000, 1, 1); rf.misc_0 = f4(31, 0, 0, 0);
                            ComputeVaryingInput v = {};
                            v.endGroupID = {1, 1, 1};
                            far_main(&v, nullptr, &gp);
                            auto& A = acc[t];
                            D cov = res[1].x;
                            // over dry gravel: change of the pixel, so that its sum over the strip is the river's share
                            const D dst[3] = {0.17 / M_PI * (0.7071 + 0.1838), 0.14 / M_PI * (0.6718 + 0.2450), 0.10 / M_PI * (0.6081 + 0.3676)};
                            A[0] += cov; A[1] += res[0].w; A[2] += res[0].x - dst[0] * res[0].w; A[3] += res[0].y - dst[1] * res[0].w; A[4] += res[0].z - dst[2] * res[0].w;
                            A[5] += cov * res[1].y; A[6] += cov * res[1].z; A[7] += cov > 0 ? res[1].w : res[0].w;
                        }
                    });
                for (auto& t : ts) t.join();
                D s[8] = {};
                for (auto& v : acc) for (int k = 0; k < 8; k++) s[k] += v[k] / n;
                D w = s[0];
                printf("%s|%.0f|%.0f|%.4f|%.4f|%.4f|%.5f|%.5f|%.5f|%.4f|%.5f|%.5f|%d\n", r.name, el, dist, major,
                       w * span / r.hw, s[1] / w, 0.0482 + s[2] * span / r.hw, 0.0409 + s[3] * span / r.hw, 0.0311 + s[4] * span / r.hw, s[5] / w, s[6] / w, s[7] * span, r.bed);
                fflush(stdout);
            }
}
