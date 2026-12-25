// Compares the shader (compiled for the CPU) with src/roots.rs on the points the Rust test wrote.
#include <cstdint>
#include <cstdio>
#include <cmath>
#include <algorithm>
#include "roots_c.cpp"
int main(int, char** v) {
    struct P { uint32_t i[5]; float f[5]; float o[6]; uint32_t id; } p;
    FILE* f = fopen(v[1], "rb");
    long n = 0, hit = 0, id = 0, far = 0; double up = 0, cover = 0;
    while (fread(&p, sizeof p, 1, f) == 1) {
        float o[6]; uint32_t k;
        roots_c(p.i, p.f, o, &k);
        n++; hit += p.o[1] > 0; id += k != p.id;
        double d = std::fabs(o[0] - p.o[0]);
        up = std::max(up, d); far += d > 1e-3; cover = std::max(cover, (double)std::fabs(o[1] - p.o[1]));
    }
    printf("%ld points, %ld on a root, %ld with another id, height off by at most %.3f mm (%ld over 1 mm), cover by %.4f\n", n, hit, id, up * 1e3, far, cover);
    return n == 0 || id > n / 10000 || far > n / 10000;
}
