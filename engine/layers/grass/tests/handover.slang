// What the eye meets at a hand-over of the grass layer: every drawn element with its corners, so
// that src/handover.rs can look at it from any angle. Same trick as contracts.slang (which this
// file includes): the shader text that draws, turned into C++ by slangc.
#include "contracts.slang"

// Per element 6 values: four corners (anchor east, north, up from the camera; m) with opacity,
// height over the ground, 1 for a wisp and the light share in w, then reflectance and shade.
[shader("compute")]
[numthreads(1, 1, 1)]
void element_probe(uint3 tid : SV_DispatchThreadID)
{
    uint bucket = tid.y, inst = tid.x, blade = tid.z >> 3u, seg = tid.z & 7u;
    uint at = ((tid.y * opt[1] + tid.x) * BUCKET_BLADES[0] * 8u + tid.z) * 6u;
    if (blade >= BUCKET_BLADES[bucket] || seg >= BUCKET_SEGS[bucket]) return;
    Clump c = clumps_ro[bucket * CAPACITY + inst];
    float fp = length(c.pos.xyz) / fr.anchor_rel.w;
    BladeOut a0 = corner(bucket, blade, seg, 0u, 0u, inst), a1 = corner(bucket, blade, seg, 0u, 1u, inst);
    BladeOut b0 = corner(bucket, blade, seg, 1u, 0u, inst), b1 = corner(bucket, blade, seg, 1u, 1u, inst);
    bool cut = a1.leaf.z > .5 || a1.ext.z > 7.5; // cut from a wider strip by the pixel shader
    float2 half_w = float2(abs(a1.ext.x), abs(b1.ext.x));
    float2 k = cut ? float2(1.0) : 1.0 / max(float2(abs(a1.misc.z), abs(b1.misc.z)), 1.0);
    float2 geo = 2.0 * half_w * k;
    float2 cov = float2(covered_width(a1, fp), covered_width(b1, fp));
    if (cov.x + cov.y <= 0.0) return;
    float op = saturate((cov.x + cov.y) / max(geo.x + geo.y, 1e-7));
    float3 am = .5 * (a0.rel + a1.rel), bm = .5 * (b0.rel + b1.rel);
    bool wisp = a1.ext.z > 7.5;
    // a wisp publishes its middle, a blade its edges
    float3 ah = wisp ? normalize(cross(a1.t, c.pos.xyz)) * half_w.x : .5 * (a1.rel - a0.rel) * k.x;
    float3 bh = wisp ? normalize(cross(b1.t, c.pos.xyz)) * half_w.y : .5 * (b1.rel - b0.rel) * k.y;
    float3 v = -normalize(am), sun;
    float hf = .5 * (a1.misc.x + b1.misc.x);
    float3 refl = .5 * (a1.refl + b1.refl);
    float3 lit = leaf_shade2(normalize(a1.n + b1.n), normalize(a1.t + b1.t), v, refl, a1.misc.y, tuft_vis_sun(hf), tuft_vis_sky(hf), a1.misc.w > .5, sun);
    probe[at] = float4(to_local(am - ah), op);
    probe[at + 1u] = float4(to_local(am + ah), .5 * (a1.hab + b1.hab));
    probe[at + 2u] = float4(to_local(bm + bh), wisp ? 1.0 : 0.0);
    probe[at + 3u] = float4(to_local(bm - bh), dot(sun, float3(.2126, .7152, .0722)) / max(dot(lit, float3(.2126, .7152, .0722)), 1e-6));
    probe[at + 4u] = float4(refl, 0.0);
    probe[at + 5u] = float4(lit, 0.0);
}

// What tuft_foot gives the ground of a square of 4 m: sun, sky, thatch.
[shader("compute")]
[numthreads(1, 1, 1)]
void foot_probe(uint3 tid : SV_DispatchThreadID)
{
    float2 at = (float2(tid.xy) + .5) * (4.0 / 64.0) - 2.0;
    probe[tid.y * 64u + tid.x] = float4(tuft_foot(at, to_local(normalize(fr.sun.xyz))), 0.0);
}
