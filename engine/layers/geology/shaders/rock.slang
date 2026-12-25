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
    uint4 mat_on;           // x: 1 evaluates the quartzite material; y: A/B term switches (QZ_OFF_*); w: 1 << lithology where the resolve has a rock colour, bit 30: keeps the ribs bare, bit 31: skip hidden work (STW_ROCK_CHEAP)
    float4 sun;             // sun direction (ECEF)
    float4 sun_w;           // terrain's sun weight, w luminance
    float4 sky_w;           // terrain's sky weight, w luminance
    int4 cam_j;             // camera - anchor in the block frame (strike, down dip, bed normal), 2^-8 m units (floor)
    float4 cam_jsub;        // its fraction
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
[[vk::binding(14, 0)]] StructuredBuffer<uint> rock_cover;      // 1024 words per page: u8 code of cell k at byte k & 3 of word k >> 2; 0 not measured, else 1 + 254 tree cover
[[vk::binding(15, 0)]] Texture2D<float4> surface_ldr;     // terrain.color's copy; alpha on a stone: its face's past (ADR 0112)
[[vk::binding(16, 0)]] Texture2D<float4> trees_surface;   // trees_broadleaf.surface: a at least 1 where a near tree is drawn
[[vk::binding(17, 0)]] Texture2D<float4> grass_surface;   // grass.surface: r the blades' share of the pixel
[[vk::binding(18, 0)]] Texture2D<float4> stand_surface;   // trees_conifer.stand: a below -3.5 where a mapped conifer owns the pixel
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
#include "rockface.slang"

// A chipped edge between neighbouring cores in the rock volume. The gap in
// squared distance divided by twice their separation is distance to the
// bisector. Project its gradient into the actual cliff below.
void rock_chips(QzIn i, float crust, float body, float3 warp, inout float tone, inout float3 grad)
{
    float weight = qz_w(0.125, i.fp);
    if (weight == 0.0) return;
    OctaveSeed3 seed = qz_seed(QZ_SLOT_WIGGLE);
    // Carry the displacement into the integer cell before the search.
    float3 shift = i.q.sub + 64.0 * warp;
    uint3 c = asuint(i.q.p + int3(floor(shift))) + seed.off;
    uint3 cell = c >> 6u;
    float3 f = (float3(c & 63u) + frac(shift)) / 64.0;
    float3 first = 0.0, second = 0.0;
    float a = 10.0, b = 10.0;
    float3 facet = 0.0;
    for (int k = 0; k < 27; ++k)
    {
        int3 offset = int3(k % 3, k / 3 % 3, k / 9) - 1;
        uint3 id = (cell + asuint(offset)) & 0x03ffffffu;
        uint3 h = pcg3d(id ^ seed.s);
        float3 d = f - float3(offset) - (0.15 + 0.7 * float3(h >> 8u) / 16777216.0);
        float r = dot(d, d);
        if (r < a)
        {
            b = a;
            second = first;
            a = r;
            first = d;
            facet = float3(h & 255u) / 127.5 - 1.0;
        }
        else if (r < b)
        {
            b = r;
            second = d;
        }
    }
    float inv = rsqrt(dot(second - first, second - first));
    float edge = 0.5 * (b - a) * inv;
    float fracture = smoothstep(-0.28, 0.36, body + crust + 0.6 * warp.x);
    float bevel = 1.0 - smoothstep(0.0, 0.14, edge);
    float resolved = qz_w(0.045, i.fp);
    grad += (second - first) * inv * (0.78 * bevel * fracture * resolved);
    // Keep a face almost planar between adjacent breaks. Fade the tilt
    // with the edge so it cannot leave a line as the footprint grows.
    grad += 0.28 * resolved * fracture * facet;
    tone *= 1.0 + weight * (0.18 * facet.x + 0.66 * resolved * fracture * (0.335 - bevel));
}

// Experimental near quartzite for the regenerated surface. The mesh supplies
// the large ledges. Here every field is volumetric, including on steep walls.
QzOut weathered_quartzite(QzIn i)
{
    QzOut o;
    o.n_macro = i.n_geo;
    o.stair_comp = 1.0;
    o.grad = 0.0;
    o.sigma2 = 0.0;
    // Symmetric patch coverage preserves the measured 50/50 end member.
    float mineral_body = qz_octave(i.q, 8u, QZ_SLOT_LICHEN + 1u, i.fp).x;
    float crust = qz_octave(i.q, 6u, QZ_SLOT_LICHEN, i.fp).x;
    float cover = 0.27 + 0.46 * smoothstep(-0.28, 0.28, 0.5 * mineral_body + crust);
    float3 mineral = lerp(QZ_BARE, QZ_LICHEN, cover);
    // Narrow partings left by granular loss. Use the derivative of the same
    // field for normal relief. The narrowest features fade before the grain.
    float tone = 1.0;
    float3 warp = float3(crust, -crust, 0.0) * 0.28;
    // Two extra fine octaves from the same layer seed. No new buffer slots.
    OctaveSeed3 root = qz_seed(QZ_SLOT_RELIEF);
    for (uint w = 1u; w <= 8u; w++)
    {
        float cell = float(1u << w) / 256.0;
        float weight = qz_w(cell, i.fp);
        if (weight > 0.0)
        {
            OctaveSeed3 seed;
            if (w < 3u) seed = noise3_octave_seed(uint4(root.s, root.off.x), w, QZ_S_RELIEF);
            else seed = qz_seed(QZ_SLOT_RELIEF + w - 3u);
            float4 r = gnoise3(i.q, w, seed);
            // Fold bands at different orientations into the parting.
            float3 dir = w % 3u == 0u ? float3(1, -1, 0) : (w % 3u == 1u ? float3(0, 1, 1) : float3(1, 0, -1));
            warp += dir * r.x * weight * min(0.4, 1.3 * cell);
            float2 shape = float2(r.x, 1.0);
            float sharp = qz_w(0.3 * cell, i.fp);
            shape = lerp(shape, noise3_transform(T_BILLOW, r.x), 0.55 * sharp);
            float slope = weight * (w <= 3u ? 0.095 : 0.027);
            o.grad += slope * cell * 256.0 * shape.y * r.yzw;
            o.sigma2 += slope * slope;
            tone += weight * (w >= 6u ? 0.11 : 0.31) * shape.x;
        }
    }
    rock_chips(i, crust, mineral_body, warp, tone, o.grad);
    float iron = clamp(mineral_body + crust * 0.5, -1.0, 1.0);
    o.ratio = mineral * tone * (1.0 + float3(0.23, -0.02, -0.37) * iron);
    return o;
}

// The blocks' axes: along strike, down the dip, across the beds. The great slabs of the face are
// bedding planes and its clefts run down the dip.
float3x3 block_frame()
{
    float3 strike = normalize(cross(F.up0.xyz, F.n_bed.xyz));
    return float3x3(strike, cross(F.n_bed.xyz, strike), F.n_bed.xyz);
}

// The quartzite material at camera-relative position p (normal n, footprint fp): writes
// geology.rock_albedo and geology.rock_normal.
void rock_material(uint2 px, float3 p, float3 n, float fp, uint lith, bool stone)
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
    i.p = p;
    i.n_geo = n;
    i.up = F.up0.xyz;
    i.sun = F.sun.xyz;
    i.sun_l = F.sun_w.w;
    i.sky_l = F.sky_w.w;
    i.off = F.mat_on.y;
    i.pkg_on = 1.0 - smoothstep(1500.0, 2500.0, length(p)); // until the bed dip is measured
    if (F.mat_on.z == 2u)
    {
        float3x3 N = block_frame();
        LatticePoint3 qj;
        float3 uj = F.cam_jsub.xyz + mul(N, p) * 256.0;
        float3 fj = floor(uj);
        qj.p = F.cam_j.xyz + int3(fj);
        qj.sub = uj - fj;
        RfOut r = rock_face(i, qj, N, lith, stone, stone ? surface_ldr.Load(int3(int2(px), 0)).a : 0.0);
        out_rock_albedo.Store(px, float4(clamp(r.refl, 0.05, 4.0), 1.0));
        out_rock_normal.Store(px, float4(r.n, r.sun));
        return;
    }
    float near_rock = F.mat_on.z == 1u ? 1.0 - smoothstep(0.10, 0.35, fp) : 0.0;
    QzOut o;
    if (near_rock < 1.0) o = quartzite_eval(i);
    if (near_rock > 0.0)
    {
        QzOut close = weathered_quartzite(i);
        if (near_rock >= 1.0) o = close;
        else
        {
            o.n_macro = normalize(lerp(o.n_macro, close.n_macro, near_rock));
            o.grad = lerp(o.grad, close.grad, near_rock);
            o.sigma2 = lerp(o.sigma2, close.sigma2, near_rock);
            o.stair_comp = lerp(o.stair_comp, close.stair_comp, near_rock);
            o.ratio = lerp(o.ratio, close.ratio, near_rock);
        }
    }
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

bool cheap() { return (F.mat_on.w >> 31u) != 0u; }

// The resolve shows a near tree, or a blade that fills the pixel, without reading any rock.
bool covered(int2 px, out float blade)
{
    blade = grass_surface.Load(int3(px, 0)).r;
    return blade >= 1.0 || (blade < 0.5 && trees_surface.Load(int3(px, 0)).a >= 1.0);
}

// S2 quadratic uv -> st (planet-shape cube.rs `quadratic_uv_to_st`).
float uv_to_st(float u)
{
    return u >= 0.0 ? 0.5 * sqrt(1.0 + 3.0 * u) : 1.0 - 0.5 * sqrt(1.0 - 3.0 * u);
}

// Ellipsoid normal of the ground point under x (ECEF, m): z is scaled by 1 / (1 - e^2 N / (N + h)),
// see `cube_key_f64`. The height h to 30 m is enough: 0.1 m on the ground.
float3 geodetic_up(float3 x)
{
    float r = length(x), s = x.z / r;
    float h = r - 6378137.0 * (1.0 - 0.00335281 * s * s);
    return normalize(float3(x.xy, x.z / (0.99330562 + 0.00669438 * h / 6387000.0)));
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

struct Cell
{
    bool ok;
    float f;      // bilinear between cell centres
    uint lith;
    uint mask;    // first word of the containing cell's mask, or NO_SLOT
    float own;    // the containing cell's f: its mask's mean, rounded to 1/255
};

// Bilinear f between the four cell centres around finest (i, j) at `level` (missing cells
// drop out of the weights); mask of the cell holding the point. Lithology and rest class are the
// vote of the same four cells, with planet-fixed noise of about 38 m and 10 m: both are per cell
// and switch the ground's whole colour, so the containing cell's printed 38 m squares.
Cell sample_level(uint level, uint face, uint2 ij)
{
    Cell c;
    c.ok = false;
    c.f = 0.0;
    c.lith = 0u;
    c.mask = NO_SLOT;
    c.own = 0.0;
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
    float on_rock = 0.0;
    uint lith[4];
    float share[4];
    bool mixed = false;
    [unroll] for (uint k = 0u; k < 4u; k++)
    {
        int2 q = b + int2(int(k & 1u), int(k >> 1u));
        float w = ((k & 1u) != 0u ? t.x : 1.0 - t.x) * ((k >> 1u) != 0u ? t.y : 1.0 - t.y);
        uint wd = rock_word(level, face, q.x, q.y);
        lith[k] = 0u;
        share[k] = 0.0;
        if (wd != NO_SLOT && w > 0.0)
        {
            acc += w * float(wd & 255u) / 255.0;
            wsum += w;
            lith[k] = (wd >> 24u) & 15u;
            share[k] = w;
            on_rock += (wd >> 31u) != 0u ? w : 0.0;
            mixed = mixed || ((wd ^ wc) & 0x8F000000u) != 0u;
        }
    }
    c.f = acc / max(wsum, 1e-6);
    c.own = float(wc & 255u) / 255.0;
    // four equal cells: the noise (at most 0.44) cannot outvote them
    if (!mixed && cheap())
        return c;
    float ragged = 0.30 * value_noise(uint3(face, ij), level) + 0.14 * value_noise(uint3(face, ij), level + 2u);
    float best = 0.0;
    uint id = c.lith & 15u;
    [unroll] for (uint a = 0u; a < 4u; a++)
    {
        float v = 0.0;
        [unroll] for (uint e = 0u; e < 4u; e++)
            v += lith[e] == lith[a] ? share[e] : 0.0;
        v += (lith[a] & 1u) != 0u ? ragged : 0.0; // tips the balance between two rocks
        if (share[a] > 0.0 && v > best)
        {
            best = v;
            id = lith[a];
        }
    }
    c.lith = id | (c.lith & 0x70u) | (on_rock + ragged * wsum > 0.5 * wsum ? 128u : 0u);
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
    return (rock_cover[b + (k >> 2u)] >> ((k & 3u) * 8u)) & 255u;
}

// Measured tree cover at finest (i, j) on `level` (ADR 0025 decision 7), or -1 where the
// point's own cell is not measured: bilinear between cell centres over the measured cells
// only (weights renormalised), so crowns never straddle a cover step inside the lidar area
// and the lidar edge is a whole-cell switch.
float cover_sample(uint level, uint face, uint2 ij)
{
    uint sh = 32u - level;
    int2 ci = int2(ij >> sh);
    if (cover_code(level, face, ci.x, ci.y) == 0u)
        return -1.0;
    float2 fr = float2((ij >> (sh - 8u)) & 255u) / 256.0;
    int2 b = ci + int2(fr.x < 0.5 ? -1 : 0, fr.y < 0.5 ? -1 : 0);
    float2 t = fr + float2(fr.x < 0.5 ? 0.5 : -0.5, fr.y < 0.5 ? 0.5 : -0.5);
    float acc = 0.0;
    float wsum = 0.0;
    [unroll] for (uint k = 0u; k < 4u; k++)
    {
        int2 q = b + int2(int(k & 1u), int(k >> 1u));
        float w = ((k & 1u) != 0u ? t.x : 1.0 - t.x) * ((k >> 1u) != 0u ? t.y : 1.0 - t.y);
        uint c = cover_code(level, face, q.x, q.y);
        if (c != 0u && w > 0.0)
        {
            acc += w * float(c - 1u) / 254.0;
            wsum += w;
        }
    }
    return wsum > 0.0 ? acc / wsum : -1.0;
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
    if (k < 4u && cheap())
    {
        // an aligned box of up to 8 columns lies in one of the row's two words
        uint2 at = (min(uint2(pos), uint2(15u, 15u)) >> k) << k;
        uint bits = (0x88888888u >> (32u - 4u * size)) << (4u * (at.x & 7u));
        uint word = m + at.y * 2u + (at.x >> 3u);
        uint c = 0u;
        for (uint r = 0u; r < size; r++)
            c += countbits(rock_masks[word + 2u * r] & bits);
        return float(c) / float(size * size);
    }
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

// Near margin (degrees, > 0 is rock): the bilinear margin (between sub-cell centres, through
// cell borders) plus the cell's edge offset (build_rock.py edge_offsets: the contour of an
// isolated rock sub-cell is a diamond of half its area).
float mask_margin(uint m, uint face, int2 ci, float2 pos)
{
    float2 u = pos - 0.5;
    int2 a = int2(floor(u));
    float2 t = u - float2(a);
    float m00 = margin_at(m, face, ci, a);
    float m10 = margin_at(m, face, ci, a + int2(1, 0));
    float m01 = margin_at(m, face, ci, a + int2(0, 1));
    float m11 = margin_at(m, face, ci, a + int2(1, 1));
    return lerp(lerp(m00, m10, t.x), lerp(m01, m11, t.x), t.y) + asfloat(rock_masks[m + 32u]);
}

// Rock cover near an outcrop's edge (ADR 0093). The edge follows blocks, not a contour line:
// each block of the face (2 m and 0.5 m cells) is bare or buried as a whole, soil fills the
// joints between them, and loose stones lie on the soil below, thinning out with the margin.
float outcrop_cover(float v, float3 p, float3 n, float fp, uint3 key)
{
    // Most soil lies within 15 degrees of the threshold, so a wide spread between blocks bares far
    // more soil than it buries rock: these constants keep the masks' mean share (cover_share.py).
    float w2 = qz_w(2.0, fp), w05 = qz_w(0.5, fp);
    float soft = 5.4 * (1.0 - w2) + 2.4 * (1.0 - w05) + 1.0; // what the unresolved blocks blur
    // From here the blocks take at most 7.8 w2 + 5.1 w05 off v and add 4.8 w2 + 2.7 w05: past
    // these bounds the pixel is all rock, or has neither rock nor stones (they end at -9).
    bool skip = cheap();
    float full = skip ? soft + 7.8 * w2 + 5.1 * w05 : 26.0;
    float none = skip ? -(max(soft, 9.0) + 4.8 * w2 + 2.7 * w05) : -26.0;
    if (skip && (v > full + 11.0 || v < none - 7.0)) // the noises: -11 to 7
        return v > 0.0 ? 1.0 : 0.0;
    float patches = value_noise(key, 20u);
    float edge = qz_w(1.2, fp);
    v += 4.0 * patches - 2.0;
    if (edge > 0.0)
        v += NOISE_AMP * edge * edge_noise(key);
    if (v > full || v < none)
        return v > 0.0 ? 1.0 : 0.0;
    float3x3 N = block_frame();
    LatticePoint3 q;
    float3 u = F.cam_jsub.xyz + mul(N, p) * 256.0;
    float3 fl = floor(u);
    q.p = F.cam_j.xyz + int3(fl);
    q.sub = u - fl;
    if (w2 > 0.0)
    {
        RfCell c = rf_cell(q, 0.0, uint3(9u), 0x51u, 0.64, N, n);
        v += w2 * (9.6 * rf_u(c.h.x) - 4.8 - 3.0 * exp(-c.d * 5.0));
        if (skip && (v > soft + 5.1 * w05 || v < -max(soft, 9.0) - 2.7 * w05))
            return v > 0.0 ? 1.0 : 0.0;
    }
    if (w05 > 0.0)
    {
        RfCell c = rf_cell(q, 0.0, uint3(7u), 0x52u, 0.64, N, n);
        v += w05 * (5.4 * rf_u(c.h.x) - 2.7 - 2.4 * exp(-c.d * 18.0));
    }
    float cover = smoothstep(-soft, soft, v);
    if (skip && (cover >= 1.0 || v < -max(soft, 9.0)))
        return cover;
    // loose stones, 0.1 to 0.25 m
    float fine = qz_w(2.4, fp);
    float share = 0.42 * smoothstep(-9.0, -1.0, v) * saturate(0.6 + 1.1 * patches + (fine > 0.0 ? 1.1 * fine * value_noise(key, 22u) : 0.0));
    float w02 = qz_w(0.25, fp);
    float stones = share * 0.7;
    if (w02 > 0.0 && share > 0.0)
    {
        RfCell c = rf_cell(q, 0.0, uint3(6u), 0x53u, 0.64, N, n);
        float s = step(rf_u(c.h.y), share) * saturate((c.d - 0.012) / max(fp, 0.004) + 0.5);
        stones = lerp(stones, s, w02);
    }
    return max(cover, stones);
}

// How far scrub has closed over the rock at x (ADR 0120): 1 below about 2,170 m, 0 above 2,380 m
// (ellipsoidal), along a line ragged at 600 to 5 m.
float rib_scrub(float3 x, float3 up, uint3 key)
{
    float sl = up.z;
    float h = length(x.xy) * length(up.xy) + x.z * sl - 6378137.0 * sqrt(1.0 - 0.00669437999 * sl * sl);
    if (h > 2580.0) return 0.0; // the noise below moves the line by 200 m at most
    if (h < 1970.0) return 1.0;
    h += 60.0 * value_noise(key, 14u) + 60.0 * value_noise(key, 17u) + 50.0 * value_noise(key, 19u) + 30.0 * value_noise(key, 21u);
    return 1.0 - smoothstep(2170.0, 2380.0, h);
}

// Hard and soft beds: noise in the block frame, 4 times longer along the beds than across them
// (32, 16, 8 and 4 m thick), about unit variance, each octave gone before 2 px.
float bed_noise(float3 p, float fp)
{
    float3 u = F.cam_jsub.xyz + mul(block_frame(), p) * 256.0;
    float3 fl = floor(u);
    int3 c = F.cam_j.xyz + int3(fl);
    LatticePoint3 q;
    q.p = int3(c.x >> 2, c.y >> 2, c.z);
    q.sub = float3((float2(c.xy & 3) + u.xy - fl.xy) / 4.0, u.z - fl.z);
    float s = 0.0;
    [unroll] for (uint w = 8u; w <= 13u; w++)
    {
        float k = qz_w(exp2(float(w) - 8.0), fp);
        if (k > 0.0)
        {
            OctaveSeed3 os; // its own constants: rock_main's layout has no quartzite seeds
            os.s = uint3(0x3d9f2c71u, 0xa5b85e39u, 0x71c94f0bu) + w * uint3(0x9e3779b9u, 0x85ebca6bu, 0xc2b2ae35u);
            os.off = pcg3d(os.s);
            s += k * (w < 11u ? 1.0 : 0.3) * gnoise3(q, w, os).x; // 1 to 4 m clumps lead: broad octaves drew stripes
        }
    }
    return s * 1.6;
}

// Cover at footprint level l = log2(footprint / sub-cell) in [1, 4]: near is the outcrop cover
// below two sub-cells, blended into the box mean of k = 2 up to four, then box means between
// k and k + 1.
// own: the whole cell's share (the box of k = 4), without counting its 16 rows.
float mask_cover(uint m, float2 pos, float l, float near, float own)
{
    if (l >= 4.0 && cheap())
        return own;
    uint k = uint(clamp(floor(l), 1.0, 3.0));
    float t = saturate(l - float(k));
    float c0 = k == 1u ? near : mask_box(m, pos, k);
    float c1 = k == 3u && cheap() ? own : mask_box(m, pos, k + 1u);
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
    float blade = 0.0;
    if (d <= 0.0 || (cheap() && covered(int2(px), blade)))
    {
        out_rock.Store(px, float4(0.0, 0.0, 0.0, 0.0));
        return;
    }
    float3 p = rel_pos(px, d);
    float3 x = F.cam_ecef.xyz + p;
    float3 up = geodetic_up(x);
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
    // ADR 0120: below about 2,280 m scrub closes over the ribs. Only the hard beds stay bare, and
    // the ground between them is the slope's own cover (rest class 0), not more rock.
    float scrub = ((F.mat_on.w >> 30u) & 1u) == 0u ? rib_scrub(x, up, key) : 0.0;
    if (scrub > 0.5) c.lith &= 127u;
    float kept = 1.0 - 0.60 * scrub; // mean share of the rock that stays bare
    if (lok == LEVEL_FINE && F.dims.z == 0u)
    {
        // footprint in sub-cells (2.39 m: a level-18 cell of 38.2 m over 16)
        float fps = fp / 2.39;
        float l = log2(max(fps, 1.0));
        // Cells without a mask (no lidar, or n = 0 / 256) take the cells' bilinear fraction,
        // so a cell never shows as a square; masked cells continue it through their borders.
        float own = c.f;
        // Soil does not hold on a wall: what the drawn surface shows as steeper than about
        // 50 to 65 deg is bedrock, whatever the 2.4 m mask says of its map cell.
        float3 nu = n / max(length(n), 1e-6);
        float wall = 1.0 - smoothstep(0.42, 0.64, dot(nu, up));
        // The steeper, the less soil: full scrub to 32 deg, whole rock from 50 deg.
        // The noise only buries rock: where the mask says soil it must not bare white slivers.
        float bare = 1.0 - smoothstep(0.64, 0.85, dot(nu, up));
        kept = lerp(kept, 1.0, bare * scrub);
        float far = max(c.f, wall) * kept;
        float shift = scrub > 0.0 && bare < 1.0 && fp < 9.56 ? scrub * (1.0 - bare) * max(20.0 - 26.0 * bed_noise(p, fp), 0.0) : 0.0;
        own = far;
        if (c.mask == NO_SLOT && l < 2.0 && (c.f > 0.0 || wall > 0.0))
        {
            float v = c.f > 0.0 ? 34.0 * (c.f - 0.5) : -18.0;
            own = lerp(outcrop_cover(v + 36.0 * wall - shift, p, nu, fp, key), far, saturate(l - 1.0));
        }
        else if (c.mask != NO_SLOT && l < 5.0)
        {
            uint sh = 32u - LEVEL_FINE;
            float2 pos = float2((key.yz >> (sh - 12u)) & 4095u) / 256.0; // 0..16 inside the cell
            int2 ci = int2(key.yz >> sh);
            own = l < 2.0 ? outcrop_cover(mask_margin(c.mask, key.x, ci, pos) + 24.0 * wall - shift, p, nu, fp, key) : 0.0;
            if (l > 1.0) own = mask_cover(c.mask, pos, l, own / kept, c.own) * kept;
            own = max(own, wall * saturate(l - 1.0));
        }
        m = lerp(own, far, saturate(l - 4.0)); // past one cell: the cells' bilinear fraction
    }
    else
        m *= kept;
    c.f *= kept;
    // a stone of geology.talus (terrain.normal alpha 2/3): rock, whatever it lies on
    if (tn.w > 0.5 && tn.w < 0.9 && (c.lith & 15u) > 1u)
    {
        m = 1.0;
        c.f = max(c.f, 0.3);
    }
    // w: 1 field without measured cover, (1 + round(253 cover)) / 255 measured (decision 7)
    float cv = cover_sample(lok, key.x, key.yz);
    float w = cv >= 0.0 ? (1.0 + round(253.0 * saturate(cv))) / 255.0 : 1.0;
    // a wall in a cell the field has as soil still needs a share to unmix with
    out_rock.Store(px, float4(m, m > 0.0 ? max(c.f, 0.02) : c.f, float(c.lith) / 255.0, w));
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
    bool off = F.mat_on.x == 0u || rk.x <= 0.0 || (lith != 2u && F.mat_on.z != 2u); // the old material: quartzite only
    if (!off && cheap())
    {
        // Nobody sees it: no rock colour for this lithology (rock_unmix), a near tree or blade,
        // or a mapped conifer (ADR 0090), which the resolve lays over the rock last.
        float blade = 0.0;
        off = ((F.mat_on.w >> lith) & 1u) == 0u || covered(int2(px), blade);
        off = off || (blade <= 0.0 && stand_surface.Load(int3(int2(px), 0)).a < -3.5);
    }
    if (off)
    {
        out_rock_albedo.Store(px, float4(1.0, 1.0, 1.0, 0.0));
        return;
    }
    float d = vis_depth.Load(int3(int2(px), 0));
    float3 p = rel_pos(px, d);
    // the base under the quartzite normal is the normal terrain shaded with (ADR 0028), so
    // the staircase and facets tilt the surface the resolve lights, not the mesh faces; the
    // depth normal (four more depth reads) only where terrain wrote none
    float4 tn = terrain_normal.Load(int3(int2(px), 0));
    float3 n;
    if (tn.w > 0.5)
        n = normalize(tn.xyz * 2.0 - 1.0); // may face slightly away on a ridge: never negate it (the resolve does not)
    else
        n = depth_normal(int2(px), p);
    float fp = length(p) * F.cam_ecef.w / max(abs(dot(n, normalize(p))), 0.25);
    rock_material(px, p, n, fp, lith, tn.w > 0.5 && tn.w < 0.9);
}
