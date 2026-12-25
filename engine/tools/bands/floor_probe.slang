// The shipped floor between the plants, called as is on the CPU (tools/bands/chain.sh).
#include "procgen.slang"
float hashf(uint s) { return float(s >> 8u) * (1.0 / 16777216.0); }
uint4 hash4(uint a, uint b, uint c, uint d) { return pcg4d(uint4(a, b, c, d)); }
#include "../../layers/ground-litter/shaders/steppe_floor.slang"
#include "../../layers/ground-litter/shaders/forest_floor.slang"

[[vk::binding(0, 0)]] StructuredBuffer<float4> pin;    // u (finest units), footprint (units), thatch; origin xy, kind, 0
[[vk::binding(1, 0)]] RWStructuredBuffer<float4> pout; // rho, open; slope, 0, 0

[shader("compute")]
[numthreads(1, 1, 1)]
void main(uint3 id : SV_DispatchThreadID)
{
    uint i = id.x;
    float4 a = pin[2u * i], b = pin[2u * i + 1u];
    uint2 origin = uint2(asuint(b.x), asuint(b.y));
    SteppeFloor s;
    if (b.z < .5) s = steppe_floor(a.xy, origin, a.z, float3(.245, .180, .120), a.w, float2(.8, .5));
    else s = forest_floor(a.xy, origin, a.z);
    pout[2u * i] = float4(s.rho, s.open);
    pout[2u * i + 1u] = float4(s.slope, 0.0, 0.0);
}
