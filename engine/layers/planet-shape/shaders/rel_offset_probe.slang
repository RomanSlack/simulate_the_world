// Probe for planet-shape-0004: evaluates planet_shape.rel_offset for N samples
// on the GPU and writes the results to a storage buffer for readback.
import planet_shape;

struct OffsetSample
{
    int dI;
    int dJ;
    float2 sub;  // sub-unit offset, finest units
    float h_rel; // metres
    uint anchor; // index into `anchors`
    uint2 pad;
};

struct ProbeParams
{
    uint count;
    uint pad0;
    uint pad1;
    uint pad2;
};

[[vk::binding(0, 0)]] StructuredBuffer<AnchorGpu> anchors;
[[vk::binding(1, 0)]] StructuredBuffer<OffsetSample> samples;
[[vk::binding(2, 0)]] RWStructuredBuffer<float4> results;
[[vk::binding(3, 0)]] ConstantBuffer<ProbeParams> params;

[shader("compute")]
[numthreads(64, 1, 1)]
void cs_main(uint3 tid : SV_DispatchThreadID)
{
    uint i = tid.x;
    if (i >= params.count)
        return;
    OffsetSample s = samples[i];
    results[i] = float4(rel_offset(anchors[s.anchor], s.dI, s.dJ, s.sub, s.h_rel), 0.0);
}
