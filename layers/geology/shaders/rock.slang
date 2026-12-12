// stw-geology: per-pixel rock cover (geology-0001).
//
// The rock exposure field (tools/build_rock.py) holds per cube-sphere cell (level 18, about
// 38 m, and its area means up to level 12) the rock fraction f, the threshold t of the rock
// score with share(q > t) = f over the cell's 1.2 m lidar samples, the score's spread sigma_q,
// and the lithology. The rock score is structure: q = slope + CONV_W x convexity (degrees,
// convexity the height over the mean of the four points CURV_M away, as an angle), so cliff
// bands and ribs are rock and ledges and hollows are trees and soil. This pass places the
// fraction by the same score at the pixel:
//
//   s = W_ROCK z + W_NOISE n,   z = (q - t) / max(sigma_q, 3),   n = planet-fixed fbm (ADR 0009)
//
// and the pixel is rock where s > 0; the noise is a small residual that breaks edges into
// ledges. Octaves under two pixel footprints are dropped and their variance Vo turns the step
// into Phi(s / sqrt(W_NOISE^2 Vo + floor)) (ADR 0010). Past a few metres of footprint the drawn
// geometry no longer resolves the lidar's slopes and the cover fades to f (rule 4: the coarse
// view keeps the measured fraction); the cell mean at fine footprints is checked on renders.
//
// Output geology.rock (Rgba8Unorm): x rock cover, y cell fraction f, z (lithology | topographic
// albedo code << 4) / 255, w 1 where the field has data.
//
// No `continue` or `break` in loops (they hung the L40S after naga, journal 2026-12-10).

#include "procgen.slang"

static const uint MAX_OCT = 12;
static const uint LEVEL_FINE = 18;
static const uint LEVEL_COARSE = 12;
static const uint NO_SLOT = 0xFFFFFFFFu;

struct RockFrame
{
    float4x4 inv_view_proj; // camera-relative clip -> position (m, ECEF axes)
    int4 cam;               // xyz: camera lattice point (units of 2^-8 m), w: octave count
    float4 cam_sub;         // xyz: camera sub-unit offset [0, 1), w: pixel angle (rad)
    float4 cam_ecef;        // xyz: camera ECEF (m, f32: only for the cell lookup)
    uint4 dims;             // x, y: size; z: debug (1 = cover is f, no placement)
    float4 params;          // x: score weight, y: min sigma_q (deg), z: edge variance floor, w: noise weight
    float4 curv;            // x: convexity weight, y: convexity distance (m)
    float4 amp[MAX_OCT];    // x: amplitude (/ the noise std), y: cell (m), z: the octave's share of the noise variance
    uint4 seed[MAX_OCT];    // xyz: octave hash seed, w: octave w
    uint4 off[MAX_OCT];     // xyz: lattice offset
};

[[vk::binding(0, 0)]] ConstantBuffer<RockFrame> F;
[[vk::binding(1, 0)]] Texture2D<float> vis_depth;           // reversed Z, 0 = nothing drawn
[[vk::binding(2, 0)]] StructuredBuffer<uint> rock_tables;   // per level 0..32: face, pi0, pj0, npi, npj, slot_base
[[vk::binding(3, 0)]] StructuredBuffer<uint> rock_slots;    // page slot or NO_SLOT
[[vk::binding(4, 0)]] StructuredBuffer<uint> rock_cells;    // 4096 words per page: f | t << 8 | sigma_q << 16 | (lith | k code << 4) << 24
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

// Word of cell (ci, cj) at `level`, or NO_SLOT.
uint rock_word(uint level, uint face, int ci, int cj)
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
    uint s = rock_slots[rock_tables[t + 5u] + dj * npi + di];
    if (s == NO_SLOT)
        return NO_SLOT;
    return rock_cells[s * 4096u + (uint(cj) & 63u) * 64u + (uint(ci) & 63u)];
}

float4 unpack_word(uint w)
{
    return float4(float(w & 255u) / 255.0, float((w >> 8u) & 255u) * (90.0 / 255.0), float((w >> 16u) & 255u) * (45.0 / 255.0), float(w >> 24u));
}

struct Cell
{
    bool ok;
    float f, mu, sigma; // mu: the threshold t, sigma: sigma_q
    uint lith;
};

// Bilinear f, mu, sigma between the four cell centres around finest (i, j) at `level`
// (missing cells drop out of the weights), lithology of the cell holding the point.
Cell sample_level(uint level, uint face, uint2 ij)
{
    Cell c;
    c.ok = false;
    c.f = 0.0;
    c.mu = 0.0;
    c.sigma = 0.0;
    c.lith = 0u;
    uint sh = 32u - level;
    int2 ci = int2(ij >> sh);
    float2 fr = float2((ij >> (sh - 8u)) & 255u) / 256.0; // position inside the cell
    uint wc = rock_word(level, face, ci.x, ci.y);
    if (wc == NO_SLOT)
        return c;
    c.ok = true;
    c.lith = wc >> 24u;
    int2 b = ci + int2(fr.x < 0.5 ? -1 : 0, fr.y < 0.5 ? -1 : 0);
    float2 t = fr + float2(fr.x < 0.5 ? 0.5 : -0.5, fr.y < 0.5 ? 0.5 : -0.5);
    float4 acc = float4(0.0, 0.0, 0.0, 0.0);
    float var = 0.0;
    float wsum = 0.0;
    [unroll] for (uint k = 0u; k < 4u; k++)
    {
        int2 q = b + int2(int(k & 1u), int(k >> 1u));
        float w = ((k & 1u) != 0u ? t.x : 1.0 - t.x) * ((k >> 1u) != 0u ? t.y : 1.0 - t.y);
        uint wd = rock_word(level, face, q.x, q.y);
        if (wd != NO_SLOT && w > 0.0)
        {
            float4 v = unpack_word(wd);
            acc.xyz += w * v.xyz;
            var += w * (v.z * v.z + v.y * v.y);
            wsum += w;
        }
    }
    acc.xyz /= max(wsum, 1e-6);
    c.f = acc.x;
    c.mu = acc.y;
    c.sigma = sqrt(max(var / max(wsum, 1e-6) - c.mu * c.mu, 0.0)); // pooled: includes the spread of the means
    return c;
}

// Standard normal CDF (Abramowitz and Stegun 7.1.26 erf, |error| < 1.5e-7).
float phi(float x)
{
    float z = abs(x) * 0.70710678;
    float t = 1.0 / (1.0 + 0.3275911 * z);
    float y = 1.0 - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t + 0.254829592) * t * exp(-z * z);
    return x >= 0.0 ? 0.5 + 0.5 * y : 0.5 - 0.5 * y;
}

LatticePoint3 lattice_at(float3 p)
{
    float3 u = F.cam_sub.xyz + p * 256.0;
    float3 fl = floor(u);
    LatticePoint3 q;
    q.p = F.cam.xyz + int3(fl);
    q.sub = u - fl;
    return q;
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
    float fp = length(p) * F.cam_sub.w / max(abs(dot(n, normalize(p))), 0.25);

    // Field level: the finest whose cell is at least the footprint (cell 38 m at level 18).
    int lf = int(LEVEL_FINE) - int(floor(log2(max(fp / 38.0, 1.0))));
    uint lv = uint(clamp(lf, int(LEVEL_COARSE), int(LEVEL_FINE)));
    Cell c;
    c.ok = false;
    for (uint k = 0u; k <= LEVEL_FINE - LEVEL_COARSE; k++)
    {
        uint l = lv >= k ? lv - k : 0u;
        if (!c.ok && l >= LEVEL_COARSE)
            c = sample_level(l, key.x, key.yz);
    }
    if (!c.ok)
    {
        out_rock.Store(px, float4(0.0, 0.0, 0.0, 0.0));
        return;
    }
    float f = c.f;
    float m = f;
    float fade = 1.0 - smoothstep(2.0, 8.0, fp);
    if (F.dims.z == 0u && f > 0.5 / 255.0 && f < 254.5 / 255.0 && fade > 0.0)
    {
        float slope = degrees(acos(clamp(dot(n, up), -1.0, 1.0)));
        // convexity: height along n over the mean of the four neighbours CURV_M away on screen
        int st = clamp(int(round(F.curv.y / max(fp, 1e-3))), 1, 8);
        float3 a0 = nb_pos(int2(px) + int2(st, 0), p), a1 = nb_pos(int2(px) - int2(st, 0), p);
        float3 a2 = nb_pos(int2(px) + int2(0, st), p), a3 = nb_pos(int2(px) - int2(0, st), p);
        float3 mid = 0.25 * (a0 + a1 + a2 + a3);
        float3 dm = p - mid;
        float reach = 0.25 * (length(a0 - p) + length(a1 - p) + length(a2 - p) + length(a3 - p));
        float conv = reach > 0.0 ? degrees(atan(dot(dm, n) / reach)) : 0.0;
        float q = slope + F.curv.x * clamp(conv, -30.0, 30.0);
        float s = F.params.x * clamp((q - c.mu) / max(c.sigma, F.params.y), -4.0, 4.0);
        LatticePoint3 lq = lattice_at(p);
        float vo = 0.0;
        uint no = uint(F.cam.w);
        for (uint k = 0u; k < no; k++)
        {
            float wt = saturate((F.amp[k].y / fp - 2.0) * 0.5); // 0 under 2 footprints, 1 over 4
            wt = wt * wt * (3.0 - 2.0 * wt);
            if (wt > 0.0)
            {
                OctaveSeed3 os;
                os.s = F.seed[k].xyz;
                os.off = F.off[k].xyz;
                s += F.params.w * wt * F.amp[k].x * gnoise3(lq, F.seed[k].w, os).x;
            }
            vo += (1.0 - wt * wt) * F.amp[k].z;
        }
        float mp = phi(s / sqrt(F.params.w * F.params.w * vo + F.params.z));
        m = lerp(f, mp, fade);
    }
    out_rock.Store(px, float4(m, f, float(c.lith) / 255.0, 1.0));
}
