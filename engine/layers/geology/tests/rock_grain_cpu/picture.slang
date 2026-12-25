// rock_face itself on a flat wall seen square on, for a look at the grains (picture.sh).
#include "procgen.slang"
OctaveSeed3 qz_seed(uint slot) { OctaveSeed3 s; s.s = pcg3d(uint3(slot, 7u, 1u)); s.off = pcg3d(uint3(slot, 7u, 2u)); return s; }
#include "quartzite.slang"
#include "rockface.slang"

[[vk::binding(0, 0)]] StructuredBuffer<float4> view;    // footprint (m), lithology, width, switches (QZ_OFF_*)
[[vk::binding(1, 0)]] RWStructuredBuffer<float4> found; // shaded reflectance over the mean

[shader("compute")]
[numthreads(1, 1, 1)]
void picture(uint3 id : SV_DispatchThreadID)
{
    float4 v = view[0];
    float2 at = float2(id.x % uint(v.z), id.x / uint(v.z)) * v.x * 256.0;
    const float3 n = normalize(float3(0.36, 0.48, 0.80));
    const float3 a = normalize(cross(float3(0.0, 0.0, 1.0), n)), b = cross(a, n);
    float3 u = a * at.x + b * at.y;
    QzIn i = (QzIn)0;
    i.q.p = int3(-458930000, -1154092000, 1057535000) + int3(floor(u));
    i.q.sub = u - floor(u);
    i.fp = v.x;
    i.p = -n * (v.x / 1.07e-3);
    i.n_geo = n;
    i.up = float3(0.0, 0.0, 1.0);
    i.sun = normalize(n + 1.1 * a - 0.6 * b);
    i.off = uint(v.w);
    uint lith = uint(v.y);
    RfOut r = rock_face(i, i.q, float3x3(1, 0, 0, 0, 1, 0, 0, 0, 1), lith, false, 0.0);
    float light = 0.8 * max(dot(r.n, i.sun), 0.0) / dot(n, i.sun) * r.sun + 0.2 * (0.6 + 0.4 * r.n.z);
    found[id.x] = float4(r.refl * rf_palette(lith).mean * light, 1.0);
}
