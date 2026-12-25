// Test kernel of joints.slang (tests/joints_gpu.rs): evaluates jn_eval at listed points.
#include "procgen.slang"
#include "joints.slang"

struct Q { int4 p; float4 sub_fp; float4 n; float4 fall; float4 bend; float4 wiggle; float4 pinch; float4 sun; float4 skew; };
struct A { float4 hg; float4 gats; float4 as; uint4 id0; uint4 id1; };
struct Frame { float4 n0; float4 n1; float4 n2; uint4 count; };

[[vk::binding(0, 0)]] StructuredBuffer<Q> qs;
[[vk::binding(1, 0)]] RWStructuredBuffer<A> as_;
[[vk::binding(2, 0)]] ConstantBuffer<Frame> F;

[shader("compute")]
[numthreads(64, 1, 1)]
void joints_check_main(uint3 id : SV_DispatchThreadID)
{
    if (id.x >= F.count.x) return;
    Q q = qs[id.x];
    JnIn i;
    i.q.p = q.p.xyz;
    i.q.sub = q.sub_fp.xyz;
    i.N = float3x3(F.n0.xyz, F.n1.xyz, F.n2.xyz);
    i.n = q.n.xyz;
    i.fall = q.fall.xyz;
    i.fp = q.sub_fp.w;
    i.bend = q.bend;
    i.wiggle = q.wiggle;
    i.pinch = q.pinch;
    i.sun = q.sun.xyz;
    i.skew = q.skew.xyz; i.x = float4(0.14, 0.2, 1.0, 1.0); i.step = JN_STEP; i.big = 1.0; i.gr = 1.0;
    i.levels = 6u;
    i.seed = F.count.y;
    JnOut o = jn_eval(i);
    A a;
    a.hg = float4(o.height, o.grad);
    a.gats = float4(o.gap, o.ao, o.tone, o.stain);
    a.as = float4(o.act, o.sigma2, o.sun, min(min(o.near[0], o.near[1]), min(o.near[2], o.near[3])));
    a.id0 = uint4(o.id[0], o.id[1], o.id[2], o.id[3]);
    a.id1 = uint4(o.id[4], o.id[5], 0u, 0u);
    as_[id.x] = a;
}
