// The shipped rock face, called as is on the CPU (chain.sh): a plain quartzite slope of 45 degrees.
#include "procgen.slang"
OctaveSeed3 qz_seed(uint slot)
{
    uint4 h = pcg4d(uint4(slot, 0x51edu, 7u, 11u)), g = pcg4d(h);
    OctaveSeed3 r;
    r.s = h.xyz;
    r.off = int3(g.xyz);
    return r;
}
#include "../../layers/materials/shaders/include/quartzite.slang"
#include "../../layers/geology/shaders/rockface.slang"

[[vk::binding(0, 0)]] StructuredBuffer<float4> pin;    // u, v on the slope (m), footprint (m); origin xy (bits), kind
[[vk::binding(1, 0)]] RWStructuredBuffer<float4> pout; // rgb, sun share; slope across and down, 0, 0

[shader("compute")]
[numthreads(1, 1, 1)]
void main(uint3 id : SV_DispatchThreadID)
{
    uint i = id.x;
    float4 a = pin[2u * i], b = pin[2u * i + 1u];
    float3 n = normalize(float3(0.0, -1.0, 1.0)), across = float3(1.0, 0.0, 0.0), down = normalize(float3(0.0, -1.0, -1.0));
    float3 p = (a.x * across + a.y * down) * 256.0;
    QzIn q;
    q.q.p = int3(asuint(b.x) & 0xffffffu, asuint(b.y) & 0xffffffu, 5000000) + int3(floor(p));
    q.q.sub = frac(p);
    q.q_streak = q.q; q.q_drip = q.q;
    q.bed = 0.0; q.ja = 0.0; q.jb = 0.0;
    float3x3 N = float3x3(normalize(float3(.8, .5, .2)), normalize(cross(float3(.8, .5, .2), float3(0.0, .3, 1.0))), float3(0.0, 0.0, 0.0));
    N[2] = cross(N[0], N[1]);
    q.n_bed = N[2]; q.n_ja = N[0]; q.n_jb = N[1];
    q.fp = a.z;
    q.p = -10.0 * n;
    q.n_geo = n;
    q.up = float3(0.0, 0.0, 1.0);
    q.sun = normalize(n + .85 * across + .53 * down); // the sun of chain.cpp
    q.sun_l = 1.0; q.sky_l = .3; q.pkg_on = 1.0; q.off = 0u;
    LatticePoint3 qj = q.q; // the same place in the joints' own axes
    float3 pj = mul(N, p);
    qj.p = int3(asuint(b.y) & 0xffffffu, asuint(b.x) & 0xffffffu, 7000000) + int3(floor(pj));
    qj.sub = frac(pj);
    RfOut o = rock_face(q, qj, N, 2u, false, 0.0);
    float c = max(dot(o.n, n), .05);
    pout[2u * i] = float4(o.refl, o.sun);
    pout[2u * i + 1u] = float4(-dot(o.n, across) / c, -dot(o.n, down) / c, 0.0, 0.0);
}
