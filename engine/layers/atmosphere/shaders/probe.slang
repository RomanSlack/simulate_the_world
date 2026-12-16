// Test kernel: samples the transmittance LUT at given (r, mu) pairs with the shared
// `transmittance_from_lut`, exactly as consuming passes will. Used by `atmosphere.transmittance_err`.

#include "atmosphere.slang"

[[vk::binding(0, 0)]] ConstantBuffer<AtmosphereGpu> atmo;
[[vk::binding(1, 0)]] Texture2D<float4> transmittance_lut;
[[vk::binding(3, 0)]] StructuredBuffer<float2> queries; // (height above ground km, mu)
[[vk::binding(4, 0)]] RWStructuredBuffer<float4> results;

[shader("compute")]
[numthreads(64, 1, 1)]
void probe_transmittance_main(uint3 id : SV_DispatchThreadID)
{
    uint n, stride;
    queries.GetDimensions(n, stride);
    if (id.x >= n)
        return;
    float2 q = queries[id.x];
    results[id.x] = float4(transmittance_from_lut(transmittance_lut, atmo, q.x, q.y), 1.0);
}
