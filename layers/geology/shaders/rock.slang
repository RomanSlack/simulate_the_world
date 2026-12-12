// stw-geology: per-pixel rock cover (geology-0001).
//
// The rock exposure field (tools/build_rock.py) holds per cube-sphere cell (level 18, about
// 38 m, and its area means up to level 12) the rock fraction f and the lithology, and for
// level-18 cells on lidar with 0 < f < 1 a 16 x 16 rock margin (2.4 m sub-cells, 4 bits):
// q - t, the structure score q = slope + 0.5 convexity of the 1.2 m lidar over the cell's
// threshold t (interpolated between cells), so cliff bands and ribs are rock and ledges and
// hollows are trees and soil, and the sub-cells with q > t are round(256 f).
// This pass reads the pixel's cover from the margins, prefiltered by footprint (ADR 0010):
// near, the rock edge is the zero contour of the bilinear margin plus planet-fixed value
// noise (1.2 m and 0.6 m lattices, so edges are ragged), antialiased over the footprint; from one
// sub-cell on, the mean of the margin signs over the aligned box of 2^k sub-cells that
// matches the footprint (blended between k and k + 1); past one cell the cells' bilinear
// fraction f. Box means are exact area means, so the cell mean is f at every footprint
// from one sub-cell on (rule 4); the contour's mean is checked against it by
// tools/check_margins.py. Cells without a mask use the bilinear f.
//
// Output geology.rock (Rgba8Unorm): x rock cover, y cell fraction f, z (lithology | topographic
// albedo code << 4 | rest class << 7) / 255, w 1 where the field has data.
//
// Rock pixels (cover > 0) also get the quartzite material (materials' quartzite.slang, ADR
// 0018): geology.rock_albedo (Rgba16Float: albedo ratio of the rock, area mean 1, w 1 where
// evaluated) and geology.rock_normal (Rgba16Float: shading normal of the rock, ECEF). Beds and
// joints are planes of the regional attitude (RockFrame n_bed, n_ja, n_jb; joints from the lidar
// cliff strike), varnish streaks run down the vertical at the anchor.
//
// No `continue` or `break` in loops (they hung the L40S after naga, journal 2026-12-10).


static const uint LEVEL_FINE = 18;
static const uint LEVEL_COARSE = 12;
static const uint NO_SLOT = 0xFFFFFFFFu;
static const uint MASK_WORDS = 33u;     // 4 bits x 256 sub-cells, then the edge offset (f32)
static const float MARGIN_STEP = 2.0;   // degrees of q per margin code (build_rock.py)
static const float NOISE_AMP = 5.0;     // degrees: value noise added to the margin near

struct RockFrame
{
    float4x4 inv_view_proj; // camera-relative clip -> position (m, ECEF axes)
    float4 cam_ecef;        // xyz: camera ECEF (m, f32: only for the cell lookup), w: pixel angle (rad)
    uint4 dims;             // x, y: size; z: debug (1 = cover is f, no mask)
    uint4 cam_key;          // camera's finest key in f64: face, i, j, w 1 if valid
    float4 cam_frac;        // fractions of the camera's i, j
    float4 jac_i;           // d i / d position at the camera (key units per metre)
    float4 jac_j;
    int4 cam_q;             // camera ECEF in 2^-8 m units (floor), materials' lattice
    float4 cam_sub;         // its fraction
    float4 n_bed;           // bed normal (ECEF), w: dot(n, camera - anchor) mod 64 beds (f64 on the CPU)
    float4 n_ja;            // joint set A normal, w its camera phase mod 64 spacings
    float4 n_jb;            // joint set B normal, w likewise
    float4 up0;             // vertical at the anchor (streaks run along it)
    float4 anchor_rel;      // camera - anchor (m, ECEF axes)
    int4 anchor_q;          // anchor in 2^-8 m units
    uint4 mat_on;           // x: 1 evaluates the quartzite material; y: A/B term switches (QZ_OFF_*); z: 1 the rest mosaic
    float4 sun;             // sun direction (ECEF)
    float4 sun_w;           // terrain's sun weight, w luminance
    float4 sky_w;           // terrain's sky weight, w luminance
};

// Within this range a pixel's key is the camera's f64 key plus the Jacobian times its
// camera-relative position (the dropped curvature term is about r^2 / R: 0.35 m at 1.5 km,
// under the footprint there); beyond, the f32 ECEF key (about 0.6 m of error).
static const float NEAR_KEY_M = 1500.0;

[[vk::binding(0, 0)]] ConstantBuffer<RockFrame> F;
[[vk::binding(1, 0)]] Texture2D<float> vis_depth;           // reversed Z, 0 = nothing drawn
[[vk::binding(2, 0)]] StructuredBuffer<uint> rock_tables;   // per level 0..32: face, pi0, pj0, npi, npj, slot_base
[[vk::binding(3, 0)]] StructuredBuffer<uint> rock_slots;    // page slot or NO_SLOT
[[vk::binding(4, 0)]] StructuredBuffer<uint> rock_cells;    // 4096 words per page: f | mask index << 8 (0xFFFF none) | (lith | k code << 4 | rest class << 7) << 24
[[vk::binding(6, 0)]] StructuredBuffer<uint> rock_mask_base; // per page slot: first word of its masks, or NO_SLOT
[[vk::binding(7, 0)]] StructuredBuffer<uint> rock_masks;     // MASK_WORDS per mask: 4-bit margin of sub-cell y * 16 + x, edge offset
[[vk::binding(5, 0)]] [[vk::image_format("rgba8")]] WTexture2D<float4> out_rock;
[[vk::binding(8, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> out_rock_albedo; // geology.rock_material
[[vk::binding(9, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> out_rock_normal;
[[vk::binding(10, 0)]] Texture2D<float4> rock_in;                                           // geology.rock, as written by rock_main
// quartzite octave seeds, per slot (s, 0), (off, 0) (stw_materials::quartzite_seeds). A storage
// buffer: as a uniform array, dynamically indexed, the material pass took 14.7 ms at 1920 x 1285
// on the L40S even with every pixel returning early (2026-12-12; per-thread copy, presumably)
[[vk::binding(11, 0)]] StructuredBuffer<uint4> qz_seeds;
[[vk::binding(13, 0)]] StructuredBuffer<uint> rock_cover_base; // per page slot: first word of its lidar cover page, or NO_SLOT
[[vk::binding(14, 0)]] StructuredBuffer<uint> rock_cover;      // 2048 words per page: u16 code of cell k at half k & 1 of word k >> 1; low byte 0 not measured, else 1 + 254 tree cover; high byte 255 x the shrub share of the ground
[[vk::binding(15, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> out_rest_albedo; // geology.rest_albedo (decision 8)
[[vk::binding(16, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> out_qz_coarse; // geology.qz_coarse (materials-0008)
[[vk::binding(17, 0)]] Texture2D<float4> qz_coarse;                                         // the same, read by rock_material_main
[[vk::binding(12, 0)]] Texture2D<float4> terrain_normal; // terrain.normal (ADR 0028): 0.5 + 0.5 x terrain's shading normal (ECEF), w 1

#include "procgen.slang"

OctaveSeed3 qz_seed(uint slot)
{
    OctaveSeed3 o;
    o.s = qz_seeds[2u * slot].xyz;
    o.off = qz_seeds[2u * slot + 1u].xyz;
    return o;
}

#include "quartzite.slang"

// The quartzite material's inputs at camera-relative position p (normal n, footprint fp),
// with no coarse samples (QzIn.cs_*).
QzIn rock_qz_in(float3 p, float3 n, float fp)
{
    QzIn i;
    float3 u = F.cam_sub.xyz + p * 256.0;
    float3 fl = floor(u);
    i.q.p = F.cam_q.xyz + int3(fl);
    i.q.sub = u - fl;
    float3 rel = F.anchor_rel.xyz + p;
    float3 pr = (rel - dot(rel, F.up0.xyz) * F.up0.xyz) * 256.0; // along the vertical: streaks
    float3 pf = floor(pr);
    i.q_streak.p = F.anchor_q.xyz + int3(pf);
    i.q_streak.sub = pr - pf;
    float3 pd = (rel - 0.75 * dot(rel, F.up0.xyz) * F.up0.xyz) * 256.0; // vertical / 4: drips
    float3 df = floor(pd);
    i.q_drip.p = F.anchor_q.xyz + int3(df);
    i.q_drip.sub = pd - df;
    i.bed = F.n_bed.w + dot(F.n_bed.xyz, p);
    i.ja = F.n_ja.w + dot(F.n_ja.xyz, p);
    i.jb = F.n_jb.w + dot(F.n_jb.xyz, p);
    i.n_bed = F.n_bed.xyz;
    i.n_ja = F.n_ja.xyz;
    i.n_jb = F.n_jb.xyz;
    i.fp = fp;
    i.n_geo = n;
    i.up = F.up0.xyz;
    i.sun = F.sun.xyz;
    i.sun_l = F.sun_w.w;
    i.sky_l = F.sky_w.w;
    i.off = F.mat_on.y;
    i.pkg_on = 1.0 - smoothstep(1500.0, 2500.0, length(p)); // until the bed dip is measured
    i.cs_fp = float4(0.0, 0.0, 0.0, 0.0);
    i.cs_b = float4(0.0, 0.0, 0.0, 0.0);
    i.cs_lichen = 0.0;
    i.cs_streak = 0.0;
    i.cs_fade = 0.0;
    i.cs_grain = 0.0;
    i.cs_warp = float4(0.0, 0.0, 0.0, 0.0);
    i.cs_grad = float3(0.0, 0.0, 0.0);
    return i;
}

// ---- decoupled octaves (materials-0008)
// geology.qz_coarse holds, per half-resolution sample k (at full-resolution pixel 2k), the
// coarse shares of the smooth octaves (quartzite_coarse) in six tiles of an atlas 3 x 2 tiles
// of the half-resolution size: lichen, streak, fade, grain, warp (value, gradient per metre),
// then the relief gradient with the sample's footprint in w (0: no sample).
static const uint QZC_LICHEN = 0u;
static const uint QZC_STREAK = 1u;
static const uint QZC_FADE = 2u;
static const uint QZC_GRAIN = 3u;
static const uint QZC_WARP = 4u;
static const uint QZC_GRAD = 5u;

uint2 qzc_half()
{
    return (F.dims.xy + 1u) / 2u;
}

int2 qzc_at(int2 k, uint tile)
{
    int2 h = int2(qzc_half());
    return k + int2(int(tile % 3u), int(tile / 3u)) * h;
}

// Reconstructs the coarse shares at pixel px (position p, footprint fp) into i: bilinear
// weights over the up to four samples around it, each sample's value carried to p by its
// gradient (first-order Taylor). A sample counts only if it was written, lies within 3 of its
// footprints of p and has a footprint within 0.8 to 1.25 of the pixel's (silhouettes, grazing
// faces): the weights are renormalised over those, and with none every octave stays per pixel.
// Sample k's weight factor (1 if it counts, 0 if not), its offset to p and its footprint.
float qzc_check(int2 k, float3 p, float fp, out float3 dp, out float fk)
{
    dp = float3(0.0, 0.0, 0.0);
    fk = 0.0;
    if (any(k >= int2(qzc_half())))
        return 0.0;
    fk = qz_coarse.Load(int3(qzc_at(k, QZC_GRAD), 0)).w;
    if (!(fk > 0.0) || fp > 1.25 * fk || fp < 0.8 * fk)
        return 0.0;
    uint2 kp = uint2(k) * 2u;
    float d = vis_depth.Load(int3(int2(kp), 0));
    if (!(d > 0.0))
        return 0.0;
    dp = p - rel_pos(kp, d);
    return dot(dp, dp) <= 9.0 * fk * fk ? 1.0 : 0.0;
}

// Adds sample k's coarse shares, weight b, carried to the pixel by offset dp.
void qzc_add(int2 k, float b, float3 dp, inout QzIn i)
{
    float4 l = qz_coarse.Load(int3(qzc_at(k, QZC_LICHEN), 0));
    float4 st = qz_coarse.Load(int3(qzc_at(k, QZC_STREAK), 0));
    float4 fd = qz_coarse.Load(int3(qzc_at(k, QZC_FADE), 0));
    float4 gr = qz_coarse.Load(int3(qzc_at(k, QZC_GRAIN), 0));
    float4 wp = qz_coarse.Load(int3(qzc_at(k, QZC_WARP), 0));
    float4 rg = qz_coarse.Load(int3(qzc_at(k, QZC_GRAD), 0));
    i.cs_lichen += b * (l.x + dot(l.yzw, dp));
    i.cs_streak += b * (st.x + dot(st.yzw, dp));
    i.cs_fade += b * (fd.x + dot(fd.yzw, dp));
    i.cs_grain += b * (gr.x + dot(gr.yzw, dp));
    i.cs_warp += b * float4(wp.x + dot(wp.yzw, dp), wp.yzw / 256.0);
    i.cs_grad += b * rg.xyz;
}

// Reconstructs the coarse shares at pixel px (position p, footprint fp) into i: bilinear
// weights over the up to four samples around it, each sample's value carried to p by its
// gradient (first-order Taylor). A sample counts only if it was written, lies within 3 of its
// footprints of p and has a footprint within 0.8 to 1.25 of the pixel's (silhouettes, grazing
// faces): the weights are renormalised over those, and with none every octave stays per pixel.
// (Written without loops: a loop form hung the L40S driver, 2026-12-12.)
void qzc_gather(uint2 px, float3 p, float fp, inout QzIn i)
{
    int2 k0 = int2(px >> 1u);
    float2 f = float2(px & 1u) * 0.5;
    int2 k1 = k0 + int2(1, 0), k2 = k0 + int2(0, 1), k3 = k0 + int2(1, 1);
    float3 d0, d1, d2, d3;
    float f0, f1, f2, f3;
    float b0 = (1.0 - f.x) * (1.0 - f.y) * qzc_check(k0, p, fp, d0, f0);
    float b1 = f.x > 0.0 ? f.x * (1.0 - f.y) * qzc_check(k1, p, fp, d1, f1) : 0.0;
    float b2 = f.y > 0.0 ? (1.0 - f.x) * f.y * qzc_check(k2, p, fp, d2, f2) : 0.0;
    float b3 = f.x * f.y > 0.0 ? f.x * f.y * qzc_check(k3, p, fp, d3, f3) : 0.0;
    float sw = b0 + b1 + b2 + b3;
    if (!(sw > 0.0))
        return;
    float4 bw = float4(b0, b1, b2, b3) / sw;
    i.cs_b = bw;
    i.cs_fp = float4(b0 > 0.0 ? f0 : 0.0, b1 > 0.0 ? f1 : 0.0, b2 > 0.0 ? f2 : 0.0, b3 > 0.0 ? f3 : 0.0);
    if (bw.x > 0.0) qzc_add(k0, bw.x, d0, i);
    if (bw.y > 0.0) qzc_add(k1, bw.y, d1, i);
    if (bw.z > 0.0) qzc_add(k2, bw.z, d2, i);
    if (bw.w > 0.0) qzc_add(k3, bw.w, d3, i);
}

// The quartzite material at camera-relative position p (normal n, footprint fp): writes
// geology.rock_albedo and geology.rock_normal.
void rock_material(uint2 px, float3 p, float3 n, float fp)
{
    QzIn i = rock_qz_in(p, n, fp);
    if (F.mat_on.w != 0u)
        qzc_gather(px, p, fp, i);
    QzOut o = quartzite_eval(i);
    float3 nb = o.n_macro;                   // bed steps and joint blocks
    float3 g = o.grad - dot(o.grad, nb) * nb; // micro-relief gradient in that surface
    float3 nm = normalize(nb - g);
    // Lambert darkening of resolved relief (about sigma^2 / 2) compensated in the albedo,
    // as materials.detail does
    float comp = o.stair_comp / (1.0 - 0.5 * min(o.sigma2, 0.8));
    out_rock_albedo.Store(px, float4(clamp(o.ratio * comp, 0.25, 2.0), 1.0));
    out_rock_normal.Store(px, float4(nm, 1.0));
}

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
        c.mask = mb + mi * MASK_WORDS;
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

// Lidar cover code of cell (ci, cj) at `level`: 0 not measured (or no cover page).
uint cover_code(uint level, uint face, int ci, int cj)
{
    uint s = rock_slot(level, face, ci, cj);
    if (s == NO_SLOT)
        return 0u;
    uint b = rock_cover_base[s];
    if (b == NO_SLOT)
        return 0u;
    uint k = (uint(cj) & 63u) * 64u + (uint(ci) & 63u);
    return (rock_cover[b + (k >> 1u)] >> ((k & 1u) * 16u)) & 0xFFFFu;
}

// Measured tree cover (x, ADR 0025 decision 7) and shrub share of the ground (y, decision 8)
// at finest (i, j) on `level`, or x = -1 where the point's own cell is not measured: bilinear
// between cell centres over the measured cells only (weights renormalised), so crowns never
// straddle a cover step inside the lidar area and the lidar edge is a whole-cell switch.
float2 cover_sample(uint level, uint face, uint2 ij)
{
    uint sh = 32u - level;
    int2 ci = int2(ij >> sh);
    if ((cover_code(level, face, ci.x, ci.y) & 255u) == 0u)
        return float2(-1.0, 0.0);
    float2 fr = float2((ij >> (sh - 8u)) & 255u) / 256.0;
    int2 b = ci + int2(fr.x < 0.5 ? -1 : 0, fr.y < 0.5 ? -1 : 0);
    float2 t = fr + float2(fr.x < 0.5 ? 0.5 : -0.5, fr.y < 0.5 ? 0.5 : -0.5);
    float2 acc = float2(0.0, 0.0);
    float wsum = 0.0;
    [unroll] for (uint k = 0u; k < 4u; k++)
    {
        int2 q = b + int2(int(k & 1u), int(k >> 1u));
        float w = ((k & 1u) != 0u ? t.x : 1.0 - t.x) * ((k >> 1u) != 0u ? t.y : 1.0 - t.y);
        uint c = cover_code(level, face, q.x, q.y);
        if ((c & 255u) != 0u && w > 0.0)
        {
            acc += w * float2(float((c & 255u) - 1u) / 254.0, float(c >> 8u) / 255.0);
            wsum += w;
        }
    }
    return wsum > 0.0 ? acc / wsum : float2(-1.0, 0.0);
}

// Margin (degrees) of sub-cell (x, y), 0 <= x, y < 16: (u - 7.5) MARGIN_STEP, > 0 is rock.
float margin(uint m, uint2 q)
{
    uint i = q.y * 16u + q.x;
    uint u = (rock_masks[m + (i >> 3u)] >> ((i & 7u) * 4u)) & 15u;
    return (float(u) - 7.5) * MARGIN_STEP;
}

// Rock share (margin sign) over the aligned box of side 2^k sub-cells holding pos (0..16).
float mask_box(uint m, float2 pos, uint k)
{
    uint size = 1u << k;
    uint2 lo = (min(uint2(pos), uint2(15u, 15u)) >> k) << k;
    // sign bits (bit 3 of each nibble) of the box's columns in the row's two words
    uint sm[2];
    [unroll] for (uint wi = 0u; wi < 2u; wi++)
    {
        int a = clamp(int(lo.x) - int(wi * 8u), 0, 8);
        int b = clamp(int(lo.x + size) - int(wi * 8u), 0, 8);
        uint c = uint(b - a);
        uint msk = c >= 8u ? 0x88888888u : (0x88888888u & ((1u << (4u * c)) - 1u));
        sm[wi] = c == 0u ? 0u : (msk << (4u * uint(a)));
    }
    uint n = 0u;
    for (uint y = lo.y; y < lo.y + size; y++)
    {
        n += countbits(rock_masks[m + y * 2u] & sm[0]) + countbits(rock_masks[m + y * 2u + 1u] & sm[1]);
    }
    return float(n) / float(size * size);
}

uint hash3(uint a, uint b, uint c)
{
    uint h = a * 0x8da6b343u ^ b * 0xd8163841u ^ c * 0xcb1ab31fu;
    h ^= h >> 15u;
    h *= 0x2c1b3c6du;
    h ^= h >> 12u;
    h *= 0x297a2d39u;
    h ^= h >> 15u;
    return h;
}

// Planet-fixed value noise in [-1, 1] on the lattice of `level` (23: 1.2 m, half a sub-cell).
float value_noise(uint3 key, uint level)
{
    uint sh = 32u - level;
    uint2 g = key.yz >> sh;
    float2 t = float2((key.yz >> (sh - 8u)) & 255u) / 256.0;
    t = t * t * (3.0 - 2.0 * t);
    uint fl = key.x | (level << 3u);
    float v00 = float(hash3(fl, g.x, g.y) >> 8u);
    float v10 = float(hash3(fl, g.x + 1u, g.y) >> 8u);
    float v01 = float(hash3(fl, g.x, g.y + 1u) >> 8u);
    float v11 = float(hash3(fl, g.x + 1u, g.y + 1u) >> 8u);
    return lerp(lerp(v00, v10, t.x), lerp(v01, v11, t.x), t.y) / 8388607.5 - 1.0;
}

// Edge noise: two octaves, 1.2 m and 0.6 m.
float edge_noise(uint3 key)
{
    return 0.67 * value_noise(key, 23u) + 0.33 * value_noise(key, 24u);
}

// Margin of sub-cell q of cell ci, where q may be one sub-cell outside (-1 or 16): then the
// neighbour cell's, plus the difference of the two cells' edge offsets (the caller adds its
// own), so the contour continues through cell borders. A neighbour without a mask is all
// rock or none ((2 f - 1) x the largest margin).
float margin_at(uint m, uint face, int2 ci, int2 q)
{
    if (all(q >= int2(0, 0)) && all(q < int2(16, 16)))
        return margin(m, uint2(q));
    int2 d = int2(q.x < 0 ? -1 : (q.x > 15 ? 1 : 0), q.y < 0 ? -1 : (q.y > 15 ? 1 : 0));
    int2 cn = ci + d;
    uint2 qn = uint2(q - d * 16);
    uint s = rock_slot(LEVEL_FINE, face, cn.x, cn.y);
    if (s == NO_SLOT)
        return margin(m, uint2(clamp(q, int2(0, 0), int2(15, 15))));
    uint wd = rock_cells[s * 4096u + (uint(cn.y) & 63u) * 64u + (uint(cn.x) & 63u)];
    uint mi = (wd >> 8u) & 0xFFFFu;
    uint mb = rock_mask_base[s];
    if (mi != 0xFFFFu && mb != NO_SLOT)
    {
        uint mn = mb + mi * MASK_WORDS;
        return margin(mn, qn) + asfloat(rock_masks[mn + 32u]) - asfloat(rock_masks[m + 32u]);
    }
    return (2.0 * float(wd & 255u) / 255.0 - 1.0) * 7.5 * MARGIN_STEP - asfloat(rock_masks[m + 32u]);
}

// Near cover: the zero contour of the bilinear margin (between sub-cell centres, through
// cell borders) plus the cell's edge offset (build_rock.py edge_offsets: the contour of an
// isolated rock sub-cell is a diamond of half its area) and edge noise, antialiased over a
// footprint of fps sub-cells.
float mask_contour(uint m, uint face, int2 ci, float2 pos, float fps, uint3 key)
{
    float2 u = pos - 0.5;
    int2 a = int2(floor(u));
    float2 t = u - float2(a);
    float m00 = margin_at(m, face, ci, a);
    float m10 = margin_at(m, face, ci, a + int2(1, 0));
    float m01 = margin_at(m, face, ci, a + int2(0, 1));
    float m11 = margin_at(m, face, ci, a + int2(1, 1));
    float v = lerp(lerp(m00, m10, t.x), lerp(m01, m11, t.x), t.y) + asfloat(rock_masks[m + 32u]) + NOISE_AMP * edge_noise(key);
    float2 g = float2(lerp(m10 - m00, m11 - m01, t.y), lerp(m01 - m00, m11 - m10, t.x));
    float w = max(length(g) + NOISE_AMP, 1e-3) * max(fps, 1e-3); // margin change over the footprint
    return saturate(0.5 + v / w);
}

// Cover at footprint level l = log2(footprint / sub-cell) in [0, 4]: the contour below two
// sub-cells, blended into the box mean of k = 2 up to four, then box means between k and k + 1.
float mask_cover(uint m, uint face, int2 ci, float2 pos, float l, float fps, uint3 key)
{
    // the contour, antialiased over the footprint, up to two sub-cells; box means of the
    // margin signs from there (aligned boxes of one or two sub-cells drew pixel blocks on
    // faces seen at a grazing angle, where the footprint is inflated)
    if (l < 1.0)
        return mask_contour(m, face, ci, pos, fps, key);
    uint k = uint(clamp(floor(l), 1.0, 3.0));
    float t = saturate(l - float(k));
    float c0 = k == 1u ? mask_contour(m, face, ci, pos, fps, key) : mask_box(m, pos, k);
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
    if (F.cam_key.w != 0u && key.x == F.cam_key.x && length(p) < NEAR_KEY_M)
    {
        float di = F.cam_frac.x + dot(F.jac_i.xyz, p);
        float dj = F.cam_frac.y + dot(F.jac_j.xyz, p);
        key.yz = uint2(int2(F.cam_key.yz) + int2(floor(float2(di, dj))));
    }
    // the normal only sets the footprint's grazing stretch: terrain's shading normal (ADR 0028)
    // where drawn, the depth normal (four more depth reads) elsewhere
    float4 tn = terrain_normal.Load(int3(int2(px), 0));
    float3 n = tn.w > 0.5 ? tn.xyz * 2.0 - 1.0 : depth_normal(int2(px), p);
    float fp = length(p) * F.cam_ecef.w / max(abs(dot(n, normalize(p))) / max(length(n), 1e-6), 0.25);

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
        float fps = fp / 2.39;
        float l = log2(max(fps, 1.0));
        // Cells without a mask (no lidar, or n = 0 / 256) take the cells' bilinear fraction,
        // so a cell never shows as a square; masked cells continue it through their borders.
        float own = c.f;
        if (c.mask != NO_SLOT && l < 4.0)
        {
            uint sh = 32u - LEVEL_FINE;
            float2 pos = float2((key.yz >> (sh - 12u)) & 4095u) / 256.0; // 0..16 inside the cell
            int2 ci = int2(key.yz >> sh);
            own = mask_cover(c.mask, key.x, ci, pos, l, fps, key);
        }
        m = lerp(own, c.f, saturate(l - 4.0)); // past one cell: the cells' bilinear fraction
    }
    // w: 1 field without measured cover, (1 + round(253 cover)) / 255 measured (decision 7)
    float2 cv = cover_sample(lok, key.x, key.yz);
    float w = cv.x >= 0.0 ? (1.0 + round(253.0 * saturate(cv.x))) / 255.0 : 1.0;
    out_rock.Store(px, float4(m, c.f, float(c.lith) / 255.0, w));
    // the rest mosaic where rock_unmix is valid (f > 0): every pixel the resolve reads
    // (mat_on.z: the prototype is on, STW_REST=1)
    if (c.f > 0.0 && F.mat_on.z != 0u)
    {
        float3 r = float3(1.0, 1.0, 1.0);
        if ((F.mat_on.y & REST_OFF) == 0u && m < 1.0)
        {
            r = rest_ratio(key, fp, cv.x >= 0.0 ? cv.y : REST_SHRUB_DEFAULT);
        }
        out_rest_albedo.Store(px, float4(r, 1.0));
    }
}

// ---- The rest mosaic (ADR 0025 decision 8, prototype) ----
// The rest of a rock cell (the ground that is not bare rock) is a planet-fixed patch mosaic of
// shrub, cured grass and soil, as an albedo ratio of mean 1 over the rest's measured colour
// (rule 4: the cell keeps rho). Patches on the level-21 lattice of the cube face (4.8 m),
// boundaries warped by level-19 value noise (19 m) and antialiased over the footprint; the
// shrub share is moved by level-19 clumps (s + v min(s, 1 - s), mean s). Each patch's class is
// its uniform hash against the shares, so the patches' area shares are the shares.
// Tones: USGS splib07b (Kokaly et al. 2017, doi:10.5066/F7RR1WDJ), Sentinel-2 B4 / B3 / B2.
static const float3 REST_SHRUB = float3(0.039, 0.048, 0.026); // oak bush canopy (CA01-QUDU 1 to 3, mean)
static const float3 REST_GRASS = float3(0.142, 0.104, 0.082); // cured cheatgrass, field (ANPC1)
static const float3 REST_SOIL = float3(0.20, 0.17, 0.13);     // PLACEHOLDER: soil / gravel, to be replaced by a measured spectrum
static const float REST_GRASS_SHARE = 0.65;                   // PLACEHOLDER: grass share of the non-shrub ground
static const float REST_SHRUB_DEFAULT = 0.35;                 // PLACEHOLDER: shrub share where lidar did not measure
static const uint REST_LEVEL = 21u;                           // patch lattice (4.77 m)
static const float REST_PATCH_M = 4.77;
static const uint REST_OFF = 256u;                            // mat_on.y: no rest pattern (ratio 1, still stored)

// Three value noises in [-1, 1] on the lattice of `level` from one set of four lattice hashes
// (10 bits each: x warp, y warp, clump), a third of three value_noise calls.
float3 rest_value3(uint3 key, uint level)
{
    uint sh = 32u - level;
    uint2 g = key.yz >> sh;
    float2 t = float2((key.yz >> (sh - 8u)) & 255u) / 256.0;
    t = t * t * (3.0 - 2.0 * t);
    uint fl = (key.x | (level << 3u)) ^ 0x100u; // above value_noise's level bits
    uint h[4] = { hash3(fl, g.x, g.y), hash3(fl, g.x + 1u, g.y), hash3(fl, g.x, g.y + 1u), hash3(fl, g.x + 1u, g.y + 1u) };
    float3 v[4];
    [unroll] for (uint k = 0u; k < 4u; k++)
        v[k] = float3(uint3(h[k] >> 22u, (h[k] >> 12u) & 1023u, (h[k] >> 2u) & 1023u));
    return lerp(lerp(v[0], v[1], t.x), lerp(v[2], v[3], t.x), t.y) / 511.5 - 1.0;
}

float3 rest_mean(float s)
{
    return s * REST_SHRUB + (1.0 - s) * (REST_GRASS_SHARE * REST_GRASS + (1.0 - REST_GRASS_SHARE) * REST_SOIL);
}

// tone of patch g (face lattice at REST_LEVEL) at shrub share s: its class tone times a
// per-patch jitter of mean 1 (0.85 to 1.15)
float3 rest_tone(uint face, int2 g, float s)
{
    uint h = hash3(face ^ 0x5bd1e995u, uint(g.x), uint(g.y));
    float u = float(h >> 8u) / 16777216.0;
    float j = 0.85 + 0.3 * float(h & 255u) / 255.0;
    float g_cut = s + (1.0 - s) * REST_GRASS_SHARE;
    float3 t = u < s ? REST_SHRUB : (u < g_cut ? REST_GRASS : REST_SOIL);
    return t * j;
}

// albedo ratio of the rest at key (finest face coordinates), footprint fp (m), shrub share s
float3 rest_ratio(uint3 key, float fp, float s)
{
    float3 e0 = rest_mean(s);
    float beta = saturate(2.0 - 2.0 * fp / (4.0 * REST_PATCH_M)); // clumps fade out past 2 patches
    if (beta <= 0.0)
        return float3(1.0, 1.0, 1.0);
    float3 nz = rest_value3(key, 19u);
    float sc = clamp(s + nz.z * min(s, 1.0 - s), 0.0, 1.0);
    float3 ec = rest_mean(sc);
    float alpha = saturate(2.0 - 2.0 * fp / REST_PATCH_M);         // patches fade out past half a patch to one
    float3 t = ec;
    if (alpha > 0.0)
    {
        uint sh = 32u - REST_LEVEL;
        float amp = 0.6 * float(1u << sh);
        int2 w = int2(nz.xy * amp);
        int2 q = int2(key.yz) + w; // wraps like the key
        int2 g = q >> int(sh);
        float2 fr = float2(uint2(q) & ((1u << sh) - 1u)) / float(1u << sh);
        float2 dm = min(fr, 1.0 - fr) * REST_PATCH_M;
        float2 a = saturate(0.5 - dm / max(fp, 1e-3)); // box footprint over the nearest edges
        int2 nb = int2(fr.x < 0.5 ? -1 : 1, fr.y < 0.5 ? -1 : 1);
        float3 tp = (1.0 - a.x - a.y) * rest_tone(key.x, g, sc) + a.x * rest_tone(key.x, g + int2(nb.x, 0), sc)
            + a.y * rest_tone(key.x, g + int2(0, nb.y), sc);
        t = lerp(ec, tp, alpha);
    }
    return lerp(float3(1.0, 1.0, 1.0), t / e0, beta);
}

// geology.rock_material: the quartzite material on rock pixels. A pass of its own: with the
// material inside rock_main, the L40S driver (595.112) crashed compiling the pipeline
// (SIGSEGV in libnvidia-gpucomp, 2026-12-12).
[shader("compute")]
[numthreads(8, 8, 1)]
void rock_material_main(uint3 id : SV_DispatchThreadID)
{
    uint2 px = id.xy;
    if (px.x >= F.dims.x || px.y >= F.dims.y)
        return;
    float4 rk = rock_in.Load(int3(int2(px), 0));
    uint lith = uint(rk.z * 255.0 + 0.5) & 15u;
    // Where rock_unmix is invalid (no field, or f = 0) no consumer reads the material, so
    // those pixels are not stored at all (about a third of the pass's cost at vv014).
    if (rk.w <= 0.0 || rk.y <= 0.0)
        return;
    if (F.mat_on.x == 0u || rk.x <= 0.0 || lith != 2u) // quartzite-sandstone only
    {
        out_rock_albedo.Store(px, float4(1.0, 1.0, 1.0, 0.0));
        return;
    }
    float3 p, n;
    float fp;
    qz_surface(px, p, n, fp);
    rock_material(px, p, n, fp);
}

// Position, normal and footprint of a quartzite pixel (rock_material_main, rock_coarse_main).
void qz_surface(uint2 px, out float3 p, out float3 n, out float fp)
{
    float d = vis_depth.Load(int3(int2(px), 0));
    p = rel_pos(px, d);
    // the base under the quartzite normal is the normal terrain shaded with (ADR 0028), so
    // the staircase and facets tilt the surface the resolve lights, not the mesh faces; the
    // depth normal (four more depth reads) only where terrain wrote none
    float4 tn = terrain_normal.Load(int3(int2(px), 0));
    if (tn.w > 0.5)
    {
        n = normalize(tn.xyz * 2.0 - 1.0);
        n = dot(n, p) > 0.0 ? -n : n; // facing the camera
    }
    else
        n = depth_normal(int2(px), p);
    fp = length(p) * F.cam_ecef.w / max(abs(dot(n, normalize(p))), 0.25);
}

// Decoupled octaves (materials-0008): one sample per 2 x 2 pixels, at the quad's first pixel,
// where rock_material_main would evaluate the quartzite; elsewhere footprint 0 (no sample).
[shader("compute")]
[numthreads(8, 8, 1)]
void rock_coarse_main(uint3 id : SV_DispatchThreadID)
{
    int2 k = int2(id.xy);
    if (any(uint2(k) >= qzc_half()))
        return;
    uint2 px = uint2(k) * 2u;
    float4 rk = rock_in.Load(int3(int2(px), 0));
    uint lith = uint(rk.z * 255.0 + 0.5) & 15u;
    if (rk.w <= 0.0 || rk.y <= 0.0 || F.mat_on.x == 0u || rk.x <= 0.0 || lith != 2u)
    {
        out_qz_coarse.Store(uint2(qzc_at(k, QZC_GRAD)), float4(0.0, 0.0, 0.0, 0.0));
        return;
    }
    float3 p, n;
    float fp;
    qz_surface(px, p, n, fp);
    // no octave is coarse at footprints of 1 m and more (the largest, fade, is 16 m)
    if (fp >= 16.0 / QZ_CS_LO)
    {
        out_qz_coarse.Store(uint2(qzc_at(k, QZC_GRAD)), float4(0.0, 0.0, 0.0, 0.0));
        return;
    }
    QzCoarse c = quartzite_coarse(rock_qz_in(p, n, fp));
    out_qz_coarse.Store(uint2(qzc_at(k, QZC_LICHEN)), c.lichen);
    out_qz_coarse.Store(uint2(qzc_at(k, QZC_STREAK)), c.streak);
    out_qz_coarse.Store(uint2(qzc_at(k, QZC_FADE)), c.fade);
    out_qz_coarse.Store(uint2(qzc_at(k, QZC_GRAIN)), c.grain);
    out_qz_coarse.Store(uint2(qzc_at(k, QZC_WARP)), c.warp);
    out_qz_coarse.Store(uint2(qzc_at(k, QZC_GRAD)), float4(c.grad, fp));
}
