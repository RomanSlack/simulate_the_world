// Runs prefilter_main (compiled from prefilter.slang) over a file of points:
//   driver SEEDS FRAME POINTS OUT THREADS
// The generated C++ is included, so there is one translation unit and nothing to link.
#include KERNEL
#include <cstdio>
#include <cstdlib>
#include <thread>
#include <vector>

template <class T> static std::vector<T> load(const char* path)
{
    FILE* f = fopen(path, "rb");
    if (!f) { perror(path); exit(1); }
    fseek(f, 0, SEEK_END);
    std::vector<T> v(ftell(f) / sizeof(T));
    rewind(f);
    if (fread(v.data(), sizeof(T), v.size(), f) != v.size()) exit(1);
    fclose(f);
    return v;
}

int main(int, char** a)
{
    auto seeds = load<Vector<uint32_t, 4>>(a[1]);
    auto frame = load<Vector<float, 4>>(a[2]);
    auto pts = load<Pt_0>(a[3]);
    std::vector<Vector<float, 4>> res(2 * pts.size());
    GlobalParams_0 g = {};
    g.qz_seeds_0 = {seeds.data(), seeds.size()};
    g.pts_0 = {pts.data(), pts.size()};
    g.frame_0 = {frame.data(), frame.size()};
    g.res_0 = {res.data(), res.size()};
    uint32_t n = atoi(a[5]), per = (pts.size() + n - 1) / n;
    std::vector<std::thread> ts;
    for (uint32_t t = 0; t < n; ++t)
        ts.emplace_back([&, t] {
            ComputeVaryingInput v = {};
            v.startGroupID = {t * per, 0, 0};
            v.endGroupID = {std::min<uint32_t>((t + 1) * per, pts.size()), 1, 1};
            if (v.startGroupID.x < v.endGroupID.x) prefilter_main(&v, nullptr, &g);
        });
    for (auto& t : ts) t.join();
    FILE* f = fopen(a[4], "wb");
    return fwrite(res.data(), sizeof(res[0]), res.size(), f) == res.size() && !fclose(f) ? 0 : 1;
}
