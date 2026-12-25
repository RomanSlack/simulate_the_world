// Highest and lowest depth of the fine sun map around each tile of 4 x 4 texels, so that a reader knows
// from one load whether anything stands over it, and how far the sun's disc can reach
// (plant_sun.slang). A tile holds the 12 x 12 texels around it: every texel that the reader's
// largest kernel (8 x 8) can touch from a point of the tile. 0 is empty, reversed Z.
// One group makes 8 x 8 tiles from the 10 x 10 blocks of 4 x 4 texels around them.

[[vk::binding(0, 0)]] Texture2D<float> map;
[[vk::binding(1, 0)]] [[vk::image_format("rg32f")]] WTexture2D<float2> range_out;

groupshared float2 blocks[100];

void read_block(uint2 group, uint i)
{
    int2 corner = (int2(group * 8) + int2(int(i % 10), int(i / 10)) - 1) * 4;
    float2 r = float2(0.0, 1.0);
    [unroll] for (int y = 0; y < 4; y++)
    [unroll] for (int x = 0; x < 4; x++)
    {
        float z = map.Load(int3(clamp(corner + int2(x, y), int2(0, 0), int2(2047, 2047)), 0));
        r = float2(max(r.x, z), min(r.y, z));
    }
    blocks[i] = r;
}

[shader("compute")]
[numthreads(8, 8, 1)]
void range_cs(uint3 group : SV_GroupID, uint i : SV_GroupIndex)
{
    read_block(group.xy, i);
    if (i < 36)
        read_block(group.xy, i + 64);
    GroupMemoryBarrierWithGroupSync();
    uint2 t = uint2(i % 8, i / 8);
    float2 r = float2(0.0, 1.0);
    [unroll] for (uint y = 0; y < 3; y++)
    [unroll] for (uint x = 0; x < 3; x++)
    {
        float2 b = blocks[(t.y + y) * 10 + t.x + x];
        r = float2(max(r.x, b.x), min(r.y, b.y));
    }
    range_out.Store(group.xy * 8 + t, r);
}
