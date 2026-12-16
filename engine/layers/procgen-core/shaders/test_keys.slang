// Parity kernel for procgen-core-0003: key topology on the GPU.
// Per input key (3 words) writes 30 words: parent (3), children (4 x 3),
// neighbours (4 x 3), packed rotations (rot_d << 2d), footprint origin (2).
#include "procgen.slang"

[[vk::binding(0, 0)]] StructuredBuffer<uint> keys_in;
[[vk::binding(1, 0)]] RWStructuredBuffer<uint> keys_out;

void put3(uint base, uint3 w)
{
    keys_out[base] = w.x;
    keys_out[base + 1u] = w.y;
    keys_out[base + 2u] = w.z;
}

[shader("compute")]
[numthreads(64, 1, 1)]
void keys_main(uint3 tid: SV_DispatchThreadID)
{
    uint n, stride;
    keys_in.GetDimensions(n, stride);
    uint idx = tid.x;
    if (idx * 3u + 2u >= n) return;
    CellKey k = key_unpack(uint3(keys_in[idx * 3u], keys_in[idx * 3u + 1u], keys_in[idx * 3u + 2u]));
    uint o = idx * 30u;
    put3(o, key_pack(key_parent(k)));
    for (uint q = 0u; q < 4u; q++)
        put3(o + 3u + 3u * q, key_pack(key_child(k, q)));
    uint rots = 0u;
    for (uint d = 0u; d < 4u; d++)
    {
        uint rot;
        CellKey nb = key_neighbor(k, d, rot);
        put3(o + 15u + 3u * d, key_pack(nb));
        rots |= rot << (2u * d);
    }
    keys_out[o + 27u] = rots;
    uint2 fp = key_footprint_origin(k);
    keys_out[o + 28u] = fp.x;
    keys_out[o + 29u] = fp.y;
}
