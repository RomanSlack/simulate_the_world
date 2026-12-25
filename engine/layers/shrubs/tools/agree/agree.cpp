// Forms of the same oak brush side by side on the CPU, from the text of the shaders themselves:
// slangc writes shrubs.slang and near.slang as C++ (run.sh), this file supplies a sloped plane, a
// light and a cell of cover, and rasterises the leaves. Prints CSV.
#include "slang-cpp-prelude.h"
#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>
#include <vector>
#undef SLANG_PRELUDE_EXPORT
#define SLANG_PRELUDE_EXPORT
namespace S {
#include "surface.cpp"
}
namespace N {
#include "near.cpp"
}
static float knob(const char* n, double d) { return float(getenv(n) ? atof(getenv(n)) : d); } // run.sh TUNE
using std::vector;
struct V { double x, y, z; };
static V operator+(V a, V b) { return {a.x + b.x, a.y + b.y, a.z + b.z}; }
static V operator-(V a, V b) { return {a.x - b.x, a.y - b.y, a.z - b.z}; }
static V operator*(V a, double k) { return {a.x * k, a.y * k, a.z * k}; }
static double dot(V a, V b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static V cross(V a, V b) { return {a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x}; }
static V unit(V a) { return a * (1 / sqrt(dot(a, a))); }
static double sm(double a, double b, double x) { double t = std::min(std::max((x - a) / (b - a), 0.), 1.); return t * t * (3 - 2 * t); }
static const double DEG = M_PI / 180;

static const int W = 1920, H = 1080;
struct Scene {
    V cam, up, n, g, fwd, right, upv, sun; // cam ECEF, g plane point relative to the camera
    double px;                              // radians per pixel
    float sunw[3], sky[3], alb[3], lit[3];
    V ray(double sx, double sy) const { return fwd + right * ((sx - W * .5) * px) + upv * ((H * .5 - sy) * px); }
};
static Scene C;
static const double NEARZ = 0.1;
struct TexBase : IRWTexture {
    TextureDimensions GetDimensions(int) override { TextureDimensions d; memset(&d, 0, sizeof d); d.width = W; d.height = H; d.depth = 1; d.numberOfLevels = 1; d.arrayElementCount = 1; return d; }
    void Sample(SamplerState, const float*, void*, size_t) override {}
    void SampleLevel(SamplerState, const float*, float, void*, size_t) override {}
    void* refAt(const uint32_t*) override { return nullptr; }
};
struct Depth : TexBase { void Load(const int32_t* v, void* o, size_t) override {
    double t = dot(C.g, C.n) / dot(C.ray(v[0] + .5, v[1] + .5), C.n); // ray has unit forward part
    *(float*)o = t > 0 ? float(NEARZ / t) : 0.f; } };
struct Const : TexBase { float c[4]; Const(float a, float b, float d, float e) : c{a, b, d, e} {} void Load(const int32_t*, void* o, size_t s) override { memcpy(o, c, s); } };
struct Out : TexBase { float c[4]; void Load(const int32_t*, void* o, size_t s) override { memcpy(o, c, s); } void* refAt(const uint32_t*) override { return c; } };

struct Cover { float r, g, b, h23; };
static S::ShrubFrame_natural_0 F;
static S::GlobalParams_0 GP;
static float site_occ, site_cin, site_hbar, site_rc; static float site_cum[3];
static float radius_cells(float c) { float t = -logf(1 - std::min(c, .995f)); float m = (-1 + sqrtf(1 + 1.6f * t)) / .8f; return sqrtf(m / M_PI); }

template <class A> static void set4(A& a, double x, double y, double z, double w) { a.x = x; a.y = y; a.z = z; a.w = w; }
static void frame(double dist, double psi, double slope, double sun_el, double sun_az, int seed, Cover cv, double px) {
    // ground point: a foothill at 1700 m; the slope faces west, the camera looks east at it
    double lat = 40.67 * DEG, lon = -111.79 * DEG + seed * 3e-5, h = 1700;
    double sl = sin(lat), nn = 6378137.0 / sqrt(1 - 0.00669437999014 * sl * sl);
    V up = {cos(lat) * cos(lon), cos(lat) * sin(lon), sl}, G = {(nn + h) * up.x, (nn + h) * up.y, (nn * (1 - 0.00669437999014) + h) * sl};
    V e = unit(cross({0, 0, 1}, up)), no = cross(up, e);
    C.up = up; C.n = unit(up * cos(slope) - e * sin(slope));
    C.fwd = unit(e * cos(psi) - up * sin(psi)); C.right = unit(cross(C.fwd, up)); C.upv = cross(C.right, C.fwd);
    C.px = px; C.cam = G - C.fwd * dist; C.g = C.fwd * dist;
    // azimuth 0: the sun behind the camera (west); 180: in front of it
    C.sun = unit((e * -cos(sun_az) + no * sin(sun_az)) * cos(sun_el) + up * sin(sun_el));
    double t = std::max(sin(sun_el), .02), am = 1 / t; // clear sky: beam and sky, relative
    double tint[3] = {1, .96, .90}, tau[3] = {.13, .19, .30}, ks[3] = {.055, .085, .15};
    for (int c = 0; c < 3; c++) { C.sunw[c] = tint[c] * 1.35 * exp(-tau[c] * am); C.sky[c] = tint[c] * ks[c] * (1 + .35 * sin(sun_el)); C.lit[c] = C.sunw[c] * sin(sun_el) + C.sky[c]; }
    memset(&F, 0, sizeof F);
    double fx = 1 / (W * .5 * px), fy = 1 / (H * .5 * px);
    auto& M = F.inv_view_proj_0.data_0;
    set4(M[0], C.right.x / fx, C.right.y / fx, C.right.z / fx, 0); set4(M[1], C.upv.x / fy, C.upv.y / fy, C.upv.z / fy, 0);
    set4(M[2], 0, 0, 0, 1 / NEARZ); set4(M[3], C.fwd.x, C.fwd.y, C.fwd.z, 0);
    set4(F.camera_0, C.cam.x, C.cam.y, C.cam.z, px);
    V u = C.cam * 256; V fl = {floor(u.x), floor(u.y), floor(u.z)};
    set4(F.cam_units_0, fl.x, fl.y, fl.z, 0); set4(F.cam_frac_0, u.x - fl.x, u.y - fl.y, u.z - fl.z, 6);
    set4(F.sun_0, C.sun.x, C.sun.y, C.sun.z, 0); set4(F.sun_w_0, C.sunw[0], C.sunw[1], C.sunw[2], 2); set4(F.sky_w_0, C.sky[0], C.sky[1], C.sky[2], (4 * knob("T6", .75) + knob("T5", .1)) / 8);
    F.grid2_0.y = 0; F.grid2_0.z = 1; F.grid2_0.w = 0;
    set4(F.crown_0, 2, 9, .8, 1.6); set4(F.crown_seed_0, 0x1f3a77u, 0x9bc21du, 0x55e1b3u, 0);
    set4(F.clump_0, .35, 1 / .3046, .92, radius_cells(.92f)); set4(F.topo_0, 1.2, 2, 12, 0);
    set4(F.limits_0, .4, 1.8, CURED, 0);
    for (int i = 0; i < 6; i++) { Vector<uint32_t, 4> o; o.x = 0x3c6ef372u * (i + 1); o.y = 0xa54ff53au ^ (i * 0x9e3779b9u); o.z = 0x510e527fu + i * 7919u; o.w = 9 + i; F.oct_0[i] = o;
        o.x = 0x1b873593u * (i + 3); o.y = 0xcc9e2d51u ^ (i * 77u); o.z = 0x85ebca6bu + i; float one = 1; memcpy(&o.w, &one, 4); F.off_0[i] = o; }
    { float v[3] = {knob("T1", .7), knob("T2", 10), knob("T7", .2)}; for (int k = 0; k < 3; k++) memcpy(k == 0 ? (void*)&F.off_0[7].x : k == 1 ? (void*)&F.off_0[7].y : (void*)&F.off_0[7].z, v + k, 4); }
    // site (lib.rs Site::of), a thicket community in the zone with lidar
    float s = 1 - powf(1 - std::min(cv.r + cv.g + cv.b, .98f), 1.8f);
    site_occ = std::min(std::max(s / .92f, s), 1.f); site_cin = std::min(s / site_occ, .995f);
    float q[4] = {std::max(cv.r - cv.h23, 0.f), cv.h23, cv.g, cv.b}, tq = q[0] + q[1] + q[2] + q[3], hc[4] = {1.3f, 2.5f, 4.5f, 9.f};
    site_hbar = 0; for (int i = 0; i < 4; i++) { q[i] /= tq; site_hbar += q[i] * hc[i]; }
    site_cum[0] = q[0]; site_cum[1] = q[0] + q[1]; site_cum[2] = q[0] + q[1] + q[2]; site_rc = radius_cells(site_cin) * 2;
}
static Depth depth; static Const surf(0, 0, 0, 0), zero(0, 0, 0, 0), one(1, 1, 1, 1); static Out outt;
static Vector<float, 4> forms[2]; static uint32_t* grid;
static void bind(Cover cv) {
    // the cover grid: one value in a 3 x 3 block around the ground point's cell
    static vector<uint32_t> t(64 * 64); auto by = [](float x) { return uint32_t(x * 255 + .5); };
    uint32_t v = by(cv.r) | by(cv.g) << 8 | by(cv.b) << 16 | (128u + uint32_t(cv.h23 * 127 + .5)) << 24;
    std::fill(t.begin(), t.end(), v); grid = t.data();
    set4(forms[0], 1, .6, 1, 0); set4(forms[1], .025, .050, .024, 0);
    { Vector<float, 3> up; up.x = C.up.x; up.y = C.up.y; up.z = C.up.z; auto k = S::cube_key_0(up); F.grid_0.x = k.x; F.grid_0.y = (k.y >> 14) - 32; F.grid_0.z = (k.z >> 14) - 32; F.grid_0.w = 64; F.grid2_0.x = 64; }
    memset(&GP, 0, sizeof GP); GP.F_0 = &F; GP.vis_depth_0.texture = &depth; GP.surface_ldr_0.texture = &surf; GP.sun_vis_0.texture = &one;
    GP.forms_0 = {forms, 2}; GP.out_shrubs_0.texture = &outt; GP.sky_vis_0.texture = &one; GP.cover_grid_0 = {grid, 64 * 64};
    GP.grass_surface_0.texture = &zero; GP.geology_rock_0.texture = &zero;
}
struct Px { float c[3]; float a; };
static Px surface(int x, int y) {
    // terrain's shade of the albedo at this pixel (plane: the same everywhere)
    double ndl = std::max(dot(C.n, C.sun), 0.), sn = .6 + .4 * dot(C.n, C.up);
    for (int c = 0; c < 3; c++) surf.c[c] = C.alb[c] * (C.sunw[c] * ndl + C.sky[c] * sn);
    ComputeThreadVaryingInput in; in.groupID = {uint32_t(x / 8), uint32_t(y / 8), 0u}; in.groupThreadID = {uint32_t(x % 8), uint32_t(y % 8), 0u};
    memset(outt.c, 0, 16); S::shrubs_main_Thread(&in, nullptr, &GP);
    return {{outt.c[0], outt.c[1], outt.c[2]}, outt.c[3]};
}
static float dbg(int x, int y, int mode, int ch) { F.grid2_0.y = mode; Px p = surface(x, y); F.grid2_0.y = 0;
    double ndl = std::max(dot(C.n, C.sun), 0.), sn = .6 + .4 * dot(C.n, C.up); return p.c[ch] / (.3 * (C.sunw[ch] * ndl + C.sky[ch] * sn)); }

struct Stat { double c[3] = {0, 0, 0}, cc[3] = {0, 0, 0}, gc[3] = {0, 0, 0}; double n = 0, nc = 0; vector<float> lum; double hsum = 0; vector<float> hs;
    void add(const float* p, bool canopy) { for (int k = 0; k < 3; k++) { double v = p[k] / C.lit[k]; c[k] += v; (canopy ? cc : gc)[k] += v; } n++; nc += canopy; } };
static double Y(const double* c) { return .2126 * c[0] + .7152 * c[1] + .0722 * c[2]; }
static float bright(const float* p) { return .2126f * p[0] / C.lit[0] + .7152f * p[1] / C.lit[1] + .0722f * p[2] / C.lit[2]; }

// The near pass over a window of the image: colour, coverage and height above the plane.
struct Img { int x0, y0, w, h; vector<Px> p; vector<float> z, ht; };
static N::Frame_natural_0 NF; static N::GlobalParams_0 NG;
static size_t near_crowns; static double near_h, near_r;
static void near_img(Img& im, bool fade) {
    im.p.assign(im.w * im.h, {{0, 0, 0}, 0}); im.z.assign(im.w * im.h, 1e30f); im.ht.assign(im.w * im.h, 0);
    vector<Vector<int32_t, 4>> cells; V ca = C.cam;
    double lo[3] = {1e30, 1e30, 1e30}, hi[3] = {-1e30, -1e30, -1e30};
    for (int k = 0; k < 4; k++) { V r = C.ray(im.x0 + (k & 1 ? im.w + 20 : -20), im.y0 + (k & 2 ? im.h + 90 : -20)); double t = dot(C.g, C.n) / dot(r, C.n); if (t < 0 || t > 400) t = 400; V q = ca + r * t; double a[3] = {q.x, q.y, q.z}; for (int i = 0; i < 3; i++) { lo[i] = std::min(lo[i], a[i] - 4); hi[i] = std::max(hi[i], a[i] + 4); } }
    V gp = ca + C.g;
    for (int i = floor(lo[0] / 2); i <= hi[0] / 2; i++) for (int j = floor(lo[1] / 2); j <= hi[1] / 2; j++) for (int k = floor(lo[2] / 2); k <= hi[2] / 2; k++) {
        V q = {i * 2. + 1, j * 2. + 1, k * 2. + 1}; if (fabs(dot(q - gp, C.n)) < 3) { Vector<int32_t, 4> c; c.x = i; c.y = j; c.z = k; c.w = 0; cells.push_back(c); } }
    vector<S::ProbeCrown_0> cr(cells.size()); Vector<float, 4> pl[4];
    set4(pl[0], C.g.x, C.g.y, C.g.z, site_hbar); set4(pl[1], C.n.x, C.n.y, C.n.z, site_rc); set4(pl[2], site_cum[0], site_cum[1], site_cum[2], site_occ); set4(pl[3], site_cin, 0, 0, 0);
    GP.crowns_0 = {cr.data(), cr.size()}; GP.plane_0 = {pl, 4}; GP.cells_0 = {cells.data(), cells.size()};
    for (size_t i = 0; i < cells.size(); i++) { ComputeThreadVaryingInput in; in.groupID = {uint32_t(i), 0u, 0u}; in.groupThreadID = {0u, 0u, 0u}; S::probe_crowns_Thread(&in, nullptr, &GP); }
    memset(&NF, 0, sizeof NF); set4(NF.sun_0, C.sun.x, C.sun.y, C.sun.z, knob("T4", .9)); set4(NF.sun_w_0, C.sunw[0], C.sunw[1], C.sunw[2], knob("T3", .6)); set4(NF.sky_w_0, C.sky[0], C.sky[1], C.sky[2], (4 * knob("T6", .75) + knob("T5", .1)) / 8);
    // column major view projection: clip = (x, y, near, forward)
    double fx = 1 / (W * .5 * C.px), fy = 1 / (H * .5 * C.px); double* dummy = nullptr; (void)dummy;
    double cols[3][3] = {{C.right.x, C.right.y, C.right.z}, {C.upv.x, C.upv.y, C.upv.z}, {C.fwd.x, C.fwd.y, C.fwd.z}};
    for (int k = 0; k < 3; k++) set4(NF.view_proj_0.data_0[k], cols[0][k] * fx, cols[1][k] * fy, 0, cols[2][k]);
    set4(NF.view_proj_0.data_0[3], 0, 0, NEARZ, 0);
    V e = unit(cross({0, 0, 1}, C.up)), no = cross(C.up, e);
    N::VOut_0 vo[7]; Vector<float, 4> fo; near_crowns = 0; near_h = near_r = 0;
    for (auto& c : cr) if (c.on_0 > .5) {
        double d = sqrt(c.base_h_0.x * (double)c.base_h_0.x + c.base_h_0.y * (double)c.base_h_0.y + c.base_h_0.z * (double)c.base_h_0.z);
        if (fade && c.u_0 >= 1 - sm(110, 160, d)) continue;
        near_crowns++; near_h += c.base_h_0.w; near_r += c.tint_r_0.w;
        N::ProbeInst_0 s; memset(&s, 0, sizeof s); float r = c.tint_r_0.w, h = c.base_h_0.w; double ph = h / d / C.px;
        set4(s.pos_h_0, c.base_h_0.x, c.base_h_0.y, c.base_h_0.z, h); set4(s.up_r_0, C.up.x, C.up.y, C.up.z, r); set4(s.tint_0, c.tint_r_0.x, c.tint_r_0.y, c.tint_r_0.z, 0);
        s.seed_0 = c.seed_0; s.full_0 = std::min(std::max(6000 * (r / 1.6f) * (r / 1.6f) * 1.2f, 600.f), 6000.f); s.drawn_0 = std::min(std::max(ph * ph * .2, 60.), (double)s.full_0);
        s.closed_0 = c.closed_0; s.slope_0.x = -dot(C.n, e) / dot(C.n, C.up); s.slope_0.y = -dot(C.n, no) / dot(C.n, C.up);
        int level = std::min(std::max((int)floor(log2(6000 / s.drawn_0)), 0), 7), verts = 6 * ((6000 >> level) + 1);
        NG.F_0 = &NF; NG.insts_0 = {&s, 1}; NG.vout_0 = {vo, 7}; NG.fout_0 = {&fo, 1};
        N::KernelContext_0 kc; kc.globalParams_0 = &NG;
        for (int q = 0; q < verts; q += 6) {
            N::VOut_0 v6[6]; bool dead = false;
            for (int k = 0; k < 6 && !dead; k++) { v6[k] = N::near_vs_0(q + k, s.pos_h_0, s.up_r_0, s.tint_0, s.seed_0, s.full_0, s.drawn_0, s.closed_0, s.slope_0, &kc); dead = v6[k].pos_0.x == 2.f && v6[k].pos_0.y == 2.f; }
            if (dead) continue;
            for (int t = 0; t < 2; t++) {
                N::VOut_0* a = v6 + 3 * t; double X[3], Yy[3], Zz[3];
                for (int k = 0; k < 3; k++) { double w = a[k].pos_0.w; X[k] = (a[k].pos_0.x / w * .5 + .5) * W - im.x0; Yy[k] = (.5 - a[k].pos_0.y / w * .5) * H - im.y0; Zz[k] = w; }
                double ar = (X[1] - X[0]) * (Yy[2] - Yy[0]) - (X[2] - X[0]) * (Yy[1] - Yy[0]); if (fabs(ar) < 1e-9) continue;
                int xa = std::max(0., floor(std::min({X[0], X[1], X[2]}))), xb = std::min(im.w - 1., ceil(std::max({X[0], X[1], X[2]}))), ya = std::max(0., floor(std::min({Yy[0], Yy[1], Yy[2]}))), yb = std::min(im.h - 1., ceil(std::max({Yy[0], Yy[1], Yy[2]})));
                for (int y = ya; y <= yb; y++) for (int x = xa; x <= xb; x++) {
                    double px = x + .5, py = y + .5, b1 = ((px - X[0]) * (Yy[2] - Yy[0]) - (X[2] - X[0]) * (py - Yy[0])) / ar, b2 = ((X[1] - X[0]) * (py - Yy[0]) - (px - X[0]) * (Yy[1] - Yy[0])) / ar, b0 = 1 - b1 - b2;
                    if (b0 < 0 || b1 < 0 || b2 < 0) continue; double z = b0 * Zz[0] + b1 * Zz[1] + b2 * Zz[2]; int id = y * im.w + x; if (z >= im.z[id]) continue;
                    N::VOut_0 i = a[0]; auto mix = [&](float p, float q2, float r2) { return float(b0 * p + b1 * q2 + b2 * r2); };
                    i.n_0.x = mix(a[0].n_0.x, a[1].n_0.x, a[2].n_0.x); i.n_0.y = mix(a[0].n_0.y, a[1].n_0.y, a[2].n_0.y); i.n_0.z = mix(a[0].n_0.z, a[1].n_0.z, a[2].n_0.z);
                    i.wp_0.x = mix(a[0].wp_0.x, a[1].wp_0.x, a[2].wp_0.x); i.wp_0.y = mix(a[0].wp_0.y, a[1].wp_0.y, a[2].wp_0.y); i.wp_0.z = mix(a[0].wp_0.z, a[1].wp_0.z, a[2].wp_0.z);
                    i.uv_0.x = mix(a[0].uv_0.x, a[1].uv_0.x, a[2].uv_0.x); i.uv_0.y = mix(a[0].uv_0.y, a[1].uv_0.y, a[2].uv_0.y);
                    V wp = {i.wp_0.x, i.wp_0.y, i.wp_0.z}; double ht = dot(wp - C.g, C.n); if (ht < 0) continue; // under the terrain
                    N::FsOut_0 f = N::near_fs_0(&i, &kc); if (f.shade_0.w <= 0) continue;
                    im.z[id] = z; im.ht[id] = ht; im.p[id] = {{f.shade_0.x, f.shade_0.y, f.shade_0.z}, 1};
                } } } }
}
static void line(const char* form, const char* scene, double el, const char* side, double dist, Stat& s, vector<float>& box) {
    double c[3], cc[3], gc[3]; for (int k = 0; k < 3; k++) { c[k] = s.c[k] / s.n; cc[k] = s.nc ? s.cc[k] / s.nc : 0; gc[k] = s.n > s.nc ? s.gc[k] / (s.n - s.nc) : 0; }
    double m = 0, v = 0; for (float b : box) m += b; m /= std::max<size_t>(box.size(), 1); for (float b : box) v += (b - m) * (b - m); v = sqrt(v / std::max<size_t>(box.size(), 1)); std::sort(box.begin(), box.end());
    auto q = [&](double p) { return box.empty() ? 0. : box[size_t(p * (box.size() - 1))] / m; };
    std::sort(s.hs.begin(), s.hs.end());
    printf("%s,%s,%g,%s,%.0f,%.4f,%.4f,%.4f,%.4f,%.3f,%.3f,%.3f,%.4f,%.4f,%.4f,%.4f,%.3f,%.3f,%.3f,%.2f\n", form, scene, el, side, dist, c[0], c[1], c[2], Y(c), c[0] / c[1], c[2] / c[1], s.nc / s.n, cc[0], cc[1], cc[2], s.gc[0] > 0 && s.n - s.nc > 1 && form[0] != 'm' ? Y(gc) : 0., v / m, q(.05), q(.95), s.hs.empty() ? 0. : s.hs[size_t(.95 * (s.hs.size() - 1))]);
    fflush(stdout);
}
int main(int argc, char** argv) {
    double psi = argc > 1 ? atof(argv[1]) : 8, slope = argc > 2 ? atof(argv[2]) : 15; std::string what = argc > 3 ? argv[3] : "all"; int seeds = argc > 4 ? atoi(argv[4]) : 2;
    const double PX = 60 * DEG / 1080;
    struct { const char* n; Cover c; float alb[3]; } cells[2] = {{"closed", {.20f, .26f, .10f, .14f}, {.050f, .066f, .040f}}, {"open", {.12f, .10f, 0.f, .05f}, {.085f, .090f, .055f}}};
    if (argc <= 5 || atoi(argv[5]) == 0) printf("form,cell,sun_el,sun,dist,r,g,b,Y,r_g,b_g,cover,can_r,can_g,can_b,gap_Y,sd_1m,p5_1m,p95_1m,h95\n");
    int job = argc > 5 ? atoi(argv[5]) : -1, at = 0; // one of the 12 lights and cells, or all
    for (auto& ce : cells) for (double el : {20., 45., 65.}) for (int back = 0; back < 2; back++) {
        if (job >= 0 && job != at++) continue;
        const char* side = back ? "front" : "behind"; for (int k = 0; k < 3; k++) C.alb[k] = ce.alb[k];
        if (what != "far") for (double D : {120.}) {
            Stat sn, sw; vector<float> bn, bw;
            for (int sd = 0; sd < seeds; sd++) {
                frame(D, psi * DEG, slope * DEG, el * DEG, (back ? 180 : 0) * DEG, sd, ce.c, PX); bind(ce.c);
                int w = 320, h = 240; Img im{W / 2 - w / 2, H / 2 - h / 2, w, h}; near_img(im, false);
                int st = 2; vector<float> bufn(w / st * (h / st)), bufw(w / st * (h / st));
                for (int y = 0; y < h; y += st) for (int x = 0; x < w; x += st) {
                    // near: leaves over the pass's own ground with the near crowns taken out
                    F.grid2_0.w = 1; Px g = surface(im.x0 + x, im.y0 + y); const Px& l = im.p[y * w + x]; bool leaf = l.a > 0;
                    const float* c = leaf ? l.c : g.c; sn.add(c, leaf); if (leaf) sn.hs.push_back(im.ht[y * w + x]); bufn[y / st * (w / st) + x / st] = bright(c);
                    F.grid2_0.w = 0; Px a = surface(im.x0 + x, im.y0 + y); bool cr = dbg(im.x0 + x, im.y0 + y, 5, 0) > .5; sw.add(a.c, cr); if (cr) sw.hs.push_back(dbg(im.x0 + x, im.y0 + y, 7, 0)); bufw[y / st * (w / st) + x / st] = bright(a.c);
                }
                int b = std::max(1, (int)lround(1. / (D * PX) / st)); // 1 m boxes in the image plane
                for (int y = 0; y + b <= h / st; y += b) for (int x = 0; x + b <= w / st; x += b) { float n = 0, m = 0; for (int j = 0; j < b; j++) for (int i = 0; i < b; i++) { n += bufn[(y + j) * (w / st) + x + i]; m += bufw[(y + j) * (w / st) + x + i]; } bn.push_back(n / b / b); bw.push_back(m / b / b); }
            }
            line("near", ce.n, el, side, D, sn, bn); line("walk", ce.n, el, side, D, sw, bw);
        }
        if (what != "near") for (double D : what == "test" ? vector<double>{1290.} : vector<double>{300., 1290., 5000., 15000.}) {
            Stat sw, sf; vector<float> bw, bf;
            for (int sd = 0; sd < seeds; sd++) {
                frame(D, psi * DEG, slope * DEG, el * DEG, (back ? 180 : 0) * DEG, sd, ce.c, PX); bind(ce.c);
                int st = std::max(2, (int)(160 / (D * PX * 64)));
                for (int y = -48; y < 48; y += 2) for (int x = -64; x < 64; x += 2) {
                    int X = W / 2 + x * st / 2, Yp = H / 2 + y * st / 2;
                    if (D < 2000) { F.crown_0.z = 1e-6; F.crown_0.w = 2e-6; Px a = surface(X, Yp); sw.add(a.c, dbg(X, Yp, 5, 0) > .5); bw.push_back(bright(a.c)); }
                    F.crown_0.z = 1e6; F.crown_0.w = 2e6; Px f = surface(X, Yp); float cv = dbg(X, Yp, 6, 0); sf.add(f.c, false); sf.nc += cv; bf.push_back(bright(f.c));
                }
            }
            if (sw.n) line("walk", ce.n, el, side, D, sw, bw); line("mean", ce.n, el, side, D, sf, bf);
        }
    }
}
