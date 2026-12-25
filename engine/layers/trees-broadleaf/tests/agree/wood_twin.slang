// tree_vs and bark_fs of broadleaf.slang as they are written, as CPU kernels (tests/agree.rs).
static float3 g_dx, g_dy;
static float2 g_fw;
float ddx_(float x) { return 0.0; }
float ddy_(float x) { return 0.0; }
float3 ddx_(float3 x) { return g_dx; }
float3 ddy_(float3 x) { return g_dy; }
float2 fwidth_(float2 x) { return g_fw; }
#define ddx ddx_
#define ddy ddy_
#define fwidth fwidth_
#include "../../shaders/broadleaf.slang"

struct Vert { float4 pos; float4 nrm; float4 uv_meta; };
struct Job { float4 ipos; float2 irot; uint seed; uint arch; };
struct Corner { float4 wp; float4 n; float4 lp; float4 uv; float4 rot; };
struct Frag { Corner c; float4 dx; float4 dy; uint4 id; };
[[vk::binding(3, 0)]] StructuredBuffer<Vert> verts;
[[vk::binding(4, 0)]] StructuredBuffer<Job> jobs;
[[vk::binding(5, 0)]] RWStructuredBuffer<Corner> corners;
[[vk::binding(6, 0)]] StructuredBuffer<Frag> frags;
[[vk::binding(7, 0)]] RWStructuredBuffer<float4> shades;

[shader("compute")]
[numthreads(1, 1, 1)]
void wood_v(uint3 id : SV_DispatchThreadID)
{
    Job j = jobs[id.y];
    Vert q = verts[id.x];
    VIn i;
    i.pos = q.pos.xyz;
    i.nrm = q.nrm.xyz;
    i.uv = q.uv_meta.xy;
    i.meta = asuint(q.uv_meta.z);
    i.ipos = j.ipos;
    i.irot = j.irot;
    i.iseed = j.seed;
    i.iarch = j.arch;
    VOut o = tree_vs(i);
    Corner c;
    c.wp = float4(o.wp, 1.0);
    c.n = float4(o.n, 0.0);
    c.lp = float4(o.lp, 0.0);
    c.uv = float4(o.uv, 0.0, 0.0);
    c.rot = float4(o.rot, 0.0);
    corners[id.z] = c;
}

[shader("compute")]
[numthreads(1, 1, 1)]
void wood_f(uint3 id : SV_DispatchThreadID)
{
    Frag f = frags[id.x];
    g_dx = f.dx.xyz;
    g_dy = f.dy.xyz;
    g_fw = f.c.uv.zw;
    Job j = jobs[f.id.x];
    VOut i;
    i.pos = float4(0.0, 0.0, 0.5, 1.0);
    i.wp = f.c.wp.xyz;
    i.n = f.c.n.xyz;
    i.lp = f.c.lp.xyz;
    i.uv = f.c.uv.xy;
    i.meta = f.id.y;
    i.seed = j.seed;
    i.arch = j.arch;
    i.scale = j.ipos.w;
    i.rot = f.c.rot.xyz;
    i.motion = float2(0.0, 0.0);
    shades[id.x] = bark_fs(i).shade;
}
