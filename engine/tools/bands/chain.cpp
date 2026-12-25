// A floor at growing footprints, from the shipped shader compiled for the CPU.
//   chain THATCH KIND N
// Each row asks the shader for N places at one footprint, and compares with the truth: the mean of
// 144 fine samples (0.9 mm) spread over the same footprints. `ratio` is light out over truth, `sd`
// the contrast left between footprints, `r` how well the two agree place by place.
#include "floor.cpp"
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <thread>
#include <vector>
using F4 = Vector<float, 4>;
static void run(std::vector<F4>& in, std::vector<F4>& out)
{
    out.resize(in.size());
    uint32_t n = in.size() / 2;
    std::vector<std::thread> th;
    for (uint32_t t = 0; t < 4; t++) th.emplace_back([&, t] {
        GlobalParams_0 g{}; // slang's own parameter block
        g.pin_0.data = in.data(); g.pin_0.count = in.size();
        g.pout_0.data = out.data(); g.pout_0.count = out.size();
        ComputeVaryingInput vi{};
        vi.startGroupID = {uint32_t(uint64_t(n) * t / 4), 0, 0}; vi.endGroupID = {uint32_t(uint64_t(n) * (t + 1) / 4), 1, 1};
        main_0(&vi, nullptr, &g);
    });
    for (auto& t : th) t.join();
}
struct Lit { double r, g, b, open, slope2, sun; };
static Lit lit(const F4& o, const F4& q) // sun at 45 degrees, over the light on level ground
{
    double l = 1 / std::sqrt(1 + q.x * q.x + q.y * q.y);
    double s = std::max(0., (-(q.x * .85 + q.y * .53) + 1) * l), y = .2126 * o.x + .7152 * o.y + .0722 * o.z;
    return {o.x, o.y, o.z, o.w, q.x * q.x + q.y * q.y, y * (.8 * o.w * s + .2 * (.45 + .55 * o.w) * (.6 + .4 * l))};
}
int main(int, char** v)
{
    float thatch = atof(v[1]); int kind = atoi(v[2]); int n = atoi(v[3]);
    const float unit = kind == 2 ? .00233f : 1.f; // the rock works in metres, the floors in finest units
    const int M = 12;
    std::vector<float> fus = {.8f, 1.7f, 2.4f, 3.4f, 4.8f, 6.8f, 9.6f, 13.6f, 19.2f, 27.f, 54.f};
    if (kind == 2) fus = {.8f, 1.7f, 3.4f, 6.8f, 9.6f, 13.6f, 27.f, 54.f, 107.f, 215.f, 430.f, 860.f, 1720.f, 3430.f, 6870.f, 13700.f};
    uint64_t s = 88172645463325252ull;
    auto r = [&] { s ^= s << 13; s ^= s >> 7; s ^= s << 17; return s; };
    std::vector<F4> at(2 * n), out, fine, fout;
    for (int i = 0; i < n; i++)
    {
        // 300 m of ground, so the wide noises average out as well
        uint32_t ox = 2000000000u + r() % 131072u, oy = 1500000000u + r() % 131072u; float fx, fy;
        std::memcpy(&fx, &ox, 4); std::memcpy(&fy, &oy, 4);
        at[2 * i] = F4(64.f + (r() % 65536) / 65536.f, 64.f + (r() % 65536) / 65536.f, 1.f, thatch);
        at[2 * i + 1] = F4(fx, fy, (float)kind, 0.f);
    }
    printf("%7s | %6s %6s %6s | %5s | %5s | %5s | %6s %6s | %5s\n", "fp mm", "r", "g", "b", "open", "slope", "ratio", "sd", "truth", "r");
    int bad = 0;
    for (float fu : fus)
    {
        for (int i = 0; i < n; i++) at[2 * i].z = fu * unit;
        run(at, out);
        fine.clear();
        for (int i = 0; i < n; i++) for (int k = 0; k < M * M; k++)
        {
            F4 a = at[2 * i]; a.z = .4f * unit;
            a.x += unit * fu * ((k % M + (r() % 1024) / 1024.f) / M - .5f); a.y += unit * fu * ((k / M + (r() % 1024) / 1024.f) / M - .5f);
            fine.push_back(a); fine.push_back(at[2 * i + 1]);
        }
        run(fine, fout);
        Lit m{}; double a = 0, b = 0, aa = 0, bb = 0, ab = 0;
        for (int i = 0; i < n; i++)
        {
            Lit o = lit(out[2 * i], out[2 * i + 1]);
            m.r += o.r / n; m.g += o.g / n; m.b += o.b / n; m.open += o.open / n; m.slope2 += o.slope2 / n;
            double t = 0;
            for (int k = 0; k < M * M; k++) t += lit(fout[2 * (i * M * M + k)], fout[2 * (i * M * M + k) + 1]).sun / (M * M);
            a += o.sun / n; b += t / n; aa += o.sun * o.sun / n; bb += t * t / n; ab += o.sun * t / n;
        }
        double sa = std::sqrt(aa - a * a), sb = std::sqrt(bb - b * b);
        printf("%7.1f | %.4f %.4f %.4f | %.3f | %.3f | %.3f | %.4f %.4f | %.2f\n", fu * 2.33, m.r, m.g, m.b, m.open, std::sqrt(m.slope2), a / b, sa / a, sb / b, (ab - a * b) / (sa * sb));
        bad += std::abs(a / b - 1) > .03;
    }
    if (bad) printf("FAIL: %d footprints more than 3%% off the ground they cover\n", bad);
    return bad ? 1 : 0;
}
