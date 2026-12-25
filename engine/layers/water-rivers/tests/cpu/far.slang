// fs_rivers as a plain function for tests/far.rs, which compiles this file to C++ and runs it
// without a GPU. `rivers_gen.slang` is the shipped rivers.slang, copied by the test with
// `discard` as a zero return, without falls.slang, and with XC_TAP before its last return.
static float4 xc_tap;
#define XC_TAP xc_tap = float4(s.coverage, aer, sv, (1.0 - s.coverage) * wet);
#include "rivers_gen.slang"

RWStructuredBuffer<float4> res; // 2 per sample: (premultiplied rgb, alpha), xc_tap

[shader("compute")]
[numthreads(1, 1, 1)]
void far_main(uint3 id : SV_DispatchThreadID)
{
    VsOut v;
    v.pos = float4(0.5, 0.5, 0.0, 1.0);
    xc_tap = 0.0;
    res[2u * id.x] = fs_rivers(v);
    res[2u * id.x + 1u] = xc_tap;
}
