// Entry point of tests/contract.rs: calls the shared wind and plant motion as the plant shaders
// do. Compiled to C++ and run on the CPU, so the test reads the shader itself, not a copy.
#include "../../../plant-motion/shaders/sway.slang"

struct Query
{
    uint op, frame, prev, conifer;
    float4 a, b, c;
};
StructuredBuffer<float4> rows;
StructuredBuffer<Query> queries;
RWStructuredBuffer<float4> results;

[shader("compute")]
[numthreads(1, 1, 1)]
void probe(uint3 id : SV_DispatchThreadID)
{
    Query q = queries[id.x];
    float4 w[WIND_ROWS];
    for (uint i = 0u; i < WIND_ROWS; i++)
        w[i] = rows[q.frame * WIND_ROWS + i];
    float4 r = float4(0.0, 0.0, 0.0, 0.0);
    if (q.op == 0u) r.xy = wind_velocity(w, q.a.xyz, q.prev, q.a.w);
    if (q.op == 1u) r = wind_pair(w, q.a.xyz, q.a.w);
    if (q.op == 2u) r.xyz = tree_sway(w, q.prev, q.a.xyz, q.b.xyz, q.b.w, q.c, q.conifer != 0u);
    if (q.op == 3u)
    {
        // As the tree passes call it: both frames from one wind_pair.
        float4 air = wind_pair(w, q.a.xyz, q.conifer != 0u ? 0.9 : 1.2);
        r.xyz = tree_sway_in(w, q.prev, q.prev == 0u ? air.xy : air.zw, q.b.xyz, q.b.w, q.c, q.conifer != 0u);
    }
    if (q.op == 4u) r.xy = wind_beat(w, q.prev, q.a.x, q.a.y);
    if (q.op == 5u) r.xy = object_motion(float4x4(w[0], w[1], w[2], w[3]), q.a.xyz, q.b.xyz);
    if (q.op == 6u) r.x = honami(q.a.xy, q.a.z);
    if (q.op == 8u) r.xy = float2(wind_exposure(w, q.a.xyz), wind_drawn(w, q.a.xyz));
    if (q.op == 7u) r.xy = wind_eddy(wind_lattice(w, 0u, q.prev, 0.0), q.a.xy, q.prev);
    results[id.x] = r;
}
