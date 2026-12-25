// soil OUT: for three soils and texel levels 0 to 6, patches of half a metre, height and colour, raw f32.
#include "soil_gen.cpp"
#include <cstdio>
#include <thread>
#include <vector>
int main(int, char** v)
{
    using F4 = Vector<float, 4>;
    // the survey's mean (gravelly loam), a cracked bare clay, a sandy loam under steppe
    Soil_0 soils[3] = {
        {F4(.209f, .153f, .102f, .12f), F4(.21f, .38f, .32f, .48f), F4(.10f, 0.f, .27f, .39f), F4(.233f, .188f, .148f, .57f)},
        {F4(.236f, .186f, .134f, .05f), F4(.45f, .15f, .03f, .5f), F4(.7f, .1f, .1f, .1f), F4(.233f, .188f, .148f, .1f)},
        {F4(.236f, .186f, .134f, .08f), F4(.12f, .62f, .10f, .6f), F4(.05f, 0.f, .3f, .2f), F4(.233f, .188f, .148f, .5f)}};
    const int P = 4;
    for (int s = 0; s < 3; s++) for (int L = 0; L < 7; L++)
    {
        int n = 1024 >> L;
        std::vector<Vector<int, 4>> in; in.reserve(size_t(P) * n * n);
        for (int p = 0; p < P; p++) for (int y = 0; y < n; y++) for (int x = 0; x < n; x++)
            in.push_back({(p * 7919 + 100) * 2048 + (x << L) + ((1 << L) >> 1), (p * 5323 + 900) * 2048 + (y << L) + ((1 << L) >> 1), L, s});
        while (in.size() % 4) in.push_back(in[0]);
        std::vector<F4> out(in.size());
        std::vector<std::thread> th;
        for (int t = 0; t < 4; t++) th.emplace_back([&, t] {
            GlobalParams_0 g{};
            g.pin_0.data = in.data(); g.pin_0.count = in.size();
            g.soils_0.data = soils; g.soils_0.count = 3;
            g.pout_0.data = out.data(); g.pout_0.count = out.size();
            ComputeVaryingInput vi{};
            vi.startGroupID = {uint32_t(in.size() / 4 * t), 0, 0}; vi.endGroupID = {uint32_t(in.size() / 4 * (t + 1)), 1, 1};
            main_0(&vi, nullptr, &g);
        });
        for (auto& t : th) t.join();
        char f[256]; snprintf(f, 256, "%s/s%d-L%d.f32", v[1], s, L);
        FILE* o = fopen(f, "wb"); fwrite(out.data(), 16, size_t(P) * n * n, o); fclose(o);
    }
}
