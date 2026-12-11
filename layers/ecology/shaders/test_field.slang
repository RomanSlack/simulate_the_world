// Parity kernel for ecology-0005: community_at and stratum_cover on the GPU.
// queries: 4 words per point (face, i, j, level). Output: 6 words per point:
// state word, cover-valid flag, 4 cover words.
#include "ecology.slang"

[[vk::binding(5, 0)]] StructuredBuffer<uint> queries;
[[vk::binding(6, 0)]] RWStructuredBuffer<uint> field_out;

[shader("compute")]
[numthreads(64, 1, 1)]
void field_main(uint3 tid: SV_DispatchThreadID)
{
    uint nq, stride;
    queries.GetDimensions(nq, stride);
    uint g = tid.x;
    if (g * 4u + 3u >= nq) return;
    uint face = queries[g * 4u], i = queries[g * 4u + 1u], j = queries[g * 4u + 2u], level = queries[g * 4u + 3u];
    uint4 cover;
    bool ok = eco_cover_words(face, i, j, level, cover);
    field_out[g * 6u] = eco_state_word(face, i, j, level);
    field_out[g * 6u + 1u] = ok ? 1u : 0u;
    field_out[g * 6u + 2u] = cover.x;
    field_out[g * 6u + 3u] = cover.y;
    field_out[g * 6u + 4u] = cover.z;
    field_out[g * 6u + 5u] = cover.w;
}
