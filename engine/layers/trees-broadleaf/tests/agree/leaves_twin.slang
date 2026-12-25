// leaves.slang as it is written, as CPU kernels (tests/agree.rs, slangc -target cpp).
// Screen derivatives come from the caller, per triangle.
static float3 g_dx, g_dy;
float3 ddx_(float3 x) { return g_dx; }
float3 ddy_(float3 x) { return g_dy; }
#define ddx ddx_
#define ddy ddy_
#include "../../shaders/leaves.slang"

struct Job { float4 ipos; float2 irot; uint seed; uint arch; };
struct Corner { float4 wp; float4 n; float4 light; float4 tint; float4 fall_refl; float4 fall_trans; float4 blade_cut; uint4 id; };
struct Frag { Corner c; float4 dx; float4 dy; };
[[vk::binding(4, 0)]] StructuredBuffer<Job> jobs;
[[vk::binding(5, 0)]] RWStructuredBuffer<Corner> corners;
[[vk::binding(6, 0)]] StructuredBuffer<Frag> frags;
[[vk::binding(7, 0)]] RWStructuredBuffer<float4> shades;

// id.x: vertex, id.y: instance
[shader("compute")]
[numthreads(1, 1, 1)]
void leaves_v(uint3 id : SV_DispatchThreadID)
{
    Job j = jobs[id.y];
    VOut o = leaves_vs(id.x, j.ipos, j.irot, j.seed, j.arch);
    Corner c;
    c.wp = float4(o.wp, o.pos.x == 2.0 && o.pos.y == 2.0 ? 0.0 : 1.0);
    c.n = float4(o.n, 0.0);
    c.light = o.light;
    c.tint = float4(o.tint, 0.0);
    c.fall_refl = o.fall_refl;
    c.fall_trans = float4(o.fall_trans, 0.0);
    c.blade_cut = float4(o.blade, o.cut);
    c.id = uint4(o.species, o.twig, 0u, 0u);
    corners[id.z] = c;
}

[shader("compute")]
[numthreads(1, 1, 1)]
void leaves_f(uint3 id : SV_DispatchThreadID)
{
    Frag f = frags[id.x];
    g_dx = f.dx.xyz;
    g_dy = f.dy.xyz;
    VOut i;
    i.pos = float4(0.0, 0.0, 0.5, 1.0);
    i.n = f.c.n.xyz;
    i.wp = f.c.wp.xyz;
    i.blade = f.c.blade_cut.xy;
    i.cut = f.c.blade_cut.zw;
    i.light = f.c.light;
    i.tint = f.c.tint.xyz;
    i.fall_refl = f.c.fall_refl;
    i.fall_trans = f.c.fall_trans.xyz;
    i.species = f.c.id.x;
    i.twig = f.c.id.y;
    i.motion = float2(0.0, 0.0);
    shades[id.x] = leaves_fs(i, true).shade;
}
