// Runs one kernel of tests/rock_cpu.slang: rock_cpu <kernel> <items> <width> <height>.
// stdin: buffers in the order below, each a u32 byte count and its bytes. stdout: the item
// buffer, then the three pass targets (rgba floats, width x height).
#include KERNELS
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <vector>

struct Tex : IRWTexture
{
    std::vector<float> d;
    uint32_t w = 0, h = 0, n = 4;
    Tex(uint32_t w, uint32_t h, uint32_t n) : d(size_t(w) * h * n), w(w), h(h), n(n) {}
    TextureDimensions GetDimensions(int) override
    {
        TextureDimensions t;
        t.reset();
        t.width = w;
        t.height = h;
        return t;
    }
    void* refAt(const uint32_t* p) override
    {
        if (p[0] >= w || p[1] >= h)
            abort();
        return &d[(size_t(p[1]) * w + p[0]) * n];
    }
    void Load(const int32_t* p, void* out, size_t size) override { memcpy(out, refAt((const uint32_t*)p), size); }
    void Sample(SamplerState, const float*, void*, size_t) override { abort(); }
    void SampleLevel(SamplerState, const float*, float, void*, size_t) override { abort(); }
};

static std::vector<uint32_t> blob()
{
    uint32_t n = 0;
    if (fread(&n, 4, 1, stdin) != 1)
        abort();
    std::vector<uint32_t> v(n / 4 + 4);
    if (fread(v.data(), 1, n, stdin) != n)
        abort();
    v.resize(n / 4);
    return v;
}

template<class B> static void bind(B& b, std::vector<uint32_t>& v)
{
    b.data = (decltype(b.data))v.data();
    b.count = v.size() * 4 / sizeof(*b.data);
}

static void fill(Tex& t, const std::vector<uint32_t>& v)
{
    if (!v.empty() && v.size() != t.d.size())
        abort();
    memcpy(t.d.data(), v.data(), v.size() * 4);
}

int main(int, char** a)
{
    uint32_t items = atoi(a[2]), w = atoi(a[3]), h = atoi(a[4]);
    std::vector<uint32_t> b[13];
    for (auto& v : b)
        v = blob();
    Tex depth(w, h, 1), normal(w, h, 4), surface(w, h, 4), rock(w, h, 4), albedo(w, h, 4), shading(w, h, 4);
    std::vector<float> out(size_t(items) * 16);
    GlobalParams_0 g = {};
    g.F_0 = (decltype(g.F_0))b[0].data();
    bind(g.rock_tables_0, b[1]);
    bind(g.rock_slots_0, b[2]);
    bind(g.rock_cells_0, b[3]);
    bind(g.rock_mask_base_0, b[4]);
    bind(g.rock_masks_0, b[5]);
    bind(g.rock_cover_base_0, b[6]);
    bind(g.rock_cover_0, b[7]);
    bind(g.qz_seeds_0, b[8]);
    bind(g.tin_0, b[9]);
    fill(depth, b[10]);
    fill(normal, b[11]);
    fill(rock, b[12]);
    g.vis_depth_0.texture = &depth;
    g.terrain_normal_0.texture = &normal;
    g.surface_ldr_0.texture = &surface;
    g.rock_in_0.texture = &rock;
    g.out_rock_0.texture = &rock;
    g.out_rock_albedo_0.texture = &albedo;
    g.out_rock_normal_0.texture = &shading;
    g.tout_0.data = (decltype(g.tout_0.data))out.data();
    g.tout_0.count = out.size() / 4;
    ComputeVaryingInput vi = {};
    vi.endGroupID = uint3(items, 1, 1);
    const char* k = a[1];
#define KERNEL(name) if (!strcmp(k, #name)) name(&vi, nullptr, &g)
    KERNEL(cell_main);
    KERNEL(level_main);
    KERNEL(face_main);
    KERNEL(cover_main);
    KERNEL(field_main);
    KERNEL(unmix_main);
    vi.endGroupID = uint3((w + 7) / 8, (h + 7) / 8, 1);
    KERNEL(rock_main);
    fwrite(out.data(), 4, out.size(), stdout);
    for (Tex* t : {&rock, &albedo, &shading})
        fwrite(t->d.data(), 4, t->d.size(), stdout);
}
