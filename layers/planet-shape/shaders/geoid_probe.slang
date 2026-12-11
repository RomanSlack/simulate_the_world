// Probe for planet-shape-0005: evaluates planet_shape.geoid_n_gpu at N unit
// normals and writes N (metres) to a storage buffer for readback.
import planet_shape;

struct ProbeParams
{
    uint count;
    uint pad0;
    uint pad1;
    uint pad2;
};

[[vk::binding(0, 0)]] StructuredBuffer<float4> normals;
[[vk::binding(1, 0)]] Texture2D<uint> grid;
[[vk::binding(2, 0)]] ConstantBuffer<GeoidGpu> geoid;
[[vk::binding(3, 0)]] RWStructuredBuffer<float> results;
[[vk::binding(4, 0)]] ConstantBuffer<ProbeParams> params;

[shader("compute")]
[numthreads(64, 1, 1)]
void cs_main(uint3 tid : SV_DispatchThreadID)
{
    uint i = tid.x;
    if (i >= params.count)
        return;
    results[i] = geoid_n_gpu(grid, geoid, normals[i].xyz);
}
