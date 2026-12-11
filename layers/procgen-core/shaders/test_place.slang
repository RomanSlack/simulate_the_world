// Parity kernel for procgen-core-0008: placement candidates on the GPU.
// params: [pls.x, pls.y, pls.z, pls.w, nls.x, nls.y, nls.z, nls.w, layer,
//          level, log2_count, face, base_i, base_j, row, n_oct,
//          then n_oct x (w, amp_bits)]
// Thread g = candidate: cell c = g >> log2_count, index = g & (count - 1),
// cell (face, level, base_i + c % row, base_j + c / row).
// Integer density: threshold_24 = (c % row) * 2^24 / row (a gradient).
// Float density: p = clamp(0.5 + sum amp * gnoise(candidate position), 0, 1).
// Output: 6 words per candidate: I, J, seed.z, seed.w,
//         survives_q | survives_float << 1, p as f32 bits.
#include "procgen.slang"

[[vk::binding(0, 0)]] StructuredBuffer<uint> params;
[[vk::binding(1, 0)]] RWStructuredBuffer<uint> place_out;

[shader("compute")]
[numthreads(64, 1, 1)]
void place_main(uint3 tid: SV_DispatchThreadID)
{
    uint nout, stride;
    place_out.GetDimensions(nout, stride);
    uint g = tid.x;
    if (g * 6u + 5u >= nout) return;
    uint4 pls = uint4(params[0], params[1], params[2], params[3]);
    uint4 nls = uint4(params[4], params[5], params[6], params[7]);
    uint layer = params[8];
    uint k = params[10];
    uint row = params[14];
    uint c = g >> k;
    uint index = g & ((1u << k) - 1u);
    CellKey cell;
    cell.face = params[11];
    cell.level = params[9];
    cell.i = params[12] + c % row;
    cell.j = params[13] + c / row;
    uint4 seed;
    uint2 ij = place_candidate(pls, cell, layer, index, k, 0u, seed);
    uint t24 = ((c % row) << 24u) / row; // row <= 256 keeps this in u32
    LatticePoint p;
    p.face = cell.face;
    p.i = ij.x;
    p.j = ij.y;
    p.sub = float2(0.0, 0.0);
    float n = 0.0;
    uint n_oct = params[15];
    for (uint o = 0u; o < n_oct; o++)
    {
        uint w = params[16u + 2u * o];
        n += fbm_term(nls, p, w, asfloat(params[17u + 2u * o]), T_PLAIN, 0u, 1.0, 0u).x;
    }
    float dens = clamp(0.5 + n, 0.0, 1.0);
    uint bits = (place_survives_q(seed.z, t24) ? 1u : 0u) | (place_survives(seed.z, dens) ? 2u : 0u);
    place_out[g * 6u] = ij.x;
    place_out[g * 6u + 1u] = ij.y;
    place_out[g * 6u + 2u] = seed.z;
    place_out[g * 6u + 3u] = seed.w;
    place_out[g * 6u + 4u] = bits;
    place_out[g * 6u + 5u] = asuint(dens);
}
