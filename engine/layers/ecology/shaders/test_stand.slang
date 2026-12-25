// Parity kernel for stand.slang. queries: 8 words per case: (face, i, j, n), then the cap bytes
// packed, a weight seed, a split hash, 0. Output: 8 words: cohort (2), patch hash of level 19 (2),
// split (4).
#include "procgen.slang"
#include "stand.slang"

[[vk::binding(0, 0)]] StructuredBuffer<uint> queries;
[[vk::binding(1, 0)]] RWStructuredBuffer<uint> stand_out;

[shader("compute")]
[numthreads(64, 1, 1)]
void stand_main(uint3 tid: SV_DispatchThreadID)
{
    uint nq, stride;
    queries.GetDimensions(nq, stride);
    uint g = tid.x * 8u;
    if (g + 7u < nq)
    {
        uint face = queries[g], i = queries[g + 1u], j = queries[g + 2u];
        int2 c = stand_cohort(STAND_CONIFER, 77u, face, i, j);
        uint4 p = stand_patch(77u, face, i, j, 19u);
        uint cb = queries[g + 4u];
        uint4 cap = uint4(cb & 255u, (cb >> 8) & 255u, (cb >> 16) & 255u, cb >> 24);
        uint4 w = pcg4d(uint4(queries[g + 5u], 1u, 2u, 3u)) >> 10;
        uint4 s = stand_split(queries[g + 3u], w, cap, queries[g + 6u]);
        stand_out[g] = asuint(c.x);
        stand_out[g + 1u] = asuint(c.y);
        stand_out[g + 2u] = p.y;
        stand_out[g + 3u] = p.w;
        stand_out[g + 4u] = s.x;
        stand_out[g + 5u] = s.y;
        stand_out[g + 6u] = s.z;
        stand_out[g + 7u] = s.w;
    }
}
