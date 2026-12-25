// The near pass as it is, called from compute entries (the CPU target has no raster stages).
#define discard { FsOut z_; z_.shade = float4(0.0, 0.0, 0.0, 0.0); z_.motion = float2(0.0, 0.0); return z_; }
#define fwidth(x) (4.0)
#include "near.slang"
struct ProbeInst { float4 pos_h; float4 up_r; float4 tint; uint seed; float full; float drawn; float closed; float2 slope; };
[[vk::binding(1, 0)]] StructuredBuffer<ProbeInst> insts;
[[vk::binding(2, 0)]] RWStructuredBuffer<VOut> vout;
[[vk::binding(3, 0)]] RWStructuredBuffer<float4> fout;
[numthreads(1, 1, 1)]
void probe_vs(uint3 id : SV_DispatchThreadID)
{
    ProbeInst s = insts[id.y];
    vout[id.x] = near_vs(id.x, s.pos_h, s.up_r, s.tint, s.seed, s.full, s.drawn, s.closed, s.slope);
}
[numthreads(1, 1, 1)]
void probe_fs(uint3 id : SV_DispatchThreadID) { fout[0] = near_fs(vout[id.x]).shade; }
