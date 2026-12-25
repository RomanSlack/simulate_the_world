// stw-ground-litter in the surface resolve: lays the litter over the ground and lights it as the
// resolve lights soil. Included by apps/stw/shaders/app.slang after `rp`, `slope_sky`,
// `sky_term_factor`, `sun_height_k`, `grass_surface` and `substrate_sampler`. `litter_view.anchor.w` 0 = off.

#include "litter_field.slang"

[[vk::binding(45, 0)]] ConstantBuffer<LitterView> litter_view;
[[vk::binding(46, 0)]] Texture2DArray<float4> litter_field;

// Share of the ground under `p` that the litter of closed stands hides: conifer needles, oak and
// maple leaves (aspen lets light through and stands over herbs). Little grows on such ground, so
// the resolve takes the shrub field and the stand's painted ground away by it.
float litter_needles(float3 p)
{
    if (litter_view.anchor.w <= 0.5)
        return 0.0;
    float3 rel = p - litter_view.anchor.xyz;
    float2 l = float2(dot(rel, litter_view.basis_e.xyz), dot(rel, litter_view.basis_n.xyz));
    float2 f = float2(dot(litter_view.l2f.xy, l), dot(litter_view.l2f.zw, l));
    float2 uv = (f - float2(litter_view.window.zw)) / (float(1 << litter_view.window.y) * float(litter_view.window.x));
    float2 e = saturate(min(uv, 1.0 - uv) * 16.0);
    float2 cov = litter_field.SampleLevel(substrate_sampler, float3(uv, 0.0), 0.0).rg;
    int2 t = clamp(int2(uv * float(litter_view.window.x)), int2(0), int2(litter_view.window.x - 1));
    uint form = uint(litter_field.Load(int4(t, 2, 0)).a * 255.0 + 0.5) >> 5u; // shed.rs Form
    // Where half the ground is needles the brush is gone altogether.
    return e.x * e.y * smoothstep(0.03, 0.50, cov.x + (form == 2u || form == 3u ? 0.6 : 0.1) * cov.y);
}

// `terrain`: the lit ground so far, `share`: how much of the pixel is open ground, `shade`: light left
// beside far trees, `rock`: how
// much of that is rock, `bare`: snow-free share, `snow`: the snow already added.
float3 litter_ground(int2 px, float3 p, float3 ns, float foot_m, float share, float shade, float access, float sunlight, float rock, float3 terrain, float bare, float3 snow)
{
    float3 up = normalize(rp.camera.xyz + p);
    float needles = litter_needles(p);
    LitterAt o = litter_at(litter_view, litter_field, substrate_sampler, p, ns, up, foot_m);
    // herbs of the grass pass stand above fallen leaves; dense conifers have next to none
    float herbs = litter_view.basis_u.w * o.leafy * saturate(grass_surface.Load(int3(px, 0)).a);
    float c = o.cover * share * (1.0 - rock) * (1.0 - herbs);
    if (c <= 0.0)
        return terrain;
    // The crowns that shed the needles stand over them: they hide most of the sky, and what
    // shows between the needles is their humus, not the open ground's plants.
    access *= sqrt(1.0 - 0.62 * needles);
    float3 sky = slope_sky(o.n, up) * access * access * sky_term_factor(px, dot(ns, up), o.rho);
    float3 direct = saturate(dot(o.n, rp.sun.xyz)) * rp.sun_w.rgb * sun_height_k(p) * (rp.scale.w > 0.5 ? sunlight : 1.0);
    float3 humus = bare * shade * float3(0.055, 0.037, 0.023) * (sky + direct) + snow;
    terrain = lerp(terrain, humus, needles * share * (1.0 - rock));
    return lerp(terrain, bare * shade * o.rho * (sky + direct) + snow, c);
}
