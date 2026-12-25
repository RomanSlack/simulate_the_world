// Include-only. One rule for who supplies the sun and the ambient light of a pixel, so that no
// shadow and no bounce counts twice and none is missed (docs/research/rivals-light-2026-12-25.md).
// tests/light_shares.rs runs this text on the CPU.
//
// 1. Different things in the way of one ray (cloud, ridge, block, crown): multiply.
// 2. One thing held by two systems that hand over: blend the two answers with weights that sum
//    to 1. Never multiply two answers that were faded to 1 first: halfway each lets half through.
// 3. One thing in two systems at full weight: the darker answer, not the product.
// 4. Ambient light goes by direction: every direction is open sky, or land, once.

// Share of the trees' sun map at a point (map clip xy). The near rays (ADR 0163) and the fine map
// (ADR 0135) live inside it; the rings or the long field (ADR 0170), the stand's traced trees and
// a leaf's own crown path have the rest.
float sun_map_share(float2 q)
{
    return 1.0 - smoothstep(0.84, 0.998, max(abs(q.x), abs(q.y)));
}

// Place of camera-relative p (ECEF) in that map, for shaders without its matrix; sun: ECEF. Twin of
// sun_matrix in trees-broadleaf/src/pass.rs, but for its snap of half a texel (12 cm).
float2 sun_map_place(float3 p, float3 sun)
{
    float3 right = normalize(cross(sun, abs(sun.z) < 0.95 ? float3(0.0, 0.0, 1.0) : float3(0.0, 1.0, 0.0)));
    return float2(dot(p, right), dot(p, cross(sun, right))) / 256.0;
}

// Undoes a fade to 1: the map's own answer from 1 - share x hidden.
float unfaded(float seen, float share)
{
    return saturate(1.0 - (1.0 - seen) / max(share, 1e-3));
}

// Sun left past the plants.
// map: the sun map, not faded. rays: the trees taken out of the map and traced (1 without).
// far: the broadleaves from the rings or from the long field, never both. stand: the mapped
// conifers, which fade in from 180 to 250 m while their instances leave the map at 300 to 420 m.
float sun_past_plants(float share, float map, float rays, float far, float stand)
{
    return lerp(far * stand, min(map * rays, stand), share);
}

// Light on a face from everything but the sun's disc.
// dome: sky on the open face, nothing from under the horizon. plain: lit ground on the open face.
// v, v0: sky seen, and seen by the open face. rim: radiance of the land over the horizon, over the
// sky's. land: the probes' light (ADR 0171), which holds all land; on: their weight.
float3 light_around(float3 dome, float3 plain, float v, float v0, float3 rim, float3 land, float on)
{
    float3 guess = dome * (max(v0 - v, 0.0) / v0) * rim + plain;
    return dome * min(v / v0, 1.25) + lerp(guess, land, on);
}
