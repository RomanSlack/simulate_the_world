// Test kernels for the rock face (tests/rockface_gpu.rs). rockface_check_main steps from a point
// towards the block edge rf_cell reports. rockface_far_main draws a wall at one footprint, or as
// the mean of finer ones.

#include "procgen.slang"

[[vk::binding(0, 0)]] StructuredBuffer<float4> pts;   // xyz lattice point (2^-8 m units), w log2 cell size
[[vk::binding(1, 0)]] RWStructuredBuffer<float4> res; // edge distance here and after a step towards the edge (m)

OctaveSeed3 qz_seed(uint slot)
{
    OctaveSeed3 o;
    o.s = uint3(slot);
    o.off = uint3(slot);
    return o;
}

#include "quartzite.slang"
#include "joints.slang"
#include "rockface.slang"

[shader("compute")]
[numthreads(64, 1, 1)]
void rockface_check_main(uint3 id : SV_DispatchThreadID)
{
    uint count, stride;
    pts.GetDimensions(count, stride);
    if (id.x >= count)
        return;
    float4 a = pts[id.x];
    uint w = uint(a.w);
    LatticePoint3 q;
    q.p = int3(floor(a.xyz));
    q.sub = a.xyz - floor(a.xyz);
    // the joint frame is the axes here; the surface is any plane, so take one per point
    float3x3 N = float3x3(float3(1.0, 0.0, 0.0), float3(0.0, 1.0, 0.0), float3(0.0, 0.0, 1.0));
    float3 n = normalize(float3(pcg3d(id.xxx) >> 8u) / 8388608.0 - 1.0);
    RfCell c = rf_cell(q, 0.0, uint3(w), 7u, 0.64, N, n);
    float move = 0.25 * c.d;
    RfCell t = rf_cell(q, c.dir * move * 256.0, uint3(w), 7u, 0.64, N, n);

    res[id.x] = float4(c.d, t.d, 0.0, 0.0);
}

static const float3 WALL = float3(0.0, -0.8, 0.6);

float3 wall_refl(float3 m, float fp, bool net) // luminance of the reflectance, sun share, green / red
{
    QzIn i = (QzIn)0;
    float3 u = m * 256.0;
    i.q.p = int3(floor(u));
    i.q.sub = u - floor(u);
    i.tune = float4(0.14, 0.2, 1.0, 1.0);
    i.fp = fp;
    i.p = -1000.0 * normalize(float3(0.2, -0.9, 0.3));
    i.n_geo = WALL;
    i.up = float3(0.0, 0.0, 1.0);
    i.sun = normalize(float3(0.6, -0.5, 0.62));
    float3x3 N = float3x3(float3(1.0, 0.0, 0.0), float3(0.0, 1.0, 0.0), float3(0.0, 0.0, 1.0));
    RfOut r = rock_face(i, i.q, N, 2u, false, 0.0, false, net);
    return float3(dot(r.refl, float3(0.2126, 0.7152, 0.0722)), r.sun, r.refl.g / r.refl.r);
}

// pts: metres along the wall's strike and dip, footprint (m), samples per side (negative: with the
// joint network)
[shader("compute")]
[numthreads(8, 1, 1)]
void rockface_far_main(uint3 id : SV_DispatchThreadID)
{
    uint count, stride;
    pts.GetDimensions(count, stride);
    if (id.x >= count)
        return;
    float4 a = pts[id.x];
    uint n = uint(abs(a.w));
    float3 sum = 0.0;
    float3 dip = float3(0.0, 0.6, 0.8);
    for (uint k = 0u; k < n * n; ++k)
    {
        float2 o = (float2(k % n, k / n) + 0.5) / float(n) - 0.5;
        sum += wall_refl(float3(1.0, 0.0, 0.0) * (a.x + o.x * a.z) + dip * (a.y + o.y * a.z), a.z / float(n), a.w < 0.0);
    }
    res[id.x] = float4(sum / float(n * n), 0.0);
}
