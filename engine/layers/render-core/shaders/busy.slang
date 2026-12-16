// Test workload for the timer and frame graph: each thread runs `iterations` steps of an
// integer hash chain and writes the result, so the GPU is busy for a controllable time.

struct BusyParams
{
    uint iterations;
    uint count; // elements in `data`
    uint seed;
    uint _pad;
};

[[vk::binding(0, 0)]] ConstantBuffer<BusyParams> params;
[[vk::binding(1, 0)]] RWStructuredBuffer<uint> data;

[shader("compute")]
[numthreads(256, 1, 1)]
void main(uint3 id : SV_DispatchThreadID)
{
    if (id.x >= params.count)
        return;
    uint h = data[id.x] ^ params.seed ^ id.x;
    for (uint i = 0; i < params.iterations; i++)
    {
        h ^= h >> 16;
        h *= 0x7feb352du;
        h ^= h >> 15;
        h *= 0x846ca68bu;
    }
    data[id.x] = h;
}
