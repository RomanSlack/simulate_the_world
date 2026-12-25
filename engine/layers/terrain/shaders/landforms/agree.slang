// Kernels of tools/landform-agree. Compiled once per form with -DFORM=<namespace> and a generated file
// that includes the form; without FORM it answers for site.slang alone.
#include "site.slang"

// [seed x 4, rounds], then WORDS per site
[[vk::binding(0, 0)]] StructuredBuffer<uint> sites;
[[vk::binding(1, 0)]] RWStructuredBuffer<uint> answers;
static const uint WORDS = 18;

Site read_site(uint n)
{
    uint a = 8 + n * WORDS;
    Site s;
    s.face = sites[a]; s.i = sites[a + 1]; s.j = sites[a + 2];
    s.metric_i = float2(asfloat(sites[a + 3]), asfloat(sites[a + 4]));
    s.metric_j = float2(asfloat(sites[a + 5]), asfloat(sites[a + 6]));
    s.elev = asfloat(sites[a + 7]);
    s.grad = float2(asfloat(sites[a + 8]), asfloat(sites[a + 9]));
    s.curv = float2(asfloat(sites[a + 10]), asfloat(sites[a + 11]));
    s.twist = asfloat(sites[a + 12]);
    s.area = asfloat(sites[a + 13]); s.above_channel = asfloat(sites[a + 14]); s.cliff_above = asfloat(sites[a + 15]);
    s.ground = sites[a + 16]; s.rock = asfloat(sites[a + 17]);
    return s;
}
uint4 read_seed() { return uint4(sites[0], sites[1], sites[2], sites[3]); }

// A bump per level-20 cell, the test form of site.rs.
struct Bumps : IForm
{
    static float raw(Site s, uint4 seed)
    {
        float h = 0.0;
        for (uint k = 0; k < 9; k++)
        {
            uint2 c = s.around(20, k);
            float2 d = s.from_cell(20, c);
            float r = max(1.0 - dot(d, d) / 64.0, 0.0);
            h += r * r * unit(hash(seed, s.face, 20, c, 0).x);
        }
        return h;
    }
}

#ifndef FORM
// 16 words per site: 8 integers, then 8 floats
[shader("compute")]
[numthreads(64, 1, 1)]
void base_main(uint3 tid: SV_DispatchThreadID)
{
    uint n = tid.x;
    Site s = read_site(n);
    uint4 seed = read_seed();
    uint level = 14 + n % 18; // 14 to 31
    uint2 c = s.around(level, n % 9);
    uint4 h = hash(seed, s.face, level, c, n);
    Site p = s.moved(int2(h.xy >> 17) - 16384);
    float2 d = s.from_cell(level, c);
    uint a[8] = { c.x, c.y, h.x, h.y, h.z, h.w, p.i, p.j };
    float b[8] = { d.x, d.y, p.elev, p.grad.x, p.grad.y, s.face_fade(), s.width(level), zero_mean<Bumps>(s, seed) };
    for (uint k = 0; k < 8; k++)
    {
        answers[n * 16 + k] = a[k];
        answers[n * 16 + 8 + k] = asuint(b[k]);
    }
}
#else
// 2 words per site: raw and weight
[shader("compute")]
[numthreads(64, 1, 1)]
void form_main(uint3 tid: SV_DispatchThreadID)
{
    uint n = tid.x;
    Site s = read_site(n);
    answers[n * 2] = asuint(FORM::raw(s, read_seed()));
    answers[n * 2 + 1] = asuint(FORM::weight(s));
}
// A level-23 page with its border: 68 x 68 cells of about 1.1 m, the mean of 2 x 2 samples each, less the
// mean of the level-18 cell. A page touches 4 x 4 of those cells: 16 sites. First page_mean, then page_main.
[[vk::binding(2, 0)]] RWStructuredBuffer<float> means;
Site in_cell(uint n, uint2 at)
{
    Site s = read_site(n);
    return s.moved(int2(at) - int2(uint2(s.i, s.j) & ((1u << SHIFT) - 1u)));
}
float shown(Site s) { return FORM::weight(s) * FORM::raw(s, read_seed()) * s.face_fade(); }
[shader("compute")]
[numthreads(64, 1, 1)]
void page_mean(uint k: SV_GroupIndex, uint3 gid: SV_GroupID)
{
    uint n = gid.y * 16 + gid.x;
    means[n * 64 + k] = shown(in_cell(n, mean_at(k)));
}
[shader("compute")]
[numthreads(4, 4, 1)]
void page_main(uint3 tid: SV_DispatchThreadID)
{
    uint2 x = tid.xy + 30; // the border is 2 cells of the level-18 cell before
    uint n = tid.z * 16 + x.y / 32 * 4 + x.x / 32;
    float mean = 0.0;
    for (uint k = 0; k < 64; k++) mean += means[n * 64 + k];
    float h = 0.0;
    for (uint q = 0; q < 4; q++)
    {
        Site s = in_cell(n, x % 32 * 512 + 128 + uint2(q & 1, q >> 1) * 256);
        h += shown(s) - mean / 64.0 * mean_share(s);
    }
    answers[(tid.z * 68 + tid.y) * 68 + tid.x] = asuint(h / 4.0);
}
#endif
