// The real stone and cliff shading (talus.slang, rockface.slang, rock_unmix.slang) as a CPU
// kernel for stones.py: no second copy of the formulas that could differ.
#include "procgen.slang"
StructuredBuffer<uint4> qz_seeds;
OctaveSeed3 qz_seed(uint slot)
{
    OctaveSeed3 o;
    o.s = qz_seeds[2u * slot].xyz;
    o.off = qz_seeds[2u * slot + 1u].xyz;
    return o;
}
#include "quartzite.slang"
#include "rockface.slang"
#include "talus.slang"

struct In { int4 q; float4 n; float4 eye; float4 sun; float4 tint; float4 more; }; // n.w fp; eye.w edge; more: lith, stone
struct Out { float4 refl; float4 n; float4 grey; }; // refl.w sun share; grey: talus.slang's colour, w past
StructuredBuffer<In> ins;
RWStructuredBuffer<Out> outs;

[shader("compute")]
[numthreads(64, 1, 1)]
void face_main(uint3 id : SV_DispatchThreadID)
{
    In s = ins[id.x];
    uint lith = uint(s.more.x);
    bool stone = s.more.y > 0.5;
    TalusOut t;
    t.pos = 0.0;
    t.n = s.n.xyz;
    t.tint = s.tint;
    t.edge = s.eye.w;
    t.lith = lith;
    TalusPixel g = fs_talus(t);
    QzIn i = (QzIn)0;
    i.q.p = s.q.xyz;
    i.q.sub = 0.5;
    i.fp = s.n.w;
    i.p = -s.eye.xyz * 100.0;
    i.n_geo = s.n.xyz;
    i.up = float3(0.0, 0.0, 1.0);
    i.sun = s.sun.xyz;
    float dip = 0.92; // 52.7 deg
    float3 bed = float3(0.0, sin(dip), cos(dip));
    float3 strike = normalize(cross(i.up, bed));
    float3x3 N = float3x3(strike, cross(bed, strike), bed);
    LatticePoint3 qj;
    float3 u = mul(N, float3(s.q.xyz));
    qj.p = int3(floor(u));
    qj.sub = u - floor(u);
    float past = round(g.color.a * 255.0) / 255.0;
    RfOut r = rock_face(i, qj, N, lith, stone, stone ? past : 0.0);
    Out o;
    o.refl = float4(clamp(r.refl, 0.05, 4.0), r.sun);
    o.n = float4(r.n, 0.0);
    o.grey = float4(g.color.rgb, past);
    outs[id.x] = o;
}
