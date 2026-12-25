// season.surface (src/season.rs, proposed ADR 0130): what autumn does to the plants and the ground
// of each pixel, once, so that near plants, thickets, stands and bare terrain all change together.
//   season.canopy: rgb what the turned and shed share of the broadleaf canopy shows (AutumnPlant.rest),
//                  a share still in summer colour; use with autumn_over()
//   season.ground: rgb what terrain's summer albedo is multiplied by, a kind and days since the turn
//                  of the plant group here (autumn_pack; 0: no autumn)
// Written neutral (0, 0, 0, 1 and 1, 1, 1, 0) off land, off the community field and past FADE_M of footprint, where
// terrain's albedo is a fall composite already. No `continue` or `break` in loops.
#include "procgen.slang"
#define ECO_SET 1
#include "ecology.slang"
#include "autumn.slang"

static const float E2 = 0.00669437999014;
static const float A_WGS = 6378137.0;
static const uint TOP_LEVEL = 18u; // finest community level uploaded (src/season.rs)
static const float2 FADE_M = float2(700.0, 2200.0);
static const uint PATCH_SHIFT = 12u; // 9.5 m: a thicket clump, a tree
static const uint CLONE_SHIFT = 15u; // 76 m: an aspen clone, an oak clone
static const uint STAND_SHIFT = 17u; // 305 m: a thicket that is mostly maple or mostly oak (an estimate)

struct Frame
{
    float4x4 inv_view_proj;
    float4 camera; // xyz ECEF, w radians per pixel
    float4 sun;    // xyz direction to the sun, w day of year
    float4 sun_w;
    float4 sky_w;
    uint4 seed;    // xyz seed, w communities
};
[[vk::binding(0, 0)]] ConstantBuffer<Frame> F;
[[vk::binding(1, 0)]] Texture2D<float> vis_depth;
[[vk::binding(2, 0)]] Texture2D<float4> surface_ldr;
[[vk::binding(3, 0)]] StructuredBuffer<float4> communities; // 2 per id: shares of kinds 0..3, 4..6
[[vk::binding(4, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> out_canopy;
[[vk::binding(5, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> out_ground;

float3 rel_at(int2 px, uint2 size)
{
    float d = vis_depth.Load(int3(clamp(px, int2(0, 0), int2(size) - 1), 0));
    float2 ndc = float2((float(px.x) + 0.5) / float(size.x) * 2.0 - 1.0, 1.0 - (float(px.y) + 0.5) / float(size.y) * 2.0);
    float4 wp = mul(F.inv_view_proj, float4(ndc, max(d, 1e-30), 1.0));
    return wp.xyz / wp.w;
}

float3 diff_axis(float3 p, float3 a, float3 b)
{
    float3 da = a - p, db = p - b;
    return dot(da, da) < dot(db, db) ? da : db;
}

float uv_to_st(float u) { return u >= 0.0 ? 0.5 * sqrt(1.0 + 3.0 * u) : 1.0 - 0.5 * sqrt(1.0 - 3.0 * u); }

uint3 cube_key(float3 p)
{
    float3 a = abs(p);
    uint axis = a.x > a.y ? (a.x > a.z ? 0u : 2u) : (a.y > a.z ? 1u : 2u);
    uint face = p[axis] < 0.0 ? axis + 3u : axis;
    float2 uv;
    if (face == 0u) uv = float2(p.y / p.x, p.z / p.x);
    else if (face == 1u) uv = float2(-p.x / p.y, p.z / p.y);
    else if (face == 2u) uv = float2(-p.x / p.z, -p.y / p.z);
    else if (face == 3u) uv = float2(p.z / p.x, p.y / p.x);
    else if (face == 4u) uv = float2(p.z / p.y, -p.x / p.y);
    else uv = float2(-p.y / p.z, -p.x / p.z);
    float2 st = float2(uv_to_st(uv.x), uv_to_st(uv.y));
    return uint3(face, uint2(min(st * 4294967296.0, float2(4294967040.0, 4294967040.0))));
}

// Hash of the jittered lattice point nearest to (i, j), cells of 2^shift finest units.
uint3 patch_at(uint3 key, uint shift)
{
    int2 c = int2(key.yz >> shift);
    int2 f = int2((key.yz >> (shift - 8u)) & 255u);
    int best = 0x7fffffff;
    uint3 own = uint3(0u, 0u, 0u);
    [unroll]
    for (int k = 0; k < 9; k++)
    {
        int2 d = int2(k % 3, k / 3) - int2(1, 1);
        uint3 h = pcg3d(uint3(uint2(c + d), key.x | (shift << 8u)) ^ F.seed.xyz);
        int2 q = d * 256 + int2(h.xy & 255u) - f;
        int r = q.x * q.x + q.y * q.y;
        if (r < best)
        {
            best = r;
            own = pcg3d(h);
        }
    }
    return own;
}

float unit(uint h) { return float(h >> 8u) * (1.0 / 16777216.0); }

[numthreads(8, 8, 1)]
void season_main(uint3 id : SV_DispatchThreadID)
{
    uint2 size;
    vis_depth.GetDimensions(size.x, size.y);
    if (any(id.xy >= size))
        return;
    int2 px = int2(id.xy);
    float4 canopy = float4(0.0, 0.0, 0.0, 1.0);
    float4 ground = float4(1.0, 1.0, 1.0, 0.0);
    if (F.sun.w > 0.0 && vis_depth.Load(int3(px, 0)) > 0.0) // day 0: not autumn (src/season.rs)
    {
        float3 p = rel_at(px, size);
        float foot = max(length(p) * F.camera.w, 1e-3);
        float3 a = F.camera.xyz + p;
        float rxy = length(a.xy);
        float lat = atan2(a.z, (1.0 - E2) * rxy);
        float sl = sin(lat);
        float nn = A_WGS / sqrt(1.0 - E2 * sl * sl);
        float hh = rxy / cos(lat) - nn;
        lat = atan2(a.z, rxy * (1.0 - E2 * nn / (nn + hh)));
        float lon = atan2(a.y, a.x);
        float3 up = float3(cos(lat) * cos(lon), cos(lat) * sin(lon), sin(lat));
        float3 east = float3(-sin(lon), cos(lon), 0.0);
        float3 south = -cross(up, east);
        uint3 key = cube_key(up);
        // The slope over about 24 m, not the pixel's own relief.
        int sp = int(clamp(12.0 / foot, 1.0, 40.0));
        float3 dx = diff_axis(p, rel_at(px + int2(sp, 0), size), rel_at(px - int2(sp, 0), size));
        float3 dy = diff_axis(p, rel_at(px + int2(0, sp), size), rel_at(px - int2(0, sp), size));
        float3 n = cross(dx, dy);
        float nl = length(n);
        n = nl > 1e-9 ? n / nl : up;
        n = dot(n, up) < 0.0 ? -n : n;
        float slope_ok = smoothstep(3.0, 10.0, float(sp) * foot);
        float ns = dot(n, south) * slope_ok, ne = dot(n, east) * slope_ok;

        // Shares of the seven plant groups, from the four nearest cells of the community field.
        uint lev = uint(clamp(21 - int(ceil(log2(max(foot / 4.2, 1.0)))), 12, int(TOP_LEVEL)));
        uint sft = 32u - lev;
        uint half = 1u << (sft - 1u);
        uint2 ij = max(key.yz, uint2(half, half)) - half;
        float2 fr = float2((ij >> (sft - 8u)) & 255u) / 256.0;
        float w[7] = { 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0 };
        float off_map = 0.0;
        [unroll]
        for (uint k = 0u; k < 4u; k++)
        {
            uint2 o = uint2(k & 1u, k >> 1u);
            uint wd = eco_stored_state(lev, key.x, (ij.x >> sft) + o.x, (ij.y >> sft) + o.y);
            float wc = (o.x == 1u ? fr.x : 1.0 - fr.x) * (o.y == 1u ? fr.y : 1.0 - fr.y);
            uint id0 = min(wd & 1023u, F.seed.w), id1 = min((wd >> 10u) & 1023u, F.seed.w); // row seed.w: none
            float w0 = float((wd >> 20u) & 255u) / 255.0;
            off_map += (wd & 1023u) == 1023u ? wc : 0.0;
            float4 s0 = lerp(communities[id1 * 2u], communities[id0 * 2u], w0);
            float4 s1 = lerp(communities[id1 * 2u + 1u], communities[id0 * 2u + 1u], w0);
            w[0] += wc * s0.x; w[1] += wc * s0.y; w[2] += wc * s0.z; w[3] += wc * s0.w;
            w[4] += wc * s1.x; w[5] += wc * s1.y; w[6] += wc * s1.z;
        }
        float3 den = F.sun_w.rgb * max(dot(n, F.sun.xyz), 0.05) + F.sky_w.rgb;
        float3 july = max(surface_ldr.Load(int3(px, 0)).rgb / max(den, float3(1e-6, 1e-6, 1e-6)), float3(1e-4, 1e-4, 1e-4));
        // Past the edge of the community map: the range's usual belts, so its autumn has no border.
        // The green gate below keeps brown valleys, and dark forest stays evergreen.
        if (off_map > 0.0)
        {
            float high = smoothstep(2200.0, 2600.0, hh);
            float leafy = off_map * smoothstep(1450.0, 1650.0, hh) * smoothstep(0.024, 0.040, dot(july, float3(0.2126, 0.7152, 0.0722)));
            w[1] += leafy * lerp(0.10, 0.35, high);
            w[2] += leafy * lerp(0.28, 0.05, high);
            w[3] += leafy * lerp(0.30, 0.0, high);
            w[6] += leafy * lerp(0.20, 0.25, high);
            w[0] += off_map - leafy * lerp(0.88, 0.65, high);
        }
        // Oak and maple share a mapping unit. Maple keeps to draws and shaded slopes, oak to spurs and
        // sunny ones (USDA Fire Effects Information System); the strengths are estimates.
        float mixed = w[2] + w[3];
        if (mixed > 0.004)
        {
            float reach = clamp(60.0 / foot, 2.0, 60.0); // px
            int s2 = int(reach);
            float3 q0 = rel_at(px + int2(s2, 0), size), q1 = rel_at(px - int2(s2, 0), size);
            float3 q2 = rel_at(px + int2(0, s2), size), q3 = rel_at(px - int2(0, s2), size);
            float far2 = max(max(dot(q0 - p, q0 - p), dot(q1 - p, q1 - p)), max(dot(q2 - p, q2 - p), dot(q3 - p, q3 - p)));
            float hollow = dot(n, 0.25 * (q0 + q1 + q2 + q3) - p) / max(sqrt(far2), 10.0); // over 0: in a draw
            hollow = far2 < 200.0 * 200.0 ? hollow : 0.0;                                   // not across a silhouette
            float damp = clamp(9.0 * hollow - 1.3 * ns, -0.80, 0.90);
            float maple = w[2] / mixed;
            maple = damp > 0.0 ? lerp(maple, 1.0, damp) : maple * (1.0 + damp);
            // One of them rules a stand. The stand's even draw against the share keeps the mean of many.
            float edge = clamp(min(maple, 1.0 - maple), 1e-3, 1.0 / 6.0);
            float ruled = saturate((maple - unit(patch_at(key, STAND_SHIFT).x)) / (2.0 * edge) + 0.5);
            maple = lerp(ruled, maple, smoothstep(60.0, 150.0, foot));
            w[2] = mixed * maple;
            w[3] = mixed - w[2];
        }
        // The table's shares leave the rest to evergreens only where some broadleaf is listed.
        float aspen = w[1] > 0.004 && F.sun.w > 0.0 ? w[0] * autumn_aspen_share(july, hh) : 0.0;
        w[1] += aspen;
        w[0] -= aspen;
        float wood = w[1] + w[2] + w[3] + w[4] + w[5];
        if (wood + w[6] > 0.004)
        {
            float see_clone = 1.0 - smoothstep(22.0, 70.0, foot);
            float see_patch = 1.0 - smoothstep(2.5, 9.0, foot);
            uint3 hc = patch_at(key, CLONE_SHIFT);
            uint3 hp = patch_at(key, PATCH_SHIFT);
            float off = (unit(hc.x) * 2.0 - 1.0) * 7.0 * see_clone;
            float spread = AUT_SPREAD - 7.0 * see_clone;
            float4 col = float4(0.0, 0.0, 0.0, 0.0);
            float keep = 0.0;
            float4 herb = float4(0.0, 0.0, 0.0, 1.0);
            // which group the pixel's own patch belongs to
            float pick = ((hp.y & 255u) < 160u ? unit(hc.z) : unit(hp.x)) * wood; // most of a clone is one kind
            uint own = AUT_NONE;
            float own_day = 0.0;
            float acc = 0.0;
            [unroll]
            for (uint k = 1u; k < 7u; k++)
            {
                float days = F.sun.w - autumn_turn_day(k, hh, ns, ne);
                if (k < AUT_HERB)
                {
                    AutumnPlant m = autumn_mean(k, days + off, spread, unit(hc.y), 1.0 - 0.6 * see_clone);
                    col += w[k] * float4(m.rest, m.green);
                    keep += w[k] * m.keep;
                    if (pick >= acc && pick < acc + w[k])
                    {
                        own = k;
                        own_day = days;
                    }
                    acc += w[k];
                }
                else
                {
                    AutumnPlant m = autumn_mean(k, days, AUT_SPREAD, 0.5, 1.0);
                    // Below the foothills green ground is watered lawn and field, green into November.
                    herb = lerp(herb, float4(m.rest, m.green), smoothstep(1420.0, 1640.0, hh));
                }
            }
            float fallen = 0.0;
            if (wood > 0.004)
            {
                col /= wood;
                keep /= wood;
                float days = own_day + off + (unit(hp.y) * 2.0 - 1.0) * 4.0;
                AutumnPlant q = autumn_mean(own, days, 3.0, lerp(unit(hp.z), unit(hc.y), own == AUT_ASPEN ? 1.0 : 0.4), 0.15);
                canopy = lerp(col, float4(q.rest, q.green), see_patch);
                ground.a = own == AUT_NONE ? 0.0 : autumn_pack(own, days);
                fallen = 1.0 - lerp(keep, q.keep, see_patch);
            }
            // Ground between and under the plants: cured herbs, then this year's leaves.
            // Terrain by itself, where no plant layer draws: the whole community from above.
            float total = max(w[0] + wood + w[6], 1e-3);
            // Crowns are dark in July; a bright pixel is the grass between them, whatever the 30 m map says.
            float crowns = wood * (1.0 - smoothstep(0.060, 0.095, dot(july, float3(0.2126, 0.7152, 0.0722))));
            float4 whole = (float4(0.0, 0.0, 0.0, w[0]) + crowns * canopy + (w[6] + wood - crowns) * herb) / total;
            // Only what was green in July turns: brown slopes, rock and roofs keep their colour.
            float green = 1.0 - smoothstep(1.12, 1.42, july.r / max(july.g, 1e-5));
            float far = 1.0 - smoothstep(FADE_M.x, FADE_M.y, foot);
            float3 floor_col = autumn_over(july, herb.rgb, herb.a) * lerp(float3(1.0, 1.0, 1.0), float3(1.30, 1.12, 0.95), fallen * saturate(wood * 1.5));
            float3 now = lerp(floor_col, autumn_over(july, whole.rgb, whole.a), smoothstep(2.0, 9.0, foot)) / july;
            ground.rgb = lerp(float3(1.0, 1.0, 1.0), clamp(now, 0.1, 6.0), green * far);
            canopy = lerp(float4(0.0, 0.0, 0.0, 1.0), canopy, far);
        }
    }
    out_canopy.Store(id.xy, canopy);
    out_ground.Store(id.xy, ground);
}
