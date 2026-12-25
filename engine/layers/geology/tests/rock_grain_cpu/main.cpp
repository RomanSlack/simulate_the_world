// stdin: n, then n int4 and n float4. stdout: 2 n float4.
#include KERNEL
#include <cstdio>
#include <vector>
int main()
{
    uint32_t n = 0;
    if (fread(&n, 4, 1, stdin) != 1) return 1;
    std::vector<int32_t> a(n * 4);
    std::vector<float> b(n * 4), c(n * 8);
    if (fread(a.data(), 16, n, stdin) != n || fread(b.data(), 16, n, stdin) != n) return 1;
    GlobalParams_0 g = {};
    g.place_0.data = (decltype(g.place_0.data))a.data(); g.place_0.count = n;
    g.rest_0.data = (decltype(g.rest_0.data))b.data(); g.rest_0.count = n;
    g.found_0.data = (decltype(g.found_0.data))c.data(); g.found_0.count = 2 * n;
    ComputeVaryingInput v = {};
    v.endGroupID = uint3(n, 1, 1);
    probe(&v, nullptr, &g);
    fwrite(c.data(), 32, n, stdout);
}
