// Entry points for src/contracts.rs: slangc turns this file, and with it the whole of grass.slang,
// into C++, so the contracts of ADR 0044, 0047, 0096 and 0101 are tested on the shader text that
// draws, without a GPU. Atomics run in one thread, so plain sums do; screen derivatives are given
// as zero (a pixel far smaller than the plant) and a discarded pixel returns zero cover.
#define InterlockedAdd(d, v, o) { o = d; d = o + (v); }
#define InterlockedMax(d, v, o) { o = d; d = max(o, v); }
#define ddx(q) ((q) * 0.0)
#define ddy(q) ((q) * 0.0)
#define fwidth(q) ((q) * 0.0)
#define discard return (BladeTargets)0
#include "grass.slang"

[[vk::binding(100, 0)]] RWStructuredBuffer<float4> probe;
[[vk::binding(101, 0)]] StructuredBuffer<uint> opt; // [0] vertex layout; [1] bucket; [2] clumps; [3] layer height (mm)

// The far or near end of a segment on one side of the blade. Layouts of grass.draw's vertices:
// opt[0] 0 six per segment, 1 indexed strips, 2 the same in groups of blades (clump_order).
BladeOut corner(uint bucket, uint blade, uint seg, uint level, uint side, uint inst)
{
    uint segs = BUCKET_SEGS[bucket], at = inst;
    if (opt[0] == 2u)
    {
        uint group = bucket == 3u ? 6u : 8u;
        at = inst * 16u + blade / group;
        blade = blade % group;
    }
    uint vid = opt[0] != 0u ? blade * 2u * (segs + 1u) + 2u * (seg + level) + side
                            : (blade * segs + seg) * 6u + (level == 0u ? side : side == 0u ? 2u : 5u);
    return blade_vertex(bucket, vid, at);
}

// Width (m) the element covers here, thin-line opacity and seed heads included.
float covered_width(BladeOut o, float fp)
{
    float half_w = abs(o.ext.x), tone = 1.0;
    if (half_w <= 0.0 || o.aa <= 0.0) return 0.0;
    float whole = 2.0 * half_w / max(abs(o.misc.z), 1.0) * saturate(o.aa);
    bool wisp = o.ext.z > 7.5;
    if (!wisp && o.leaf.z < .5) return whole;
    float sum = 0.0;
    for (uint k = 0u; k < 32u; k++)
    {
        BladeOut q = o;
        q.ext.x = half_w * ((float(k) + .5) / 16.0 - 1.0);
        float a = wisp ? wisp_cover(q, fp, .1).x * c_fade(o) : saturate(o.aa) * stalk_cover(q, fp, tone);
        sum += !wisp && a < .08 ? 0.0 : a;
    }
    float cut = sum * half_w / 16.0;
    return wisp ? lerp(whole, cut, o.ext.w) : cut;
}
float c_fade(BladeOut o) { return saturate(o.aa / (o.ext.z > 8.5 ? .85 : .80 * lerp(1.0, .55, o.leaf.x))); }

// One clump as the eye sees it: 0 (projected area m2, area x height, top m, snow load), 1
// reflectance x area, 2 root (camera-relative), then 16 layers of opt[3] mm above the ground
// (light x area, area) and 16 of the sun's part, so a test can hide the lower layers.
[shader("compute")]
[numthreads(1, 1, 1)]
void plant_probe(uint3 tid : SV_DispatchThreadID)
{
    uint bucket = opt[1], inst = tid.x, at = tid.x * 35u;
    Clump c = clumps_ro[bucket * CAPACITY + inst];
    float fp = length(c.pos.xyz) / fr.anchor_rel.w;
    float4 a = 0.0, r = 0.0;
    for (uint blade = 0u; blade < BUCKET_BLADES[bucket]; blade++)
        for (uint seg = 0u; seg < BUCKET_SEGS[bucket]; seg++)
        {
            BladeOut a0 = corner(bucket, blade, seg, 0u, 0u, inst), a1 = corner(bucket, blade, seg, 0u, 1u, inst);
            BladeOut b0 = corner(bucket, blade, seg, 1u, 0u, inst), b1 = corner(bucket, blade, seg, 1u, 1u, inst);
            float w = .5 * (covered_width(a1, fp) + covered_width(b1, fp));
            if (w > 0.0)
            {
                float3 v = -normalize(a0.rel);
                float area = w * length(cross(.5 * (b0.rel + b1.rel - a0.rel - a1.rel), v)) / 4.0;
                a.z = max(a.z, max(a1.hab, b1.hab));
                a.w = max(a.w, max(a1.load, b1.load));
                for (uint k = 0u; k < 4u; k++)
                {
                    float t = (float(k) + .5) / 4.0;
                    float hf = lerp(a1.misc.x, b1.misc.x, t), high = lerp(a1.hab, b1.hab, t);
                    float3 refl = lerp(a1.refl, b1.refl, t), sun;
                    float3 lit = leaf_shade2(normalize(lerp(a1.n, b1.n, t)), normalize(lerp(a1.t, b1.t, t)), v, refl, a1.misc.y, tuft_vis_sun(hf), tuft_vis_sky(hf), a1.misc.w > .5, sun);
                    uint layer = min(uint(max(high, 0.0) * 1000.0 / float(opt[3])), 15u);
                    a.x += area;
                    a.y += area * high;
                    r.rgb += area * refl;
                    probe[at + 3u + layer] += float4(lit, 1.0) * area;
                    probe[at + 19u + layer] += float4(sun, 1.0) * area;
                }
            }
        }
    probe[at] = a; probe[at + 1u] = r; probe[at + 2u] = float4(c.pos.xyz, 0.0);
}

// Blade pixels: (colour, cover), then grass.surface. x: clump, y: element.
[shader("compute")]
[numthreads(1, 1, 1)]
void pixel_probe(uint3 tid : SV_DispatchThreadID)
{
    uint bucket = opt[1], seg = BUCKET_SEGS[bucket] / 2u;
    BladeOut a = corner(bucket, tid.y, seg, 0u, 0u, tid.x), b = corner(bucket, tid.y, seg, 0u, 1u, tid.x);
    BladeOut o = b;
    o.misc.z = .3;
    o.ext.x = .3 * o.ext.y;
    o.rel = .5 * (a.rel + b.rel);
    BladeTargets t = (BladeTargets)0;
    if (b.aa > 0.0) t = blade_fs(o);
    uint at = (tid.y * opt[2] + tid.x) * 2u;
    probe[at] = t.ldr; probe[at + 1u] = t.surf;
}

// Ground pixels: colour and cover, then grass.surface.
[shader("compute")]
[numthreads(1, 1, 1)]
void ground_probe(uint3 tid : SV_DispatchThreadID)
{
    uint2 size;
    depth_tex.GetDimensions(size.x, size.y);
    FsIn i;
    i.pos = float4(float2(tid.xy) + .5, 0.0, 1.0);
    GrassTargets t = canopy_fs(i);
    uint at = (tid.y * size.x + tid.x) * 2u;
    probe[at] = t.ldr; probe[at + 1u] = t.surf;
}

#include "resolve_part.slang" // sun_share and blade_sun of apps/stw (src/contracts.rs)

// xyz: the resolve's share per channel for a published share x / 255, w: density of patch byte x.
[shader("compute")]
[numthreads(1, 1, 1)]
void number_probe(uint3 tid : SV_DispatchThreadID)
{
    probe[tid.x] = float4(sun_share(float(tid.x) / 255.0), float(patch_density256(tid.x)));
}

// Sun on a blade at pixel (12, 12) of a sun mask, 2, 20 and 60 m away.
[shader("compute")]
[numthreads(1, 1, 1)]
void porous_probe(uint3 tid : SV_DispatchThreadID)
{
    int2 px = int2(12, 12);
    probe[tid.x] = blade_sun(px, depth_tex.Load(int3(px, 0)), tid.x == 0u ? 2.0 : tid.x == 1u ? 20.0 : 60.0);
}
