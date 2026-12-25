// Runs `soft` (tests/leaves_cpu.slang behind shaders/near.slang, as Slang's C++, PASS_CPP) for src/look.rs.
// In: width, height, then two blocks (byte count, bytes): the uniforms and the crowns. Out: the rgba32f image.
#include PASS_CPP
#include <fstream>
#include <vector>

int main(int, char** a)
{
    std::ifstream f(a[1], std::ios::binary);
    auto word = [&] { uint32_t x = 0; f.read((char*)&x, 4); return x; };
    uint32_t w = word(), h = word();
    std::vector<float> b[2];
    for (auto& x : b) { x.resize(word() / 4); f.read((char*)x.data(), x.size() * 4); }
    if (!f || w != h || b[0].size() * 4 != sizeof(*GlobalParams_0{}.F_0)) return 3;
    std::vector<float> out(size_t(w) * h * 4), nearest(size_t(w) * h, 1e30f);
    std::vector<uint32_t> extent{w, h};
    GlobalParams_0 g{};
    g.F_0 = (decltype(g.F_0))b[0].data();
    auto bind = [](auto& s, auto& v) { s.data = (decltype(s.data))v.data(); s.count = v.size() * 4 / sizeof(*s.data); };
    bind(g.crowns_0, b[1]); bind(g.picture_0, out); bind(g.nearest_0, nearest); bind(g.extent_0, extent);
    ComputeVaryingInput v{};
    v.startGroupID = {0, 0, 0};
    v.endGroupID = {uint32_t(b[1].size() / 18), 1, 1};
    soft(&v, nullptr, &g);
    std::ofstream(a[2], std::ios::binary).write((char*)out.data(), out.size() * 4);
}
