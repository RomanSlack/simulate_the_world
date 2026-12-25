// stw-ground-litter in the surface resolve: lays the litter over the ground and lights it as the
// resolve lights soil. Included by apps/stw/shaders/app.slang after `rp`, `slope_sky`,
// `sky_term_factor`, `sun_height_k`, `grass_surface` and `substrate_sampler`. `litter_view.anchor.w` 0 = off.

#include "litter_field.slang"

[[vk::binding(45, 0)]] ConstantBuffer<LitterView> litter_view;
[[vk::binding(46, 0)]] Texture2DArray<float4> litter_field;

// `terrain`: the lit ground so far, `share`: how much of the pixel is open ground, `shade`: light left
// beside far trees, `rock`: how
// much of that is rock, `bare`: snow-free share, `snow`: the snow already added.
float3 litter_ground(int2 px, float3 p, float3 ns, float foot_m, float share, float shade, float access, float sunlight, float rock, float3 terrain, float bare, float3 snow)
{
    if (share * (1.0 - rock) <= 0.0) // grass, trees or rock hide all of it
        return terrain;
    float3 up = normalize(rp.camera.xyz + p);
    LitterAt o = litter_at(litter_view, litter_field, substrate_sampler, p, ns, up, foot_m);
    // herbs of the grass pass stand above fallen leaves; dense conifers have next to none
    float herbs = litter_view.basis_u.w * o.leafy * saturate(grass_surface.Load(int3(px, 0)).a);
    float c = o.cover * share * (1.0 - rock) * (1.0 - herbs);
    if (c <= 0.0)
        return terrain;
    float3 sky = slope_sky(o.n, up) * access * access * sky_term_factor(px, dot(ns, up), o.rho);
    float3 direct = saturate(dot(o.n, rp.sun.xyz)) * rp.sun_w.rgb * sun_height_k(p) * (rp.scale.w > 0.5 ? sunlight : 1.0);
    return lerp(terrain, bare * shade * o.rho * (sky + direct) + snow, c);
}
