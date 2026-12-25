// stw-ground-litter in the surface resolve: lays the litter over the ground and lights it as the
// resolve lights soil. Included by apps/stw/shaders/app.slang after `rp`, `slope_sky`,
// `sky_term_factor`, `sun_height_k` and `substrate_sampler`. `litter_view.anchor.w` 0 = off.

#include "litter_field.slang"

[[vk::binding(40, 0)]] ConstantBuffer<LitterView> litter_view;
[[vk::binding(41, 0)]] Texture2DArray<float4> litter_field;

// Shares of the ground under `p` that needles (r), leaves (g), twigs (b) hide.
float4 litter_shares(float3 p)
{
    if (litter_view.anchor.w <= 0.5)
        return float4(0.0, 0.0, 0.0, 0.0);
    float3 rel = p - litter_view.anchor.xyz;
    float2 l = float2(dot(rel, litter_view.basis_e.xyz), dot(rel, litter_view.basis_n.xyz));
    float2 f = float2(dot(litter_view.l2f.xy, l), dot(litter_view.l2f.zw, l));
    float2 uv = (f - float2(litter_view.window.zw)) / (float(1 << litter_view.window.y) * float(litter_view.window.x));
    float2 e = saturate(min(uv, 1.0 - uv) * 16.0);
    return e.x * e.y * litter_field.SampleLevel(substrate_sampler, float3(uv, 0.0), 0.0);
}

// Little grows on ground that conifer needles hide, so the resolve takes the shrub field and the
// stand's painted ground away by it.
float litter_needles(float3 p) { return litter_shares(p).r; }
float litter_leaves(float3 p) { return litter_shares(p).g; }

static const float3 THICKET_GLOW = float3(0.016, 0.022, 0.006);

// `terrain`: the lit ground so far, `share`: how much of the pixel is open ground, `shade`: light left
// beside far trees, `thicket`: under the crowns of near oak brush, `rock`: how
// much of that is rock, `bare`: snow-free share, `snow`: the snow already added.
float3 litter_ground(int2 px, float3 p, float3 ns, float foot_m, float share, float shade, float thicket, float access, float sunlight, float rock, float3 terrain, float bare, float3 snow)
{
    float3 up = normalize(rp.camera.xyz + p);
    float needles = litter_needles(p);
    LitterAt o = litter_at(litter_view, litter_field, substrate_sampler, p, ns, up, foot_m);
    float c = o.cover * share * (1.0 - rock);
    if (c <= 0.0)
        return terrain;
    // The crowns that shed the needles stand over them: they hide most of the sky, and what
    // shows between the needles is their humus, not the open ground's plants.
    access *= sqrt(1.0 - 0.62 * needles);
    access *= sqrt(1.0 - 0.75 * thicket);
    float3 sky = slope_sky(o.n, up) * access * access * sky_term_factor(px, dot(ns, up), o.rho);
    float3 direct = saturate(dot(o.n, rp.sun.xyz)) * rp.sun_w.rgb * sun_height_k(p) * (rp.scale.w > 0.5 ? sunlight : 1.0);
    // Sunlight scattered down through the leaves: about 2% of it, green (estimate).
    direct += thicket * THICKET_GLOW * rp.sun_w.rgb * saturate(dot(up, rp.sun.xyz));
    float3 humus = bare * shade * float3(0.055, 0.037, 0.023) * (sky + direct) + snow;
    terrain = lerp(terrain, humus, needles * share * (1.0 - rock));
    return lerp(terrain, bare * shade * o.rho * (sky + direct) + snow, c);
}
