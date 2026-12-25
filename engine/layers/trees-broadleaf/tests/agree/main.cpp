// Draws a patch of forest on the CPU with the shaders' own code (leaves_twin.slang,
// wood_twin.slang) and the pass's own selection (pass.rs), and prints mean colours (tests/agree.rs).
#include SLANG_PRELUDE
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <cmath>
#include <vector>
#include <string>
#include <algorithm>
using namespace std;
#define K(n) extern "C" void n##_Thread(ComputeThreadVaryingInput*, void*, void*);
K(leaves_v) K(leaves_f) K(wood_v) K(wood_f)
struct V3 { float x, y, z; };
static V3 operator+(V3 a, V3 b) { return {a.x + b.x, a.y + b.y, a.z + b.z}; }
static V3 operator-(V3 a, V3 b) { return {a.x - b.x, a.y - b.y, a.z - b.z}; }
static V3 operator*(V3 a, float s) { return {a.x * s, a.y * s, a.z * s}; }
static float dot(V3 a, V3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static V3 cross(V3 a, V3 b) { return {a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x}; }
static V3 unit(V3 a) { return a * (1 / sqrtf(dot(a, a))); }
static float sat(float x) { return x < 0 ? 0 : x > 1 ? 1 : x; }
static float smooth(float a, float b, float x) { float t = sat((x - a) / (b - a)); return t * t * (3 - 2 * t); }
struct F4 { float v[4]; };
struct Frame { float vp[16]; F4 e, n, u, sun, sun_w, sky_w, misc, snow, wind[28], leaf; };
struct Buf { void* p; size_t n; };
struct Globals { Frame* fr; Buf b[7]; };
struct Job { float pos[4]; float rot[2]; uint32_t seed, arch; };
struct LCorner { F4 wp, n, light, tint, fr, ft, bc; uint32_t id[4]; };
struct LFrag { LCorner c; F4 dx, dy; };
struct WCorner { F4 wp, n, lp, uv, rot; };
struct WFrag { WCorner c; F4 dx, dy; uint32_t id[4]; };
struct WVert { F4 pos, nrm, uvm; };
struct LArch { float box[4], c[4], r[4]; uint32_t range[4]; };
struct WArch { float c[4], r[4]; };
struct Spec { float h0, h1, width, blade, spread, refl[3], trans[3], bark[3], furrow; float gpu[16]; float wood[12]; };
struct Range { uint32_t first, count, base; };

static vector<LArch> larch; static vector<WArch> warch; static vector<Spec> specs; static vector<uint32_t> leaves;
static vector<WVert> verts; static vector<uint32_t> idx; static vector<Range> bark; static vector<float> bound;
static vector<F4> lspec, wspec;
template <class T> static void rd(FILE* f, vector<T>& v) { uint32_t n; if (fread(&n, 4, 1, f) != 1) abort(); v.resize(n); if (n && fread(v.data(), sizeof(T), n, f) != n) abort(); }

static uint32_t rng_s = 1;
static uint32_t rnd() { rng_s = rng_s * 1664525u + 1013904223u; uint32_t x = rng_s; x ^= x >> 16; x *= 0x7feb352du; x ^= x >> 15; x *= 0x846ca68bu; return x ^ x >> 16; }
static float rf() { return (rnd() >> 8) / 16777216.f; }
static uint32_t dh(uint32_t x, uint32_t y) { uint32_t h = x * 73856093u ^ y * 19349663u ^ 0xdeadu; h ^= h >> 16; h *= 0x7feb352du; h ^= h >> 15; h *= 0x846ca68bu; return h ^ h >> 16; }
static bool dead_stem(uint32_t s, float scale) { return scale > .5f && dh(s, 2) % 607 < (dh(s & 0xffff, 1) & 0xff); }

int main(int argc, char** argv)
{
    // args: dump, then key=value
    FILE* f = fopen(argv[1], "rb");
    rd(f, larch); rd(f, warch); rd(f, specs); rd(f, leaves); rd(f, verts); rd(f, idx); rd(f, bark); rd(f, bound);
    fclose(f);
    auto arg = [&](const char* k, float d) { size_t n = strlen(k); for (int i = 2; i < argc; i++) if (!strncmp(argv[i], k, n) && argv[i][n] == '=') return (float)atof(argv[i] + n + 1); return d; };
    int species = (int)arg("species", 6);       // -1: the riparian mix
    float dist = arg("dist", 100), el = arg("el", 40) * M_PI / 180, az = arg("az", 0) * M_PI / 180; // az 0: sun behind the eye
    float sel = arg("sun", 45) * M_PI / 180, angle = arg("angle", .00097f), cover = arg("cover", .78f), doy = arg("doy", 175);
    float half = arg("half", 20), cloud = arg("cloud", 0), thin = arg("thin", 230), wide_on = arg("wide", 1), size = arg("size", 90), only = arg("tree", 0);
    float floorc[3] = {arg("fr", .07f), arg("fg", .075f), arg("fb", .035f)};
    rng_s = (uint32_t)arg("seed", 1);
    // Clear sky at 2,500 m, shade units (red, green, blue): sun on a face turned to it, and sky.
    float s1 = sinf(sel), air = 1 / max(s1, .05f);
    float S[3] = {1.02f * expf(-.09f * air), 1.03f * expf(-.13f * air), 1.05f * expf(-.24f * air)};
    float Ks[3] = {.052f, .078f, .135f}; for (float& k : Ks) k *= powf(s1, .35f);
    Frame fr; memset(&fr, 0, sizeof fr);
    fr.vp[0] = fr.vp[5] = fr.vp[10] = fr.vp[15] = 1;
    fr.e = {1, 0, 0, 0}; fr.n = {0, 1, 0, 0}; fr.u = {0, 0, 1, 0};
    V3 sun = {0, -cosf(sel), sinf(sel)};
    fr.sun = {sun.x, sun.y, sun.z, angle}; fr.sun_w = {S[0], S[1], S[2], 0}; fr.sky_w = {Ks[0], Ks[1], Ks[2], 0};
    fr.leaf = {1.f, 0, 1.f, doy};
    // az 0: the eye stands on the sun's side
    V3 v = {sinf(az) * cosf(el), -cosf(az) * cosf(el), sinf(el)};
    V3 mid = {0, 0, 0}, cam = mid + v * dist;
    V3 right = unit(cross({0, 0, 1}, fabsf(v.z) > .999f ? V3{0, 1, 0} : v)); if (fabsf(v.z) > .999f) right = {1, 0, 0};
    V3 up = cross(v, right);
    int N = max(8, (int)(2 * half / (dist * angle)));
    vector<float> z(N * N, 0); struct Hit { int kind = 0, inst = 0; uint32_t tri = 0; float a = 0, b = 0; }; vector<Hit> hit(N * N);
    // The forest
    vector<Job> jobs; vector<float> keepw;
    float mix_a = 0; int riv[4] = {0, 1, 2, 3}; float rw[4] = {.35f, .2f, .25f, .2f};
    auto area = [&](int s) { const Spec& p = specs[s]; float k = .5f * p.width; return (float)M_PI * k * k * (p.h0 * p.h0 + p.h0 * p.h1 + p.h1 * p.h1) / 3; };
    if (species >= 0) mix_a = area(species); else for (int i = 0; i < 4; i++) mix_a += rw[i] * area(riv[i]);
    float lam = -logf(1 - cover) / mix_a;
    int count = only > 0 ? 1 : (int)(lam * 4 * size * size);
    float grove_h = arg("h", 12.5f); uint32_t traits = (uint32_t)arg("traits", 0x4080);
    int placed = 0;
    for (int i = 0; i < count; i++)
    {
        float x = (2 * rf() - 1) * size, y = (2 * rf() - 1) * size;
        int s = species; if (s < 0) { float r = rf(); int k = 0; while (k < 3 && r >= rw[k]) r -= rw[k++]; s = riv[k]; }
        float h; uint32_t seed = rnd(); float u = rf();
        if (s == 6) { h = rnd() >> 27 < 1 ? grove_h * (.45f + .3f * u) : grove_h * (.86f + .22f * u); seed = (seed & ~0xffffu) | traits; }
        else { h = specs[s].h0 + (specs[s].h1 - specs[s].h0) * u; if (rnd() >> 30 == 0) h *= .62f; }
        if (only > 0) { x = y = 0; }
        Job j; j.arch = s * 5 + rnd() % 5; float ref = larch[j.arch].c[3];
        j.seed = seed; float a = rf() * 2 * M_PI; j.rot[0] = cosf(a); j.rot[1] = sinf(a);
        V3 p = V3{x, y, 0} - cam; float d = sqrtf(dot(p, p));
        if (s == 6 && thin > 0) {
            float keep = min(1.f, thin / d), uu = (seed >> 16) / 65536.f; if (uu >= keep) continue;
            float near = thin / max(d, 1.f), w = wide_on > 0 ? powf(keep, -.5f) * min(1.f, max(.05f, 6 * (1 - uu / near))) : 1;
            j.rot[0] *= w; j.rot[1] *= w; }
        j.pos[0] = p.x; j.pos[1] = p.y; j.pos[2] = p.z; j.pos[3] = h / ref;
        jobs.push_back(j); placed++;
    }
    Globals lg = {&fr, {{larch.data(), larch.size()}, {lspec.data(), 0}, {leaves.data(), leaves.size() / 4}, {jobs.data(), jobs.size()}, {0, 0}, {0, 0}, {0, 0}}};
    vector<float> ls, ws; for (auto& s : specs) { ls.insert(ls.end(), s.gpu, s.gpu + 16); ws.insert(ws.end(), s.wood, s.wood + 12); }
    lg.b[1] = {ls.data(), specs.size()};
    Globals wg = {&fr, {{warch.data(), warch.size()}, {ws.data(), specs.size()}, {verts.data(), verts.size()}, {jobs.data(), jobs.size()}, {0, 0}, {0, 0}, {0, 0}}};
    auto levels = [&](const LArch& a, float scale, float want) { float n = a.range[1], full = n * powf(min(scale, 1.f), 2), k = min(max(1.02f * want, 25.f), full + 1); int l = max(0, min(13, (int)floorf(log2f(n / k)))); return min((uint32_t)a.range[1], (a.range[1] >> l) + 1); };
    auto leaf_quads = [&](Job& j, int ji, float want, bool caster, auto&& emit) {
        const LArch& a = larch[j.arch]; uint32_t m = levels(a, j.pos[3], want);
        LCorner c[4]; lg.b[4] = {c, 4}; Frame g = fr; if (caster) { g.leaf.v[1] = .42f; lg.fr = &g; }
        for (uint32_t q = 0; q < m; q++) {
            for (uint32_t k = 0; k < 4; k++) { ComputeThreadVaryingInput in = {}; in.groupID = {4 * (a.range[0] + q) + k, (uint32_t)ji, k}; leaves_v_Thread(&in, 0, &lg); if (k == 0 && c[0].wp.v[3] == 0) goto next; }
            emit(q, c);
            next:;
        }
        lg.fr = &fr; };
    // The tree sun map: 25 cm texels, casters as pass.rs draws them, wood of the coarsest level.
    V3 sr = {1, 0, 0}, su = cross(sun, sr); const float T = .25f; int M = (int)(2 * (size + 25) / T);
    vector<float> sm(M * M, -1e9f);
    auto splat = [&](V3 a, V3 b, V3 c) {
        a = a + cam; b = b + cam; c = c + cam;
        float X[3] = {dot(a, sr), dot(b, sr), dot(c, sr)}, Y[3] = {dot(a, su), dot(b, su), dot(c, su)}, Z[3] = {dot(a, sun), dot(b, sun), dot(c, sun)};
        for (int i = 0; i < 3; i++) { X[i] = X[i] / T + M / 2; Y[i] = Y[i] / T + M / 2; }
        float ar = (X[1] - X[0]) * (Y[2] - Y[0]) - (X[2] - X[0]) * (Y[1] - Y[0]); if (fabsf(ar) < 1e-9f) return;
        int x0 = max(0, (int)ceilf(min({X[0], X[1], X[2]}) - .5f)), x1 = min(M - 1, (int)floorf(max({X[0], X[1], X[2]}) - .5f)), y0 = max(0, (int)ceilf(min({Y[0], Y[1], Y[2]}) - .5f)), y1 = min(M - 1, (int)floorf(max({Y[0], Y[1], Y[2]}) - .5f));
        for (int y = y0; y <= y1; y++) for (int x = x0; x <= x1; x++) { float px = x + .5f, py = y + .5f;
            float w1 = ((px - X[0]) * (Y[2] - Y[0]) - (X[2] - X[0]) * (py - Y[0])) / ar, w2 = ((X[1] - X[0]) * (py - Y[0]) - (px - X[0]) * (Y[1] - Y[0])) / ar;
            if (w1 < 0 || w2 < 0 || w1 + w2 > 1) continue; float zz = Z[0] + w1 * (Z[1] - Z[0]) + w2 * (Z[2] - Z[0]); float& s = sm[y * M + x]; if (zz > s) s = zz; } };
    bool isdead; vector<WCorner> wc;
    auto wood = [&](Job& j, int ji, int lod, auto&& emit) {
        Range r = bark[j.arch * 3 + lod]; uint32_t lo = ~0u, hi = 0; for (uint32_t i = 0; i < r.count; i++) { lo = min(lo, idx[r.first + i]); hi = max(hi, idx[r.first + i]); }
        if (!r.count) return; wc.resize(hi - lo + 1); wg.b[4] = {wc.data(), wc.size()};
        for (uint32_t i = lo; i <= hi; i++) { ComputeThreadVaryingInput in = {}; in.groupID = {r.base + i, (uint32_t)ji, i - lo}; wood_v_Thread(&in, 0, &wg); }
        for (uint32_t i = 0; i < r.count; i += 3) emit(i / 3, wc[idx[r.first + i] - lo], wc[idx[r.first + i + 1] - lo], wc[idx[r.first + i + 2] - lo], r); };
    auto p3 = [](const F4& a) { return V3{a.v[0], a.v[1], a.v[2]}; };
    bool shadows = arg("map", dist < 250 ? 1 : 0) > 0; // tree map ends at 256 m
    for (int i = 0; i < (int)jobs.size(); i++) { Job& j = jobs[i]; int s = j.arch / 5; isdead = s == 6 && dead_stem(j.seed, j.pos[3]);
        const LArch& a = larch[j.arch]; float full = a.range[1] * powf(min(j.pos[3], 1.f), 2);
        if (!isdead) leaf_quads(j, i, full * powf(specs[s].blade / .42f, 2), true, [&](uint32_t, LCorner* c) { splat(p3(c[0].wp), p3(c[1].wp), p3(c[2].wp)); splat(p3(c[0].wp), p3(c[2].wp), p3(c[3].wp)); });
        wood(j, i, 2, [&](uint32_t, WCorner& a, WCorner& b, WCorner& c, Range&) { splat(p3(a.wp), p3(b.wp), p3(c.wp)); }); }
    auto lit = [&](V3 w, bool contact) { w = w + cam; float x = dot(w, sr) / T + M / 2 - .5f, y = dot(w, su) / T + M / 2 - .5f, zz = dot(w, sun); int ix = floorf(x), iy = floorf(y); float fx = x - ix, fy = y - iy, sh = 0;
        for (int b = 0; b < 2; b++) for (int a = 0; a < 2; a++) { int X = min(max(ix + a, 0), M - 1), Y = min(max(iy + b, 0), M - 1); float d = sm[Y * M + X] - zz; sh += (a ? fx : 1 - fx) * (b ? fy : 1 - fy) * (contact ? smooth(.025f, .13f, d) : smooth(.00035f * 1024, .0009f * 1024, d)); }
        return 1 - sh; };
    // The picture
    auto proj = [&](V3 w, float& x, float& y, float& iz) { float d = -dot(w, v); iz = 1 / d; x = dot(w, right) * iz / angle + .5f * N; y = dot(w, up) * iz / angle + .5f * N; return d > .5f; };
    auto tri = [&](V3 a, V3 b, V3 c, int kind, int inst, uint32_t id) { float X[3], Y[3], Z[3]; if (!proj(a, X[0], Y[0], Z[0]) || !proj(b, X[1], Y[1], Z[1]) || !proj(c, X[2], Y[2], Z[2])) return;
        int x0 = max(0, (int)ceilf(min({X[0], X[1], X[2]}) - .5f)), x1 = min(N - 1, (int)floorf(max({X[0], X[1], X[2]}) - .5f)), y0 = max(0, (int)ceilf(min({Y[0], Y[1], Y[2]}) - .5f)), y1 = min(N - 1, (int)floorf(max({Y[0], Y[1], Y[2]}) - .5f)); if (x0 > x1 || y0 > y1) return;
        float ar = (X[1] - X[0]) * (Y[2] - Y[0]) - (X[2] - X[0]) * (Y[1] - Y[0]); if (fabsf(ar) < 1e-9f || (kind == 2 && ar < 0 && arg("cull", 1) > 0)) return;
        for (int y = y0; y <= y1; y++) for (int x = x0; x <= x1; x++) { float px = x + .5f, py = y + .5f;
            float w1 = ((px - X[0]) * (Y[2] - Y[0]) - (X[2] - X[0]) * (py - Y[0])) / ar, w2 = ((X[1] - X[0]) * (py - Y[0]) - (px - X[0]) * (Y[1] - Y[0])) / ar; if (w1 < 0 || w2 < 0 || w1 + w2 > 1) continue;
            float zz = Z[0] + w1 * (Z[1] - Z[0]) + w2 * (Z[2] - Z[0]); if (zz > z[y * N + x]) { z[y * N + x] = zz; Hit h; h.kind = kind; h.inst = inst; h.tri = id; h.a = w1 * Z[1] / zz; h.b = w2 * Z[2] / zz; hit[y * N + x] = h; } } };
    for (int i = 0; i < (int)jobs.size(); i++) { Job& j = jobs[i]; int s = j.arch / 5; const LArch& a = larch[j.arch]; float h = a.c[3] * j.pos[3];
        V3 c = V3{j.pos[0], j.pos[1], j.pos[2] + .5f * h}; float x, y, iz; if (!proj(c, x, y, iz)) continue; float r = bound[j.arch] * j.pos[3] * max(1.f, hypotf(j.rot[0], j.rot[1])) * iz / angle;
        if (x < -r || y < -r || x > N + r || y > N + r) continue;
        float d = sqrtf(dot(c, c)), px = h / d / angle; if (px < 1) continue;
        float share = s == 6 ? min(1.f, 5 * a.r[0] * a.r[2] / (a.c[3] * a.c[3])) : 1; isdead = s == 6 && dead_stem(j.seed, j.pos[3]);
        if (!isdead) leaf_quads(j, i, share * px * px, false, [&](uint32_t q, LCorner* c) { tri(p3(c[0].wp), p3(c[1].wp), p3(c[2].wp), 1, i, 2 * q); tri(p3(c[0].wp), p3(c[2].wp), p3(c[3].wp), 1, i, 2 * q + 1); });
        int lod = px > 350 ? 0 : px > 70 ? 1 : 2; if (arg("bark", 1) > 0)
        wood(j, i, lod, [&](uint32_t t, WCorner& a, WCorner& b, WCorner& c, Range&) { tri(p3(a.wp), p3(b.wp), p3(c.wp), 2, i, t * 4 + lod); }); }
    // Shade each pixel once, as the resolve does (app.slang, trees and the ground beside them).
    double sum[4][3] = {}, cnt[4] = {}, sq = 0, topz = 0; V3 fd = v * -1;
    double nzs = 0, inlit = 0;
    for (int y = 0; y < N; y++) for (int x = 0; x < N; x++) {
        Hit& h = hit[y * N + x]; V3 ray = fd + right * ((x + .5f - .5f * N) * angle) + up * ((y + .5f - .5f * N) * angle), rx = right * angle, ry = up * angle;
        float o[4]; V3 P; int kind = h.kind; float vs;
        auto plane = [&](V3 A, V3 n, F4& dx, F4& dy) { float k = dot(A, n); P = ray * (k / dot(ray, n)); V3 a = (ray + rx) * (k / dot(ray + rx, n)) - P, b = (ray + ry) * (k / dot(ray + ry, n)) - P; dx = {a.x, a.y, a.z, 0}; dy = {b.x, b.y, b.z, 0}; };
        if (kind == 1) {
            Job& j = jobs[h.inst]; const LArch& a = larch[j.arch]; LCorner c[4]; lg.b[4] = {c, 4};
            for (uint32_t k = 0; k < 4; k++) { ComputeThreadVaryingInput in = {}; in.groupID = {4 * (a.range[0] + h.tri / 2) + k, (uint32_t)h.inst, k}; leaves_v_Thread(&in, 0, &lg); }
            LCorner &A = c[0], &B = h.tri & 1 ? c[2] : c[1], &C = h.tri & 1 ? c[3] : c[2]; LFrag q; q.c = A;
            for (int i = 0; i < 3; i++) { q.c.n.v[i] = A.n.v[i] * (1 - h.a - h.b) + B.n.v[i] * h.a + C.n.v[i] * h.b; q.c.bc.v[i] = i < 2 ? A.bc.v[i] * (1 - h.a - h.b) + B.bc.v[i] * h.a + C.bc.v[i] * h.b : A.bc.v[i]; }
            V3 n = cross(p3(B.wp) - p3(A.wp), p3(C.wp) - p3(A.wp)); plane(p3(A.wp), n, q.dx, q.dy); q.c.wp = {P.x, P.y, P.z, 1};
            lg.b[5] = {&q, 1}; lg.b[6] = {o, 1}; ComputeThreadVaryingInput in = {}; leaves_f_Thread(&in, 0, &lg);
            nzs += fabsf(q.c.n.v[2]); inlit += A.light.v[0];
        } else if (kind == 2) {
            Job& j = jobs[h.inst]; Range r = bark[j.arch * 3 + h.tri % 4]; uint32_t t = r.first + h.tri / 4 * 3; WCorner c[3]; wg.b[4] = {c, 3};
            for (uint32_t k = 0; k < 3; k++) { ComputeThreadVaryingInput in = {}; in.groupID = {r.base + idx[t + k], (uint32_t)h.inst, k}; wood_v_Thread(&in, 0, &wg); }
            WFrag q; q.c = c[0]; auto mixf = [&](F4 WCorner::*m) { for (int i = 0; i < 4; i++) (q.c.*m).v[i] = (c[0].*m).v[i] * (1 - h.a - h.b) + (c[1].*m).v[i] * h.a + (c[2].*m).v[i] * h.b; };
            mixf(&WCorner::n); mixf(&WCorner::lp); mixf(&WCorner::uv);
            V3 n = cross(p3(c[1].wp) - p3(c[0].wp), p3(c[2].wp) - p3(c[0].wp)); plane(p3(c[0].wp), n, q.dx, q.dy); q.c.wp = {P.x, P.y, P.z, 1};
            float fp = sqrtf(max(dot(p3(q.dx), p3(q.dx)), dot(p3(q.dy), p3(q.dy)))), rad = max(verts[r.base + idx[t]].uvm.v[2] ? *(uint32_t*)&verts[r.base + idx[t]].uvm.v[2] * .001f : .01f, .002f);
            q.c.uv.v[2] = fp / (6.283f * rad); q.c.uv.v[3] = fp; q.id[0] = h.inst; q.id[1] = *(uint32_t*)&verts[r.base + idx[t]].uvm.v[2];
            wg.b[5] = {&q, 1}; wg.b[6] = {o, 1}; ComputeThreadVaryingInput in = {}; wood_f_Thread(&in, 0, &wg);
        } else { P = ray * (-cam.z / ray.z); float g = lit(P, true) * (1 - cloud); for (int i = 0; i < 3; i++) o[i] = floorc[i] * (S[i] * sun.z * g + Ks[i]); o[3] = 0; }
        if (kind) { vs = (shadows ? lit(P, false) : 1) * (1 - cloud);
            if (o[3] >= 4) { float q = floorf((o[3] - 4) * 256 + .5f), a = floorf(q / 32), b = q - 32 * a; a /= 31; b /= 31; float g = a + b, lost = (a * (1 - vs) + b * cloud) / max(g, 1e-3f);
                float rr = g / max(1 - g, 1e-3f) * (.2126f * Ks[0] + .7152f * Ks[1] + .0722f * Ks[2]) / (.2126f * S[0] + .7152f * S[1] + .0722f * S[2]);
                for (int i = 0; i < 3; i++) o[i] *= 1 - lost * (S[i] * rr / (S[i] * rr + Ks[i])); }
            else for (int i = 0; i < 3; i++) { float bo = .125f * S[i] * sun.z, am = 1 - cloud * bo / (bo + .725f * Ks[i]); o[i] *= am + (vs - am) * (o[3] - 1); }
            topz += (P + cam).z; }
        for (int i = 0; i < 3; i++) sum[kind][i] += o[i]; cnt[kind]++; }
    double all = cnt[0] + cnt[1] + cnt[2];
    float flat[3]; for (int i = 0; i < 3; i++) flat[i] = S[i] * sun.z * (1 - cloud) + Ks[i];
    printf("N %d trees %d\n", N, placed);
    const char* nm[3] = {"ground", "leaves", "wood"};
    // Everything over the light on level ground: the albedo a flat map would need.
    for (int k = 0; k < 3; k++) printf("%s share %.4f albedo %.4f %.4f %.4f\n", nm[k], cnt[k] / all, sum[k][0] / max(cnt[k], 1.) / flat[0], sum[k][1] / max(cnt[k], 1.) / flat[1], sum[k][2] / max(cnt[k], 1.) / flat[2]);
    double t[3]; for (int i = 0; i < 3; i++) t[i] = (sum[0][i] + sum[1][i] + sum[2][i]) / all / flat[i];
    double c[3]; for (int i = 0; i < 3; i++) c[i] = (sum[1][i] + sum[2][i]) / max(cnt[1] + cnt[2], 1.) / flat[i];
    printf("trees albedo %.4f %.4f %.4f\nall albedo %.4f %.4f %.4f\nheight %.2f |nz| %.3f sunlit %.3f\n", c[0], c[1], c[2], t[0], t[1], t[2], topz / max(cnt[1] + cnt[2], 1.), nzs / max(cnt[1], 1.), inlit / max(cnt[1], 1.));
}
