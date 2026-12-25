// Test kernel (tests/crust.rs): crust.slang on given points.

#include "procgen.slang"
#include "include/crust.slang"

struct CrustPoint { int4 p; float4 sub; float4 n; float4 up; float4 site; float4 x; }; // site: host, high, damp, age; sub.w: fp; x: lush

[[vk::binding(0, 0)]] StructuredBuffer<CrustPoint> pts;
[[vk::binding(1, 0)]] RWStructuredBuffer<float4> res; // colour and streak value; tilt; mean

[shader("compute")]
[numthreads(64, 1, 1)]
void crust_probe_main(uint3 id : SV_DispatchThreadID)
{
    uint count, stride;
    pts.GetDimensions(count, stride);
    if (id.x >= count)
        return;
    CrustPoint a = pts[id.x];
    LatticePoint3 q;
    q.p = a.p.xyz;
    q.sub = a.sub.xyz;
    CrustSite s = crust_site(uint(a.site.x), a.n.xyz, a.up.xyz, a.site.y, a.site.z, a.site.w);
    float run = crust_run(q, a.sub.w);
    float3 tilt = 0.0;
    float3 bare = float3(0.38, 0.28, 0.22);
    float3 c = crust(bare, tilt, s, q, a.n.xyz, a.sub.w, a.x.x, run);
    res[3u * id.x] = float4(c, run);
    res[3u * id.x + 1u] = float4(tilt, 0.0);
    res[3u * id.x + 2u] = float4(crust_mean(s, bare), 0.0);
}
