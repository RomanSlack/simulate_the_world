// Entry point of tests/rock_band.rs: the rock face on the CPU (slangc -target cpp).
#include "procgen.slang"

OctaveSeed3 qz_seed(uint slot)
{
    OctaveSeed3 o;
    o.s = uint3(slot * 0x9e3779b9u, slot * 0x85ebca6bu + 7u, slot * 0xc2b2ae35u + 3u);
    o.off = uint3(slot * 0x27d4eb2fu, slot * 0x165667b1u, slot);
    return o;
}

#include "quartzite.slang"
#include "rockface.slang"

[[vk::binding(0, 0)]] StructuredBuffer<float4> pts;   // metres along strike and dip, footprint (m), 1 for a loose stone + 2 x (lithology - 2) + QzIn.off
[[vk::binding(1, 0)]] RWStructuredBuffer<float4> res; // slope along strike and dip against the face, luminance, green / red

[shader("compute")]
[numthreads(1, 1, 1)]
void rock_band(uint3 id : SV_DispatchThreadID)
{
    float4 a = pts[id.x];
    float3 n = float3(0.0, -0.8, 0.6), dip = float3(0.0, 0.6, 0.8);
    float3 u = (float3(1.0, 0.0, 0.0) * a.x + dip * a.y) * 256.0;
    QzIn i = (QzIn)0;
    i.q.p = int3(floor(u));
    i.q.sub = u - floor(u);
    i.fp = a.z;
    i.off = uint(a.w) & 256u;
    i.p = -1000.0 * n;
    i.n_geo = n;
    i.up = float3(0.0, 0.0, 1.0);
    i.sun = normalize(float3(0.6, -0.5, 0.62));
    float3x3 N = float3x3(float3(1.0, 0.0, 0.0), float3(0.0, 1.0, 0.0), float3(0.0, 0.0, 1.0));
    RfOut r = rock_face(i, i.q, N, 2u + ((uint(a.w) >> 1u) & 3u), (uint(a.w) & 1u) != 0u, 0.3);
    res[id.x] = float4(-r.n.x / dot(r.n, n), -dot(r.n, dip) / dot(r.n, n), dot(r.refl, float3(0.2126, 0.7152, 0.0722)), r.refl.g / r.refl.r);
}
