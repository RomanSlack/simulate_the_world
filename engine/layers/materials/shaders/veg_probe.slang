// Runs include/veg_aggregate.slang on given stands for tests/veg_aggregate.rs (GPU against CPU).
#include "include/veg_aggregate.slang"

struct Case
{
    float4 form;  // radius, half height, centre height, cover
    float4 v;     // to the camera; w: keep
    float4 l;     // to the sun; w: noise
    float4 n;     // normal; w: height for the skyline
};

[[vk::binding(0, 0)]] StructuredBuffer<Case> cases;
[[vk::binding(1, 0)]] RWStructuredBuffer<float4> found; // 4 per case

[shader("compute")]
[numthreads(64, 1, 1)]
void veg_probe_main(uint3 id : SV_DispatchThreadID)
{
    uint count, stride;
    cases.GetDimensions(count, stride);
    if (id.x < count)
    {
        Case c = cases[id.x];
        float3 up = float3(0.0, 0.0, 1.0);
        VegView w = veg_view(c.form.w, c.form.xyz, c.v.xyz, c.l.xyz, c.n.xyz, up);
        float cs = 0.954;
        VegView r = veg_view(c.form.w, c.form.xyz, up, float3(sqrt(1.0 - cs * cs), 0.0, cs), up, up);
        VegMatter m;
        m.ground = float3(0.0, 0.0, 0.0);
        m.crown = float3(0.030, 0.036, 0.016);
        m.leaf = float3(0.010, 0.013, 0.001);
        float3 alb = float3(0.050, 0.046, 0.025);
        m = veg_unshadow(alb, m, r, cs, 0.8, 0.01, 0.6);
        VegPixel p = veg_pixel(w, veg_terms(w, float3(1.0, 0.96, 0.90), float3(0.10, 0.15, 0.24), c.l.xyz, c.n.xyz, up, alb), m);
        found[4u * id.x] = float4(w.gv, w.kg, w.dg, w.crown_lit);
        found[4u * id.x + 1u] = float4(w.kc_dir, w.kc_tr, w.kc_sky, w.area);
        found[4u * id.x + 2u] = float4(p.mean, p.share);
        found[4u * id.x + 3u] = float4(p.lit.g, p.shade.g, veg_lit_share(p.share, c.v.w, c.l.w), veg_skyline(c.form.w, c.form.xyz, c.n.w, 80.0));
    }
}

// l.w evaluations of veg_view per case, for the cost print in tests/veg_aggregate.rs.
[shader("compute")]
[numthreads(64, 1, 1)]
void veg_cost_main(uint3 id : SV_DispatchThreadID)
{
    Case c = cases[id.x & 4095u];
    float acc = 0.0;
    for (int k = 0; k < int(c.l.w); k++)
    {
        VegView w = veg_view(c.form.w + 0.003 * float(k), c.form.xyz, c.v.xyz, c.l.xyz, c.n.xyz, float3(0.0, 0.0, 1.0));
        acc += w.kg + w.dg + w.crown_lit + w.kc_dir + w.kc_tr + w.kc_sky + w.area;
    }
    if (acc < -1.0) // never: keeps the work without the memory traffic
        found[id.x & 4095u] = float4(acc, acc, acc, acc);
}
