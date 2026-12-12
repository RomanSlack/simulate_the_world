// stw-geology: per-pixel rock cover (geology-0001).
//
// The rock exposure field (tools/build_rock.py) holds per cube-sphere cell (level 18, about
// 38 m, and its area means up to level 12) the rock fraction f and the lithology, and for
// level-18 cells on lidar with 0 < f < 1 a 16 x 16 rock mask (2.4 m sub-cells): the
// round(256 f) sub-cells with the highest structure score q = slope + 0.5 convexity of the
// 1.2 m lidar, so cliff bands and ribs are rock and ledges and hollows are trees and soil.
// This pass reads the pixel's cover from the mask, prefiltered by footprint (ADR 0010): the
// mean of the mask over the aligned box of 2^k sub-cells that matches the footprint
// (bilinear between sub-cell centres at k = 0, blended between k and k + 1), the cell
// fraction f past one cell. Box means of the mask are exact area means, so the cell mean
// is f at every footprint (rule 4). Cells without a mask use f.
//
// Output geology.rock (Rgba8Unorm): x rock cover, y cell fraction f, z (lithology | topographic
// albedo code << 4) / 255, w 1 where the field has data.
//
// No `continue` or `break` in loops (they hung the L40S after naga, journal 2026-12-10).


static const uint LEVEL_FINE = 18;
static const uint LEVEL_COARSE = 12;
static const uint NO_SLOT = 0xFFFFFFFFu;

struct RockFrame
{
    float4x4 inv_view_proj; // camera-relative clip -> position (m, ECEF axes)
    float4 cam_ecef;        // xyz: camera ECEF (m, f32: only for the cell lookup), w: pixel angle (rad)
    uint4 dims;             // x, y: size; z: debug (1 = cover is f, no mask)
};

[[vk::binding(0, 0)]] ConstantBuffer<RockFrame> F;
[[vk::binding(1, 0)]] Texture2D<float> vis_depth;           // reversed Z, 0 = nothing drawn
[[vk::binding(2, 0)]] StructuredBuffer<uint> rock_tables;   // per level 0..32: face, pi0, pj0, npi, npj, slot_base
[[vk::binding(3, 0)]] StructuredBuffer<uint> rock_slots;    // page slot or NO_SLOT
[[vk::binding(4, 0)]] StructuredBuffer<uint> rock_cells;    // 4096 words per page: f | mask index << 8 (0xFFFF none) | (lith | k code << 4 | rest class << 7) << 24
[[vk::binding(6, 0)]] StructuredBuffer<uint> rock_mask_base; // per page slot: first word of its masks, or NO_SLOT
[[vk::binding(7, 0)]] StructuredBuffer<uint> rock_masks;     // 8 words per mask: bit y * 16 + x
[[vk::binding(5, 0)]] [[vk::image_format("rgba8")]] WTexture2D<float4> out_rock;

float3 rel_pos(uint2 px, float d)
{
    float2 ndc = float2((float(px.x) + 0.5) / float(F.dims.x) * 2.0 - 1.0, 1.0 - (float(px.y) + 0.5) / float(F.dims.y) * 2.0);
    float4 wp = mul(F.inv_view_proj, float4(ndc, max(d, 1e-30), 1.0));
    return wp.xyz / wp.w;
}

float3 nb_pos(int2 q, float3 p)
{
    int2 c = clamp(q, int2(0, 0), int2(F.dims.xy) - 1);
    float d = vis_depth.Load(int3(c, 0));
    return d > 0.0 ? rel_pos(uint2(c), d) : p;
}

// Depth normal: per axis the one-sided difference with the smaller step (materials.slang).
float3 depth_normal(int2 px, float3 p)
{
    float3 xr = nb_pos(px + int2(1, 0), p) - p;
    float3 xl = p - nb_pos(px - int2(1, 0), p);
    float3 yd = nb_pos(px + int2(0, 1), p) - p;
    float3 yu = p - nb_pos(px - int2(0, 1), p);
    float3 dx = (dot(xr, xr) < dot(xl, xl) && dot(xr, xr) > 0.0) || dot(xl, xl) == 0.0 ? xr : xl;
    float3 dy = (dot(yd, yd) < dot(yu, yu) && dot(yd, yd) > 0.0) || dot(yu, yu) == 0.0 ? yd : yu;
    float3 n = cross(dx, dy);
    float l = length(n);
    n = l > 0.0 ? n / l : -normalize(p);
    return dot(n, p) > 0.0 ? -n : n;
}

// S2 quadratic uv -> st (planet-shape cube.rs `quadratic_uv_to_st`).
float uv_to_st(float u)
{
    return u >= 0.0 ? 0.5 * sqrt(1.0 + 3.0 * u) : 1.0 - 0.5 * sqrt(1.0 - 3.0 * u);
}

// Face and finest-unit (i, j) of a unit geodetic normal (planet-shape cube.rs `face_of`,
// `face_xyz_to_uv`; same as the stand shader). f32: about 0.6 m of error.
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
    uint2 ij = uint2(min(st * 4294967296.0, float2(4294967040.0, 4294967040.0)));
    return uint3(face, ij);
}

// Page slot holding cell (ci, cj) at `level`, or NO_SLOT.
uint rock_slot(uint level, uint face, int ci, int cj)
{
    uint t = level * 6u;
    uint npi = rock_tables[t + 3u];
    if (npi == 0u || rock_tables[t] != face || ci < 0 || cj < 0)
        return NO_SLOT;
    uint pi = uint(ci) >> 6u, pj = uint(cj) >> 6u;
    uint pi0 = rock_tables[t + 1u], pj0 = rock_tables[t + 2u];
    if (pi < pi0 || pj < pj0)
        return NO_SLOT;
    uint di = pi - pi0, dj = pj - pj0;
    if (di >= npi || dj >= rock_tables[t + 4u])
        return NO_SLOT;
    return rock_slots[rock_tables[t + 5u] + dj * npi + di];
}

// Word of cell (ci, cj) at `level`, or NO_SLOT.
uint rock_word(uint level, uint face, int ci, int cj)
{
    uint s = rock_slot(level, face, ci, cj);
    if (s == NO_SLOT)
        return NO_SLOT;
    return rock_cells[s * 4096u + (uint(cj) & 63u) * 64u + (uint(ci) & 63u)];
}

struct Cell
{
    bool ok;
    float f;      // bilinear between cell centres
    uint lith;
    uint mask;    // first word of the containing cell's mask, or NO_SLOT
};

// Bilinear f between the four cell centres around finest (i, j) at `level` (missing cells
// drop out of the weights); lithology and mask of the cell holding the point.
Cell sample_level(uint level, uint face, uint2 ij)
{
    Cell c;
    c.ok = false;
    c.f = 0.0;
    c.lith = 0u;
    c.mask = NO_SLOT;
    uint sh = 32u - level;
    int2 ci = int2(ij >> sh);
    float2 fr = float2((ij >> (sh - 8u)) & 255u) / 256.0; // position inside the cell
    uint slot = rock_slot(level, face, ci.x, ci.y);
    if (slot == NO_SLOT)
        return c;
    uint wc = rock_cells[slot * 4096u + (uint(ci.y) & 63u) * 64u + (uint(ci.x) & 63u)];
    c.ok = true;
    c.lith = wc >> 24u;
    uint mi = (wc >> 8u) & 0xFFFFu;
    uint mb = rock_mask_base[slot];
    if (mi != 0xFFFFu && mb != NO_SLOT)
        c.mask = mb + mi * 8u;
    int2 b = ci + int2(fr.x < 0.5 ? -1 : 0, fr.y < 0.5 ? -1 : 0);
    float2 t = fr + float2(fr.x < 0.5 ? 0.5 : -0.5, fr.y < 0.5 ? 0.5 : -0.5);
    float acc = 0.0;
    float wsum = 0.0;
    [unroll] for (uint k = 0u; k < 4u; k++)
    {
        int2 q = b + int2(int(k & 1u), int(k >> 1u));
        float w = ((k & 1u) != 0u ? t.x : 1.0 - t.x) * ((k >> 1u) != 0u ? t.y : 1.0 - t.y);
        uint wd = rock_word(level, face, q.x, q.y);
        if (wd != NO_SLOT && w > 0.0)
        {
            acc += w * float(wd & 255u) / 255.0;
            wsum += w;
        }
    }
    c.f = acc / max(wsum, 1e-6);
    return c;
}

// Mask bit of sub-cell (x, y), 0 <= x, y < 16.
float mask_bit(uint m, uint2 q)
{
    uint i = q.y * 16u + q.x;
    return float((rock_masks[m + (i >> 5u)] >> (i & 31u)) & 1u);
}

// Mean of the mask over the aligned box of side 2^k sub-cells holding position pos (0..16).
float mask_box(uint m, float2 pos, uint k)
{
    uint size = 1u << k;
    uint2 lo = (min(uint2(pos), uint2(15u, 15u)) >> k) << k;
    uint rowmask = (size >= 16u ? 0xFFFFu : ((1u << size) - 1u)) << lo.x;
    uint n = 0u;
    for (uint y = lo.y; y < lo.y + size; y++)
    {
        uint w = rock_masks[m + (y >> 1u)] >> ((y & 1u) * 16u);
        n += countbits(w & rowmask);
    }
    return float(n) / float(size * size);
}

// Bilinear between sub-cell centres, clamped inside the cell.
float mask_bilinear(uint m, float2 pos)
{
    float2 u = clamp(pos - 0.5, float2(0.0, 0.0), float2(15.0, 15.0));
    uint2 a = uint2(floor(u));
    uint2 b2 = min(a + 1u, uint2(15u, 15u));
    float2 t = u - float2(a);
    float x0 = lerp(mask_bit(m, a), mask_bit(m, uint2(b2.x, a.y)), t.x);
    float x1 = lerp(mask_bit(m, uint2(a.x, b2.y)), mask_bit(m, b2), t.x);
    return lerp(x0, x1, t.y);
}

// Cover at footprint level l = log2(footprint / sub-cell) in [0, 4]: k = 0 bilinear,
// k >= 1 box means, blended between k and k + 1.
float mask_cover(uint m, float2 pos, float l)
{
    uint k = uint(clamp(floor(l), 0.0, 3.0));
    float t = saturate(l - float(k));
    float c0 = k == 0u ? mask_bilinear(m, pos) : mask_box(m, pos, k);
    float c1 = mask_box(m, pos, k + 1u);
    return lerp(c0, c1, t);
}

[shader("compute")]
[numthreads(8, 8, 1)]
void rock_main(uint3 id : SV_DispatchThreadID)
{
    uint2 px = id.xy;
    if (px.x >= F.dims.x || px.y >= F.dims.y)
        return;
    float d = vis_depth.Load(int3(int2(px), 0));
    if (d <= 0.0)
    {
        out_rock.Store(px, float4(0.0, 0.0, 0.0, 0.0));
        return;
    }
    float3 p = rel_pos(px, d);
    float3 x = F.cam_ecef.xyz + p;
    // geodetic normal of the WGS84 ellipsoid at x: (x / a^2, y / a^2, z / b^2)
    float3 up = normalize(float3(x.x, x.y, x.z * 1.00673950));
    uint3 key = cube_key(up);
    float3 n = depth_normal(int2(px), p);
    float fp = length(p) * F.cam_ecef.w / max(abs(dot(n, normalize(p))), 0.25);

    // Field level: the finest whose cell is at least the footprint (cell 38 m at level 18).
    int lf = int(LEVEL_FINE) - int(floor(log2(max(fp / 38.0, 1.0))));
    uint lv = uint(clamp(lf, int(LEVEL_COARSE), int(LEVEL_FINE)));
    Cell c;
    c.ok = false;
    uint lok = lv;
    for (uint k = 0u; k <= LEVEL_FINE - LEVEL_COARSE; k++)
    {
        uint l = lv >= k ? lv - k : 0u;
        if (!c.ok && l >= LEVEL_COARSE)
        {
            c = sample_level(l, key.x, key.yz);
            lok = l;
        }
    }
    if (!c.ok)
    {
        out_rock.Store(px, float4(0.0, 0.0, 0.0, 0.0));
        return;
    }
    float m = c.f;
    if (lok == LEVEL_FINE && F.dims.z == 0u)
    {
        // footprint in sub-cells (2.39 m: a level-18 cell of 38.2 m over 16)
        float l = log2(max(fp / 2.39, 1.0));
        // Cells without a mask (no lidar, or n = 0 / 256) take the cells' bilinear fraction,
        // so a cell never shows as a square; masked cells continue it through their borders.
        float own = c.f;
        if (c.mask != NO_SLOT && l < 4.0)
        {
            uint sh = 32u - LEVEL_FINE;
            float2 pos = float2((key.yz >> (sh - 12u)) & 4095u) / 256.0; // 0..16 inside the cell
            own = mask_cover(c.mask, pos, l);
        }
        m = lerp(own, c.f, saturate(l - 4.0)); // past one cell: the cells' bilinear fraction
    }
    out_rock.Store(px, float4(m, c.f, float(c.lith) / 255.0, 1.0));
}
