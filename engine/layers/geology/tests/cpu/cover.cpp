// Runs geology's rock_main (rock.slang, unchanged) for a list of frames of 96 x 96 pixels:
//   cover FRAMES OUT TABLES SLOTS CELLS MASK_BASE MASKS COVER_BASE COVER
// Depth is 1 everywhere, so the frame's matrix alone places the pixels. The terrain normal of a
// frame is its up0. OUT: rock cover (f32) per pixel.
#include KERNEL
#include <atomic>
#include <cstdio>
#include <cstdlib>
#include <thread>
#include <vector>

static const uint32_t N = 96;

template <class T> static std::vector<T> load(const char* path)
{
    FILE* f = fopen(path, "rb");
    if (!f) { perror(path); exit(1); }
    fseek(f, 0, SEEK_END);
    std::vector<T> v(ftell(f) / sizeof(T));
    rewind(f);
    if (fread(v.data(), sizeof(T), v.size(), f) != v.size()) exit(1);
    fclose(f);
    return v;
}

struct Image : IRWTexture
{
    float fill[4] = {1, 1, 1, 1};
    std::vector<Vector<float, 4>> px;
    TextureDimensions GetDimensions(int) override { return {}; }
    void Load(const int32_t*, void* out, size_t n) override { memcpy(out, fill, n); }
    void Sample(SamplerState, const float*, void*, size_t) override { abort(); }
    void SampleLevel(SamplerState, const float*, float, void*, size_t) override { abort(); }
    void* refAt(const uint32_t* p) override { return &px[p[1] * N + p[0]]; }
};

int main(int, char** a)
{
    auto frames = load<RockFrame_natural_0>(a[1]);
    std::vector<uint32_t> t[7];
    for (int k = 0; k < 7; ++k) t[k] = load<uint32_t>(a[3 + k]);
    std::vector<float> out(frames.size() * N * N);
    std::atomic<size_t> next{0};
    auto work = [&] {
        for (size_t k; (k = next++) < frames.size();)
        {
            Image depth, normal, rock;
            rock.px.resize(N * N);
            for (int c = 0; c < 3; ++c) normal.fill[c] = 0.5f + 0.5f * (&frames[k].up0_0.x)[c];
            GlobalParams_0 g = {};
            g.F_0 = &frames[k];
            g.vis_depth_0.texture = &depth;
            g.terrain_normal_0.texture = &normal;
            g.out_rock_0.texture = &rock;
            StructuredBuffer<uint32_t>* b[7] = {&g.rock_tables_0, &g.rock_slots_0, &g.rock_cells_0, &g.rock_mask_base_0, &g.rock_masks_0, &g.rock_cover_base_0, &g.rock_cover_0};
            for (int q = 0; q < 7; ++q) *b[q] = {t[q].data(), t[q].size()};
            ComputeVaryingInput v = {};
            v.endGroupID = {N / 8, N / 8, 1};
            rock_main(&v, nullptr, &g);
            for (uint32_t p = 0; p < N * N; ++p) out[k * N * N + p] = rock.px[p].x;
        }
    };
    std::thread other(work);
    work();
    other.join();
    FILE* f = fopen(a[2], "wb");
    return fwrite(out.data(), 4, out.size(), f) == out.size() && !fclose(f) ? 0 : 1;
}
