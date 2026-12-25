// The soil generator (swarm/soil, ADR 0128) as is: height, colour and litter at texel centres.
#include "soil_gen.slang"
[[vk::binding(0, 0)]] StructuredBuffer<int4> pin;      // x, y (finest units), level, soil
[[vk::binding(1, 0)]] StructuredBuffer<Soil> soils;
[[vk::binding(2, 0)]] RWStructuredBuffer<float4> pout; // height, rgb
[shader("compute")]
[numthreads(1, 1, 1)]
void main(uint3 id : SV_DispatchThreadID)
{
    int4 a = pin[id.x];
    Ground g = soil_eval(a.xy, UNIT * float(1 << a.z), soils[a.w], 0x1234u);
    pout[id.x] = float4(g.h, g.rgb);
}
