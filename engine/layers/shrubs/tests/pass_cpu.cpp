// Runs `shrubs_main` (Slang's own C++ of shaders/shrubs.slang, PASS_CPP) on the CPU for src/contract.rs.
// In: width, height, then blocks (byte count, bytes): uniforms, forms, cover grid, ecology tables, slots,
// state, depth image, and the one texel of app.surface_ldr. Out: the rgba32f image.
#include PASS_CPP
#include <fstream>
#include <thread>
#include <vector>

struct Tex : IRWTexture
{
    uint32_t w, h;
    int n;
    std::vector<float> v;
    bool whole;
    Tex(uint32_t w, uint32_t h, int n, std::vector<float> d) : w(w), h(h), n(n), v(d), whole(d.size() == size_t(w) * h * n) {}
    float* at(int x, int y)
    {
        static float zero[4] = {0, 0, 0, 0};
        if (x < 0 || y < 0 || x >= int(w) || y >= int(h)) return zero;
        return &v[whole ? (size_t(y) * w + x) * n : 0];
    }
    TextureDimensions GetDimensions(int) override { TextureDimensions d; d.reset(); d.width = w; d.height = h; return d; }
    void Load(const int32_t* p, void* out, size_t size) override { memcpy(out, at(p[0], p[1]), size); }
    void Sample(SamplerState, const float*, void*, size_t) override {}
    void SampleLevel(SamplerState, const float*, float, void*, size_t) override {}
    void* refAt(const uint32_t* p) override { return at(int(p[0]), int(p[1])); }
};

int main(int, char** a)
{
    std::ifstream f(a[1], std::ios::binary);
    auto word = [&] { uint32_t x = 0; f.read((char*)&x, 4); return x; };
    uint32_t w = word(), h = word();
    std::vector<std::vector<float>> b(8);
    for (auto& x : b) { x.resize(word() / 4); f.read((char*)x.data(), x.size() * 4); }
    if (!f || b[0].size() * 4 != sizeof(*GlobalParams_0{}.F_0)) return 3;
    Tex depth(w, h, 1, b[6]), ldr(w, h, 4, b[7]), one(w, h, 4, {1, 1, 1, 1}), none(w, h, 4, {0, 0, 0, 0}), green(w, h, 4, {0, 0, 0, 1}), summer(w, h, 4, {1, 1, 1, 64});
    Tex out(w, h, 4, std::vector<float>(size_t(w) * h * 4));
    GlobalParams_0 g{};
    g.F_0 = (decltype(g.F_0))b[0].data();
    auto bind = [](auto& s, std::vector<float>& v) { s.data = (decltype(s.data))v.data(); s.count = v.size() * 4 / sizeof(*s.data); };
    bind(g.forms_0, b[1]); bind(g.cover_grid_0, b[2]); bind(g.eco_tables_0, b[3]); bind(g.eco_slots_0, b[4]); bind(g.eco_state_0, b[5]);
    g.vis_depth_0.texture = &depth; g.surface_ldr_0.texture = &ldr; g.sun_vis_0.texture = &one; g.sky_vis_0.texture = &one;
    g.grass_surface_0.texture = &none; g.geology_rock_0.texture = &none; g.out_shrubs_0.texture = &out;
    g.season_canopy_0.texture = &green; g.season_ground_0.texture = &summer; g.terrain_normal_0.texture = &none; // nothing has turned (ADR 0130)
    std::vector<std::thread> t;
    const uint32_t N = 4, rows = (h + 7) / 8;
    for (uint32_t k = 0; k < N; k++)
        t.emplace_back([&, k] {
            for (uint32_t y = k; y < rows; y += N) {
                ComputeVaryingInput v{};
                v.startGroupID = {0, y, 0};
                v.endGroupID = {(w + 7) / 8, y + 1, 1};
                shrubs_main(&v, nullptr, &g);
            }
        });
    for (auto& x : t) x.join();
    std::ofstream(a[2], std::ios::binary).write((char*)out.v.data(), out.v.size() * 4);
}
