// The real scree.slang as a CPU kernel for stones.py.
#include "scree.slang"
struct In { int4 q; float4 n; };  // q.w: cover x 1000; n.w fp
struct Out { float4 face; float4 k; }; // face, tilt; gain on terrain's shade, tone
StructuredBuffer<In> ins;
RWStructuredBuffer<Out> outs;
[shader("compute")]
[numthreads(64, 1, 1)]
void scree_main(uint3 id : SV_DispatchThreadID)
{
    In s = ins[id.x];
    float3 n = s.n.xyz;
    Rough r = stones_on(s.q.xyz, 0.5, n, float(s.q.w) * 0.001, s.n.w);
    float3 m = r.tilt > 0.0 ? normalize(lerp(n, r.face, r.tilt)) : n;
    Out o;
    o.face = float4(m, r.tilt);
    // what the resolve makes of it: albedo x tone x (its own light at m); both draws share m
    o.k = float4(r.tone * light(m) / max(light(n), 1e-3), r.tone);
    outs[id.x] = o;
}
