// Runs tests/near_cpu.slang (its C++, PASS_CPP). In: pixels a side, then blocks (byte count, bytes): frame,
// view, crowns. Out: the rgba32f image.
#include PASS_CPP
#include <fstream>
#include <vector>

int main(int, char** a)
{
    std::ifstream f(a[1], std::ios::binary);
    auto word = [&] { uint32_t x = 0; f.read((char*)&x, 4); return x; };
    uint32_t px = word();
    std::vector<std::vector<float>> b(3);
    for (auto& x : b) { x.resize(word() / 4); f.read((char*)x.data(), x.size() * 4); }
    if (!f || b[0].size() * 4 != sizeof(*GlobalParams_0{}.F_0)) return 3;
    std::vector<float> out(size_t(px) * px * 4);
    GlobalParams_0 g{};
    g.F_0 = (decltype(g.F_0))b[0].data();
    g.V_0 = (decltype(g.V_0))b[1].data();
    g.crowns_0.data = b[2].data(); g.crowns_0.count = b[2].size();
    g.image_0.data = (decltype(g.image_0.data))out.data(); g.image_0.count = out.size() / 4;
    ComputeVaryingInput v{};
    v.startGroupID = {0, 0, 0};
    v.endGroupID = {uint32_t(b[2].size() / 18), 1, 1};
    near_draw(&v, nullptr, &g);
    std::ofstream(a[2], std::ios::binary).write((char*)out.data(), out.size() * 4);
}
