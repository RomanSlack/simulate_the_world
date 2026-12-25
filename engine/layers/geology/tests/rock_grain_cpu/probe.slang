// shaders/rock_grain.slang itself, compiled to C++ and run on the CPU (run.sh, src/rock_grain.rs
// `shader_agrees`).
#include "procgen.slang"
// quartzite.slang asks for the octave seeds; rock_grain draws none
OctaveSeed3 qz_seed(uint slot) { OctaveSeed3 s; s.s = 0u; s.off = 0u; return s; }
#include "quartzite.slang"
#include "rock_grain.slang"

[[vk::binding(0, 0)]] StructuredBuffer<int4> place;    // lattice point (2^-8 m), lithology
[[vk::binding(1, 0)]] StructuredBuffer<float4> rest;   // fraction, footprint
[[vk::binding(2, 0)]] RWStructuredBuffer<float4> found; // two per place

[shader("compute")]
[numthreads(1, 1, 1)]
void probe(uint3 id : SV_DispatchThreadID)
{
    LatticePoint3 q;
    q.p = place[id.x].xyz;
    q.sub = rest[id.x].xyz;
    RockGrain g = rock_grain(q, rest[id.x].w, uint(place[id.x].w));
    found[2u * id.x] = float4(g.tone, g.lobe2);
    found[2u * id.x + 1u] = float4(g.grad, 0.0);
}
