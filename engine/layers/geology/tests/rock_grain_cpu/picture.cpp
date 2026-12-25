// picture OUT.ppm footprint_m lithology width height switches
#include KERNEL
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <vector>
int main(int, char** a)
{
    int w = atoi(a[4]), h = atoi(a[5]);
    float v[4] = {(float)atof(a[2]), (float)atof(a[3]), (float)w, (float)atof(a[6])};
    std::vector<float> c(size_t(w) * h * 4);
    GlobalParams_0 g = {};
    g.view_0.data = (decltype(g.view_0.data))v; g.view_0.count = 1;
    g.found_0.data = (decltype(g.found_0.data))c.data(); g.found_0.count = size_t(w) * h;
    ComputeVaryingInput in = {};
    in.endGroupID = uint3(w * h, 1, 1);
    picture(&in, nullptr, &g);
    FILE* f = fopen(a[1], "wb");
    fprintf(f, "P6\n%d %d\n255\n", w, h);
    for (int k = 0; k < w * h; k++)
        for (int x = 0; x < 3; x++)
            fputc((int)(255 * std::pow(std::fmin(std::fmax(c[k * 4 + x] * 1.0f, 0.f), 1.f), 1 / 2.2f)), f);
    fclose(f);
}
