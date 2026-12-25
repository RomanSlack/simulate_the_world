// Runs one dispatch of tests/contracts.slang (compiled to C++, included by src/contracts.rs above
// this text) on the buffers of a job file and writes what it wrote.
#include <cstdio>
#include <cstring>
#include <map>
#include <string>
#include <vector>
static std::vector<char> job;
static size_t at = 0;
static uint32_t word() { uint32_t v; memcpy(&v, &job[at], 4); at += 4; return v; }
struct Tex : ITexture {
    uint32_t w, h, c;
    std::vector<float> d;
    void read() { w = word(); h = word(); c = word(); d.resize(size_t(w) * h * c); memcpy(d.data(), &job[at], d.size() * 4); at += d.size() * 4; }
    const float* px(int x, int y) const { x = x < 0 ? 0 : x >= int(w) ? w - 1 : x; y = y < 0 ? 0 : y >= int(h) ? h - 1 : y; return &d[(size_t(y) * w + x) * c]; }
    TextureDimensions GetDimensions(int) override { TextureDimensions t; t.reset(); t.width = w; t.height = h; t.numberOfLevels = 1; return t; }
    void Load(const int32_t* v, void* o, size_t n) override { memcpy(o, px(v[0], v[1]), n); }
    void SampleLevel(SamplerState, const float* l, float, void* o, size_t n) override {
        float x = l[0] * w - .5f, y = l[1] * h - .5f, fx = floorf(x), fy = floorf(y);
        const float *a = px(fx, fy), *b = px(fx + 1, fy), *e = px(fx, fy + 1), *f = px(fx + 1, fy + 1);
        for (size_t k = 0; k < n / 4; k++) ((float*)o)[k] = (a[k] * (1 - (x - fx)) + b[k] * (x - fx)) * (1 - (y - fy)) + (e[k] * (1 - (x - fx)) + f[k] * (x - fx)) * (y - fy);
    }
    void Sample(SamplerState s, const float* l, void* o, size_t n) override { SampleLevel(s, l, 0, o, n); }
};
template <typename T> std::vector<T> list(size_t least) {
    std::vector<T> v(std::max(least, size_t(1)));
    uint32_t n = word();
    if (n > v.size() * sizeof(T)) v.resize((n + sizeof(T) - 1) / sizeof(T));
    memcpy((void*)v.data(), &job[at], n);
    at += n;
    return v;
}
int main(int, char** argv) {
    FILE* f = fopen(argv[1], "rb");
    fseek(f, 0, SEEK_END);
    job.resize(ftell(f));
    rewind(f);
    if (fread(job.data(), 1, job.size(), f) != job.size()) return 2;
    fclose(f);
    uint32_t entry = word(), gx = word(), gy = word(), gz = word(), outs = word();
    const size_t cap = 262144;
    auto frame = list<FRAME>(1);
    auto species = list<Species_0>(1);
    auto profiles = list<Profile_0>(1);
    auto opts = list<uint32_t>(2);
    auto in = list<Clump_0>(4 * cap);
    auto tufts = list<uint32_t>(384 * 384);
    Tex tex[8];
    for (auto& t : tex) t.read();
    std::vector<uint32_t> args(64), emergent(384 * 384);
    std::vector<Clump_0> placed(4 * cap);
    std::vector<Vector<float, 4>> probe(outs + 1);
    GlobalParams_0 g = {};
    g.FR = frame.data();
    g.SPECIES = {species.data(), species.size()};
    g.PROFILES = {profiles.data(), profiles.size()};
    g.OPT = {opts.data(), opts.size()};
    g.CLUMPS_RO = {in.data(), in.size()};
    g.TUFTS = {tufts.data(), tufts.size()};
    g.HEIGHTS.texture = &tex[0]; g.ECO_NEAR.texture = &tex[1]; g.ECO_FAR.texture = &tex[2]; g.NORM.texture = &tex[3];
    g.WET.texture = &tex[4]; g.FAR.texture = &tex[5]; g.DEPTH.texture = &tex[6]; g.BED.texture = &tex[7];
    g.ARGS = {args.data(), args.size()};
    g.EMERGENT = {emergent.data(), emergent.size()};
    g.CLUMPS = {placed.data(), placed.size()};
    std::vector<uint32_t> order(4 * cap);
    for (size_t k = 0; k < order.size(); k++) order[k] = uint32_t(k % cap); // the order as placed, whole clumps
    g.ORDER = {order.data(), order.size()};
    g.PROBE = {probe.data(), probe.size()};
    ComputeVaryingInput v = {};
    v.endGroupID = {gx, gy, gz};
    void (*run[])(ComputeVaryingInput*, void*, void*) = {place_cs, place_far_cs, plant_probe, pixel_probe, ground_probe, number_probe, element_probe, foot_probe};
    run[entry](&v, nullptr, &g);
    fwrite(probe.data(), 16, outs, stdout);
    fwrite(emergent.data(), 4, emergent.size(), stdout);
    for (int b = 0; b < 4; b++) fwrite(&args[4 * b + 1], 4, 1, stdout);
    for (int b = 0; b < 4; b++) fwrite(&placed[b * cap], sizeof(Clump_0), std::min(size_t(args[4 * b + 1]), cap), stdout);
    return 0;
}
