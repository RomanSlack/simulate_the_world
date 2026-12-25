// Runs the rock face on the CPU (tests/rock_band.rs): main FOOTPRINT SPACING N STONE X Y > floats.
// N x N points from (X, Y) m, four floats each (probe.slang res).
#include "probe.cpp"
#include <cstdio>
#include <cstdlib>
#include <vector>
int main(int c, char** v)
{
    float fp = atof(v[1]), dx = atof(v[2]), stone = atof(v[4]), x = atof(v[5]), y = atof(v[6]);
    uint32_t n = atoi(v[3]);
    std::vector<Vector<float, 4>> in, out(n * n);
    for (uint32_t k = 0; k < n * n; k++) in.push_back(Vector<float, 4>(x + (k % n) * dx, y + (k / n) * dx, fp, stone));
    GlobalParams_0 g = {};
    g.pts_0.data = in.data(); g.pts_0.count = in.size();
    g.res_0.data = out.data(); g.res_0.count = out.size();
    ComputeVaryingInput w = {};
    w.endGroupID = {n * n, 1, 1};
    rock_band(&w, nullptr, &g);
    fwrite(out.data(), 16, out.size(), stdout);
}
